//! Nuvem: a ligação do Horlux com o banco na Turso.
//!
//! Cada PC tem os bancos completos e trabalha sozinho. A Turso serve de caixa
//! de correio: guarda o diário de mudanças (`sincronia.rs` cuida das regras) e
//! as imagens de `refs/`, em pedaços endereçados pelo hash. Enquanto o app está
//! aberto, uma volta a cada poucos segundos recebe o que os outros fizeram e
//! envia o que mudou aqui. Sem rede, as mudanças esperam no banco local.
//!
//! Até a versão 0.1.15 a nuvem guardava cópias inteiras dos bancos
//! (`nuvem_*`), com uma trava de um PC por vez. O primeiro PC atualizado parte
//! da última cópia e deixa a trava presa, para um app antigo não continuar
//! escrevendo onde ninguém mais lê.
//!
//! Sem `~/.horlux/turso.url` e `turso.token` (ou `HORLUX_TURSO_URL` e
//! `HORLUX_TURSO_TOKEN`) a nuvem fica desligada e tudo funciona igual.

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use base64::Engine;
use rusqlite::types::Value as Valor;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::sincronia::{self, hash_de, Deposito, Entrada, Eu, Legado, CEREBRO, CONVERSAS};

/// Igual ao `identifier` do `tauri.conf.json`: é a pasta de dados do app.
const IDENTIFICADOR: &str = "io.github.pedrohkf.horlux";
const PEDACO: usize = 256 * 1024;
const PEDACOS_POR_ENVIO: usize = 4;
const VOLTA_APP: Duration = Duration::from_secs(5);
/// O `horlux mcp` costuma rodar com o app aberto, que já sincroniza.
const VOLTA_MCP: Duration = Duration::from_secs(30);
const ESPERA_MAXIMA: Duration = Duration::from_secs(60);
const IMAGENS_A_CADA: Duration = Duration::from_secs(60);

// ---------------------------------------------------------------- status

/// O que a interface mostra. `modo`: desligado, sincronizando (primeira volta),
/// ok, offline, atualizar (outro PC usa um app mais novo) ou erro.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub modo: &'static str,
    pub pc_nome: String,
    /// Última volta que deu certo (segundos desde 1970).
    pub ultima_sync: Option<i64>,
    /// Mudanças daqui que ainda não subiram.
    pub pendentes: i64,
    pub aviso: Option<String>,
}

impl Status {
    fn novo(modo: &'static str, pc_nome: &str) -> Self {
        Status { modo, pc_nome: pc_nome.to_string(), ultima_sync: None, pendentes: 0, aviso: None }
    }
}

/// O que chegou de outros PCs numa volta: a interface relê só isso.
#[derive(Debug, Clone, Copy, Default, Serialize, PartialEq)]
pub struct Mudou {
    pub brain: bool,
    pub conversas: bool,
    pub imagens: bool,
}

pub type Avisar = Arc<dyn Fn(&Status, Mudou) + Send + Sync>;

// ---------------------------------------------------------------- caminhos e config

#[derive(Debug, Clone)]
struct Caminhos {
    /// `~/.horlux` (ou a pasta de `HORLUX_BRAIN_DB`).
    base: PathBuf,
    brain: PathBuf,
    conversas: PathBuf,
    refs: PathBuf,
}

fn caminhos() -> Result<Caminhos, String> {
    let brain = crate::brain::db::default_path().map_err(|e| e.to_string())?;
    let base = brain.parent().map(Path::to_path_buf).unwrap_or_default();
    let dados = directories::BaseDirs::new()
        .ok_or("Não achei a pasta pessoal")?
        .data_dir()
        .join(IDENTIFICADOR);
    Ok(Caminhos { refs: base.join("refs"), conversas: dados.join("conversas.db"), brain, base })
}

#[derive(Debug, Clone)]
struct Config {
    url: String,
    token: String,
}

const KEYRING_SERVICE: &str = "horlux";
const KEYRING_TOKEN: &str = "turso-token";

fn normalizar_url(url: &str) -> String {
    let url = url.trim();
    let url = match url.strip_prefix("libsql://") {
        Some(resto) => format!("https://{resto}"),
        None => url.to_string(),
    };
    url.trim_end_matches('/').to_string()
}

fn ler_arquivo(base: &Path, arquivo: &str) -> Option<String> {
    std::fs::read_to_string(base.join(arquivo)).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

/// Token: variável de ambiente, depois o chaveiro do sistema, depois o arquivo.
fn ler_token(base: &Path) -> Option<String> {
    std::env::var("HORLUX_TURSO_TOKEN")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| keyring::Entry::new(KEYRING_SERVICE, KEYRING_TOKEN).ok()?.get_password().ok())
        .or_else(|| ler_arquivo(base, "turso.token"))
        .map(|s| s.trim().to_string())
}

fn ler_url(base: &Path) -> Option<String> {
    std::env::var("HORLUX_TURSO_URL").ok().filter(|s| !s.trim().is_empty()).or_else(|| ler_arquivo(base, "turso.url"))
}

fn config(base: &Path) -> Option<Config> {
    Some(Config { url: normalizar_url(&ler_url(base)?), token: ler_token(base)? })
}

/// Grava o endereço em `turso.url` e o token no chaveiro (só vale se der para
/// ler de volta); sem chaveiro, num arquivo com permissão 0600.
fn salvar_config(base: &Path, url: &str, token: &str) -> Result<(), String> {
    std::fs::create_dir_all(base).map_err(|e| e.to_string())?;
    std::fs::write(base.join("turso.url"), format!("{}\n", url.trim())).map_err(|e| e.to_string())?;
    let no_chaveiro = keyring::Entry::new(KEYRING_SERVICE, KEYRING_TOKEN)
        .ok()
        .is_some_and(|e| e.set_password(token).is_ok() && e.get_password().ok().as_deref() == Some(token));
    let arquivo = base.join("turso.token");
    if no_chaveiro {
        let _ = std::fs::remove_file(&arquivo);
        return Ok(());
    }
    std::fs::write(&arquivo, format!("{token}\n")).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&arquivo, std::fs::Permissions::from_mode(0o600)).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn apagar_config(base: &Path) {
    if let Ok(e) = keyring::Entry::new(KEYRING_SERVICE, KEYRING_TOKEN) {
        let _ = e.delete_credential();
    }
    let _ = std::fs::remove_file(base.join("turso.token"));
    let _ = std::fs::remove_file(base.join("turso.url"));
}

/// O que o app antigo anotou da última cópia que baixou ou enviou.
#[derive(Debug, Default, Deserialize)]
struct Antigo {
    versao: i64,
    /// Hash de cada arquivo naquele momento.
    arquivos: BTreeMap<String, String>,
}

impl Antigo {
    fn carregar(base: &Path) -> Antigo {
        std::fs::read(base.join("nuvem.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    /// O banco está igual à última cópia? Só dá para saber antes de o app novo
    /// abri-lo, porque abrir cria as tabelas de controle.
    fn intacto(&self, nome: &str, db: &Path, base: &Path) -> bool {
        self.arquivos.get(nome).is_some_and(|h| instantaneo(db, base).ok().flatten().is_some_and(|d| &hash_de(&d) == h))
    }
}

fn agora() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

fn nome_do_pc() -> String {
    #[cfg(unix)]
    {
        let mut buf = [0u8; 256];
        // SAFETY: o buffer é válido e o tamanho passado é o dele.
        if unsafe { libc::gethostname(buf.as_mut_ptr().cast(), buf.len()) } == 0 {
            let fim = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
            if let Ok(s) = std::str::from_utf8(&buf[..fim]) {
                if !s.is_empty() {
                    return s.to_string();
                }
            }
        }
    }
    std::env::var("COMPUTERNAME").unwrap_or_else(|_| "este PC".into())
}

/// Distingue este computador, para reconhecer um banco copiado de outro.
fn maquina() -> String {
    for p in ["/etc/machine-id", "/var/lib/dbus/machine-id"] {
        if let Some(id) = std::fs::read_to_string(p).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
            return hash_de(id.as_bytes())[..16].to_string();
        }
    }
    nome_do_pc()
}

// ---------------------------------------------------------------- cliente Turso (Hrana sobre HTTP)

/// Começo dos erros de rede, que se resolvem sozinhos.
const SEM_CONEXAO: &str = "sem conexão com a nuvem";

struct Remoto {
    cfg: Config,
    http: reqwest::blocking::Client,
}

fn txt(s: &str) -> Value {
    json!({ "type": "text", "value": s })
}
fn int(n: i64) -> Value {
    json!({ "type": "integer", "value": n.to_string() })
}
fn blob(b: &[u8]) -> Value {
    json!({ "type": "blob", "base64": base64::engine::general_purpose::STANDARD_NO_PAD.encode(b) })
}
fn sql(s: &str, args: Vec<Value>) -> Value {
    json!({ "type": "execute", "stmt": { "sql": s, "args": args } })
}

fn cel_txt(v: &Value) -> Option<String> {
    v.get("value").and_then(Value::as_str).map(str::to_string)
}
fn cel_int(v: &Value) -> Option<i64> {
    match v.get("value") {
        Some(Value::String(s)) => s.parse().ok(),
        Some(Value::Number(n)) => n.as_i64(),
        _ => None,
    }
}
fn cel_blob(v: &Value) -> Option<Vec<u8>> {
    let s = v.get("base64")?.as_str()?;
    let e = &base64::engine::general_purpose::STANDARD_NO_PAD;
    e.decode(s.trim_end_matches('=')).ok()
}

fn para_hrana(v: Valor) -> Value {
    match v {
        Valor::Null => json!({ "type": "null" }),
        Valor::Integer(n) => int(n),
        Valor::Real(f) => json!({ "type": "float", "value": f }),
        Valor::Text(s) => txt(&s),
        Valor::Blob(b) => blob(&b),
    }
}

fn de_hrana(v: &Value) -> Valor {
    match v.get("type").and_then(Value::as_str) {
        Some("integer") => cel_int(v).map_or(Valor::Null, Valor::Integer),
        Some("float") => v["value"].as_f64().map_or(Valor::Null, Valor::Real),
        Some("text") => cel_txt(v).map_or(Valor::Null, Valor::Text),
        Some("blob") => cel_blob(v).map_or(Valor::Null, Valor::Blob),
        _ => Valor::Null,
    }
}

/// Linhas de um `execute`.
type Res = Vec<Vec<Value>>;

impl Deposito for Remoto {
    fn executar(&self, cmds: Vec<(&str, Vec<Valor>)>) -> Result<Vec<Vec<Vec<Valor>>>, String> {
        let reqs = cmds.into_iter().map(|(s, a)| sql(s, a.into_iter().map(para_hrana).collect())).collect();
        let r = self.comandos(reqs)?;
        Ok(r.iter().map(|res| res.iter().map(|l| l.iter().map(de_hrana).collect()).collect()).collect())
    }
}

impl Remoto {
    fn novo(cfg: Config) -> Result<Remoto, String> {
        let http = reqwest::blocking::Client::builder()
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(30))
            // A nuvem fecha conexões paradas; menor que o intervalo entre as voltas.
            .pool_idle_timeout(Duration::from_secs(2))
            .build()
            .map_err(|e| e.to_string())?;
        Ok(Remoto { cfg, http })
    }

    /// Manda os comandos em ordem e para no primeiro erro.
    fn comandos(&self, mut reqs: Vec<Value>) -> Result<Vec<Res>, String> {
        let esperados = reqs.len();
        reqs.push(json!({ "type": "close" }));
        let corpo = json!({ "baton": null, "requests": reqs });
        let mandar = || self.http.post(format!("{}/v2/pipeline", self.cfg.url)).bearer_auth(&self.cfg.token).json(&corpo).send();
        let resp = match mandar() {
            // A conexão reaproveitada morreu no caminho. Repetir é seguro: nenhum comando daqui conta duas vezes.
            Err(e) if !e.is_timeout() && !e.is_connect() => mandar(),
            r => r,
        }
        // Sem o endereço no texto: o aviso aparece na tela.
        .map_err(|e| format!("{SEM_CONEXAO} ({})", e.without_url()))?;
        let status = resp.status();
        let v: Value = match resp.json() {
            Ok(v) => v,
            Err(_) if status.is_server_error() => return Err(format!("{SEM_CONEXAO} (a nuvem respondeu {status})")),
            Err(e) if status.is_success() => return Err(format!("{SEM_CONEXAO} ({})", e.without_url())),
            Err(_) => Value::Null,
        };
        if !status.is_success() {
            return Err(format!("a nuvem respondeu {status}: {}", v.get("message").and_then(Value::as_str).unwrap_or("")));
        }
        let mut saida = Vec::new();
        for r in v.get("results").and_then(Value::as_array).cloned().unwrap_or_default() {
            if r.get("type").and_then(Value::as_str) != Some("ok") {
                return Err(format!("erro na nuvem: {}", r["error"]["message"].as_str().unwrap_or("erro desconhecido")));
            }
            let res = &r["response"]["result"];
            if !res.is_null() {
                let linhas = res["rows"].as_array().cloned().unwrap_or_default();
                saida.push(linhas.into_iter().map(|l| l.as_array().cloned().unwrap_or_default()).collect());
            }
        }
        if saida.len() != esperados {
            return Err(format!("{SEM_CONEXAO} (resposta incompleta)"));
        }
        Ok(saida)
    }

    /// Há uma cópia inteira deixada pelo app antigo?
    fn tem_copia_antiga(&self) -> Result<bool, String> {
        let r = self.comandos(vec![sql("SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'nuvem_estado'", vec![])])?;
        Ok(r.first().is_some_and(|l| !l.is_empty()))
    }

    fn versao_antiga(&self) -> Result<i64, String> {
        let r = self.comandos(vec![sql("SELECT versao FROM nuvem_estado WHERE id = 1", vec![])])?;
        Ok(r.first().and_then(|l| l.first()).and_then(|l| cel_int(l.first()?)).unwrap_or(0))
    }

    /// Prende a trava do app antigo: ele passa a avisar que precisa atualizar.
    fn aposentar_copia_antiga(&self) -> Result<(), String> {
        if !self.tem_copia_antiga()? {
            return Ok(());
        }
        self.comandos(vec![sql(
            "UPDATE nuvem_estado SET trava_pc = 'sincronizacao-por-registro',
                 trava_nome = 'outro PC com a versão nova do Horlux (atualize este)', trava_desde = ?1, trava_renovada = 4102444800
             WHERE id = 1",
            vec![int(agora())],
        )])
        .map(|_| ())
    }

    /// Nome → (hash, pedaços). `tabela`: `sync_arquivos` ou a antiga `nuvem_arquivos`.
    fn lista(&self, tabela: &str) -> Result<BTreeMap<String, (String, i64)>, String> {
        let r = self.comandos(vec![sql(&format!("SELECT nome, hash, pedacos FROM {tabela}"), vec![])])?;
        Ok(r.into_iter()
            .flatten()
            .filter_map(|l| Some((cel_txt(l.first()?)?, (cel_txt(l.get(1)?)?, cel_int(l.get(2)?)?))))
            .collect())
    }

    fn baixar(&self, tabela: &str, hash: &str, pedacos: i64) -> Result<Vec<u8>, String> {
        let mut dados = Vec::new();
        let mut idx = 0;
        while idx < pedacos {
            let fim = (idx + PEDACOS_POR_ENVIO as i64).min(pedacos);
            let r = self.comandos(vec![sql(
                &format!("SELECT dados FROM {tabela} WHERE hash = ?1 AND idx >= ?2 AND idx < ?3 ORDER BY idx"),
                vec![txt(hash), int(idx), int(fim)],
            )])?;
            let linhas: Vec<_> = r.into_iter().flatten().collect();
            if linhas.len() as i64 != fim - idx {
                return Err(format!("faltam pedaços de {hash} na nuvem"));
            }
            for l in linhas {
                dados.extend(l.first().and_then(cel_blob).ok_or("pedaço ilegível")?);
            }
            idx = fim;
        }
        if hash_de(&dados) != hash {
            return Err("arquivo baixado não bate com o hash".into());
        }
        Ok(dados)
    }

    /// Os pedaços vão antes do nome: ninguém vê um arquivo pela metade.
    fn subir(&self, nome: &str, dados: &[u8]) -> Result<(), String> {
        let hash = hash_de(dados);
        let pedacos: Vec<&[u8]> = if dados.is_empty() { vec![&[][..]] } else { dados.chunks(PEDACO).collect() };
        for (n, grupo) in pedacos.chunks(PEDACOS_POR_ENVIO).enumerate() {
            let reqs = grupo
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    sql(
                        "INSERT OR REPLACE INTO sync_pedacos (hash, idx, dados) VALUES (?1, ?2, ?3)",
                        vec![txt(&hash), int((n * PEDACOS_POR_ENVIO + i) as i64), blob(p)],
                    )
                })
                .collect();
            self.comandos(reqs)?;
        }
        self.comandos(vec![sql(
            "INSERT OR IGNORE INTO sync_arquivos (nome, hash, pedacos) VALUES (?1, ?2, ?3)",
            vec![txt(nome), txt(&hash), int(n_pedacos(dados.len()))],
        )])
        .map(|_| ())
    }
}

fn n_pedacos(tamanho: usize) -> i64 {
    tamanho.div_ceil(PEDACO).max(1) as i64
}

// ---------------------------------------------------------------- arquivos locais

/// Cópia consistente de um banco SQLite em uso (inclui o que está no WAL).
fn instantaneo(db: &Path, base: &Path) -> Result<Option<Vec<u8>>, String> {
    if !db.exists() {
        return Ok(None);
    }
    let tmp = base.join(format!(".nuvem-{}.db", std::process::id()));
    let _ = std::fs::remove_file(&tmp);
    let conn = rusqlite::Connection::open(db).map_err(|e| e.to_string())?;
    conn.busy_timeout(Duration::from_secs(10)).map_err(|e| e.to_string())?;
    conn.execute("VACUUM INTO ?1", [tmp.to_string_lossy()]).map_err(|e| format!("cópia de {}: {e}", db.display()))?;
    drop(conn);
    let dados = std::fs::read(&tmp).map_err(|e| e.to_string());
    let _ = std::fs::remove_file(&tmp);
    dados.map(Some)
}

fn listar_refs(dir: &Path, prefixo: &str, saida: &mut Vec<(String, PathBuf)>) {
    let Ok(entradas) = std::fs::read_dir(dir) else { return };
    for e in entradas.flatten() {
        let nome = e.file_name().to_string_lossy().to_string();
        if nome.starts_with('.') {
            continue;
        }
        let p = e.path();
        if p.is_dir() {
            listar_refs(&p, &format!("{prefixo}{nome}/"), saida);
        } else {
            saida.push((format!("{prefixo}{nome}"), p));
        }
    }
}

/// Onde fica uma imagem de `refs/`. Recusa nomes que saiam da pasta.
fn destino(refs: &Path, nome: &str) -> Result<PathBuf, String> {
    let rel = Path::new(nome.strip_prefix("refs/").ok_or_else(|| format!("arquivo desconhecido: {nome}"))?);
    if rel.as_os_str().is_empty() || nome.contains('\\') || rel.components().any(|p| !matches!(p, Component::Normal(_))) {
        return Err(format!("caminho inválido: {nome}"));
    }
    Ok(refs.join(rel))
}

fn gravar(p: &Path, dados: &[u8]) -> Result<(), String> {
    if let Some(dir) = p.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let tmp = p.with_file_name(format!(".{}.{}.tmp", p.file_name().unwrap_or_default().to_string_lossy(), std::process::id()));
    std::fs::write(&tmp, dados).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, p).map_err(|e| e.to_string())
}

/// Cópia do banco antes de entrar na nuvem, ao lado dele.
fn copia_de_seguranca(conn: &Connection, db: &Path) -> Result<(), String> {
    let nome = db.file_stem().unwrap_or_default().to_string_lossy().to_string();
    let mut p = db.with_file_name(format!("{nome}-backup-antes-da-sincronizacao-{}.db", agora()));
    let mut i = 2;
    while p.exists() {
        p = db.with_file_name(format!("{nome}-backup-antes-da-sincronizacao-{}-{i}.db", agora()));
        i += 1;
    }
    conn.execute("VACUUM INTO ?1", [p.to_string_lossy()]).map(|_| ()).map_err(|e| format!("não consegui fazer a cópia de segurança: {e}"))
}

// ---------------------------------------------------------------- sincronização

/// O que uma volta precisa. Fica atrás de um `Mutex`: uma volta por vez.
struct Motor {
    cam: Caminhos,
    remoto: Remoto,
    maquina: String,
    pc_nome: String,
    antigo: Antigo,
    brain_intacto: bool,
    conversas_intacto: bool,
    bancos: Option<(Connection, Connection)>,
    preparado: bool,
    imagens_em: Option<Instant>,
}

impl Motor {
    fn volta(&mut self) -> Result<(Mudou, bool), String> {
        if self.bancos.is_none() {
            let brain = (CEREBRO.abrir)(&self.cam.brain)?;
            if let Some(dir) = self.cam.conversas.parent() {
                std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
            }
            let conversas = (CONVERSAS.abrir)(&self.cam.conversas)?;
            conversas.busy_timeout(Duration::from_secs(10)).map_err(|e| e.to_string())?;
            self.bancos = Some((brain, conversas));
        }
        // Depois de abrir os bancos: sem rede, a tela ainda mostra quanto falta enviar.
        if !self.preparado {
            sincronia::preparar_nuvem(&self.remoto)?;
            self.preparado = true;
        }
        let (brain, conversas) = self.bancos.as_ref().ok_or("bancos fechados")?;
        let eu = Eu { maquina: &self.maquina, nome: &self.pc_nome, nuvem: &self.remoto.cfg.url };
        let tmp = self.cam.base.join(format!(".entrada-{}", std::process::id()));

        let mut mudou = Mudou::default();
        let mut desatualizado = false;
        for (b, conn, db, intacto) in [
            (&CEREBRO, brain, &self.cam.brain, self.brain_intacto),
            (&CONVERSAS, conversas, &self.cam.conversas, self.conversas_intacto),
        ] {
            let legado = || self.copia_antiga(b, &tmp, intacto);
            let backup = |c: &Connection| copia_de_seguranca(c, db);
            let r = sincronia::sincronizar(conn, b, &self.remoto, &eu, &Entrada { legado: &legado, backup: &backup });
            let _ = std::fs::remove_dir_all(&tmp);
            let r = r?;
            if r.base_pronta && b.nome == CEREBRO.nome {
                self.remoto.aposentar_copia_antiga()?;
            }
            let chegou = r.recebidos > 0 || r.entrou;
            if b.nome == CEREBRO.nome {
                mudou.brain = chegou;
            } else {
                mudou.conversas = chegou;
            }
            desatualizado |= r.desatualizado;
        }
        if mudou.brain || self.imagens_em.is_none_or(|t| t.elapsed() >= IMAGENS_A_CADA) {
            mudou.imagens = self.imagens()?;
            self.imagens_em = Some(Instant::now());
        }
        Ok((mudou, desatualizado))
    }

    /// A cópia inteira que o app antigo deixou, se for mais nova que a daqui.
    fn copia_antiga(&self, b: &sincronia::Banco, tmp: &Path, intacto: bool) -> Result<Option<Legado>, String> {
        if !self.remoto.tem_copia_antiga()? || self.remoto.versao_antiga()? <= self.antigo.versao {
            return Ok(None);
        }
        let nome = format!("{}.db", b.nome);
        let Some((hash, pedacos)) = self.remoto.lista("nuvem_arquivos")?.remove(&nome) else { return Ok(None) };
        let p = tmp.join(&nome);
        gravar(&p, &self.remoto.baixar("nuvem_pedacos", &hash, pedacos)?)?;
        Ok(Some(Legado { conn: (b.abrir)(&p)?, sem_mudancas_locais: intacto }))
    }

    /// Imagens só se somam: a pasta de cada ref tem nome único e nunca é
    /// reescrita. Devolve se baixou alguma.
    fn imagens(&self) -> Result<bool, String> {
        let mut locais = Vec::new();
        listar_refs(&self.cam.refs, "refs/", &mut locais);
        let locais: BTreeMap<String, PathBuf> = locais.into_iter().collect();
        let na_nuvem = self.remoto.lista("sync_arquivos")?;
        for (nome, p) in locais.iter().filter(|(n, _)| !na_nuvem.contains_key(*n)) {
            self.remoto.subir(nome, &std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()))?)?;
        }
        let mut faltam: Vec<_> = na_nuvem.into_iter().map(|(n, a)| (n, a, "sync_pedacos")).collect();
        if self.imagens_em.is_none() && self.remoto.tem_copia_antiga()? {
            faltam.extend(self.remoto.lista("nuvem_arquivos")?.into_iter().map(|(n, a)| (n, a, "nuvem_pedacos")));
        }
        let mut baixou = false;
        for (nome, (hash, pedacos), tabela) in faltam {
            if !nome.starts_with("refs/") || locais.contains_key(&nome) {
                continue;
            }
            let p = destino(&self.cam.refs, &nome)?;
            if !p.exists() {
                gravar(&p, &self.remoto.baixar(tabela, &hash, pedacos)?)?;
                baixou = true;
            }
        }
        Ok(baixou)
    }

    fn pendentes(&self) -> i64 {
        self.bancos.as_ref().map_or(0, |(a, b)| sincronia::pendentes(a) + sincronia::pendentes(b))
    }
}

/// A parte que a interface, o fio de fundo e o encerramento dividem.
struct Partes {
    /// `None`: nuvem desligada.
    motor: Mutex<Option<Motor>>,
    status: Mutex<Status>,
    parar: AtomicBool,
    avisar: Avisar,
}

impl Partes {
    fn status(&self) -> Status {
        self.status.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Uma volta, com o status e o aviso à interface. Devolve se deu certo.
    fn volta(&self) -> bool {
        let mut g = self.motor.lock().unwrap_or_else(|e| e.into_inner());
        let Some(m) = g.as_mut() else { return true };
        let r = m.volta();
        let mut st = Status { pendentes: m.pendentes(), ultima_sync: self.status().ultima_sync, ..Status::novo("ok", &m.pc_nome) };
        let mut mudou = Mudou::default();
        let certo = r.is_ok();
        match r {
            Ok((x, desatualizado)) => {
                mudou = x;
                st.ultima_sync = Some(agora());
                if desatualizado {
                    st.modo = "atualizar";
                    st.aviso = Some("Outro PC usa uma versão mais nova do Horlux. Atualize este para receber as mudanças de lá.".into());
                }
            }
            Err(e) => {
                st.modo = if e.starts_with(SEM_CONEXAO) || e.starts_with("esperando") {
                    "offline"
                } else if e.starts_with("atualize") {
                    "atualizar"
                } else {
                    "erro"
                };
                st.aviso = Some(e);
            }
        }
        drop(g);
        *self.status.lock().unwrap_or_else(|e| e.into_inner()) = st.clone();
        (self.avisar)(&st, mudou);
        certo
    }
}

pub struct Nuvem {
    partes: Arc<Partes>,
    fio: Option<std::thread::JoinHandle<()>>,
}

/// Começa a sincronizar em segundo plano, sem segurar quem chamou.
pub fn iniciar(origem: &'static str, avisar: Option<Avisar>) -> Nuvem {
    let mut n = preparar(avisar);
    let st = n.status();
    if st.modo == "sincronizando" {
        let p = n.partes.clone();
        let normal = if origem == "app" { VOLTA_APP } else { VOLTA_MCP };
        n.fio = Some(std::thread::spawn(move || {
            let mut espera = normal;
            let mut avisado = None;
            while !p.parar.load(Ordering::Relaxed) {
                espera = if p.volta() { normal } else { (espera * 2).min(ESPERA_MAXIMA) };
                let aviso = p.status().aviso;
                if aviso != avisado {
                    eprintln!("horlux {origem}: nuvem: {}", aviso.as_deref().unwrap_or("ok"));
                    avisado = aviso;
                }
                let fim = Instant::now() + espera;
                while Instant::now() < fim && !p.parar.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_millis(200));
                }
            }
        }));
    } else if let Some(a) = &st.aviso {
        eprintln!("horlux {origem}: nuvem: {a}");
    }
    n
}

fn preparar(avisar: Option<Avisar>) -> Nuvem {
    let pc_nome = nome_do_pc();
    let (motor, status) = match caminhos() {
        Err(e) => (None, erro(&pc_nome, e)),
        Ok(cam) => match config(&cam.base).map(Remoto::novo) {
            None => (None, Status::novo("desligado", &pc_nome)),
            Some(Err(e)) => (None, erro(&pc_nome, e)),
            Some(Ok(remoto)) => {
                // Antes de qualquer um abrir os bancos: ver `Antigo::intacto`.
                let antigo = Antigo::carregar(&cam.base);
                let m = Motor {
                    brain_intacto: antigo.intacto("brain.db", &cam.brain, &cam.base),
                    conversas_intacto: antigo.intacto("conversas.db", &cam.conversas, &cam.base),
                    antigo,
                    cam,
                    remoto,
                    maquina: maquina(),
                    pc_nome: pc_nome.clone(),
                    bancos: None,
                    preparado: false,
                    imagens_em: None,
                };
                (Some(m), Status::novo("sincronizando", &pc_nome))
            }
        },
    };
    let partes = Partes {
        motor: Mutex::new(motor),
        status: Mutex::new(status),
        parar: AtomicBool::new(false),
        avisar: avisar.unwrap_or_else(|| Arc::new(|_, _| {})),
    };
    Nuvem { partes: Arc::new(partes), fio: None }
}

fn erro(pc_nome: &str, msg: String) -> Status {
    Status { aviso: Some(msg), ..Status::novo("erro", pc_nome) }
}

impl Nuvem {
    pub fn status(&self) -> Status {
        self.partes.status()
    }

    /// Para o fio e envia o que ainda falta. Sem rede, fica para a próxima vez.
    pub fn encerrar(mut self) {
        self.partes.parar.store(true, Ordering::Relaxed);
        if let Some(f) = self.fio.take() {
            let _ = f.join();
        }
        let falta = self.partes.motor.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|m| m.pendentes() > 0);
        if falta && self.status().modo != "offline" {
            self.partes.volta();
        }
    }
}

// ---------------------------------------------------------------- comandos Tauri

/// Estado gerenciado pelo app. `None` depois de encerrar.
#[derive(Default)]
pub struct NuvemState(pub Mutex<Option<Nuvem>>);

/// O cliente HTTP síncrono não pode rodar dentro do runtime async: cada
/// chamada vai para uma thread própria.
fn fora<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    std::thread::spawn(f).join().expect("thread da nuvem caiu")
}

fn status_de(estado: &NuvemState) -> Status {
    let g = estado.0.lock().unwrap_or_else(|e| e.into_inner());
    g.as_ref().map_or_else(|| Status::novo("desligado", &nome_do_pc()), Nuvem::status)
}

/// Sincroniza com avisos à janela: `nuvem:status` a cada volta e `nuvem:mudou`
/// quando algo chegou de outro PC.
pub fn iniciar_no_app(app: &tauri::AppHandle) -> Nuvem {
    use tauri::Emitter;
    let app = app.clone();
    iniciar(
        "app",
        Some(Arc::new(move |st, mudou| {
            let _ = app.emit("nuvem:status", st);
            if mudou != Mudou::default() {
                let _ = app.emit("nuvem:mudou", mudou);
            }
        })),
    )
}

#[tauri::command]
pub fn nuvem_status(estado: tauri::State<'_, NuvemState>) -> Status {
    status_de(&estado)
}

#[tauri::command]
pub async fn nuvem_sincronizar(app: tauri::AppHandle) -> Status {
    use tauri::Manager;
    fora(move || {
        let estado = app.state::<NuvemState>();
        let partes = estado.0.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|n| n.partes.clone());
        if let Some(p) = partes {
            p.volta();
        }
        status_de(&estado)
    })
}

/// O que a tela de configuração mostra. O token nunca volta para a interface.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigNuvem {
    pub url: Option<String>,
    pub tem_token: bool,
    pub status: Status,
}

#[tauri::command]
pub fn nuvem_config_ler(estado: tauri::State<'_, NuvemState>) -> Result<ConfigNuvem, String> {
    let base = caminhos()?.base;
    Ok(ConfigNuvem {
        url: ler_url(&base),
        tem_token: ler_token(&base).is_some(),
        status: status_de(&estado),
    })
}

/// Testa a conexão, salva e reinicia a sincronização. Token vazio mantém o salvo.
#[tauri::command]
pub async fn nuvem_config_salvar(app: tauri::AppHandle, url: String, token: Option<String>) -> Result<Status, String> {
    fora(move || {
        let base = caminhos()?.base;
        let url = url.trim().to_string();
        if !(url.starts_with("libsql://") || url.starts_with("https://")) {
            return Err("O endereço começa com libsql:// (copie do painel da Turso).".into());
        }
        let token = match token.map(|t| t.trim().to_string()).filter(|t| !t.is_empty()) {
            Some(t) => t,
            None => ler_token(&base).ok_or("Cole o token do banco.")?,
        };
        let teste = Remoto::novo(Config { url: normalizar_url(&url), token: token.clone() })?;
        sincronia::preparar_nuvem(&teste).map_err(|e| format!("Não conectou: {e}"))?;
        salvar_config(&base, &url, &token)?;
        reiniciar(&app)
    })
}

#[tauri::command]
pub async fn nuvem_config_remover(app: tauri::AppHandle) -> Result<Status, String> {
    use tauri::Manager;
    fora(move || {
        let estado = app.state::<NuvemState>();
        let antiga = estado.0.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(n) = antiga {
            n.encerrar(); // envia o que falta antes de desligar
        }
        apagar_config(&caminhos()?.base);
        let st = Status::novo("desligado", &nome_do_pc());
        let _ = tauri::Emitter::emit(&app, "nuvem:status", &st);
        Ok(st)
    })
}

/// Encerra a sincronização atual e começa outra com a config nova.
fn reiniciar(app: &tauri::AppHandle) -> Result<Status, String> {
    use tauri::Manager;
    let estado = app.state::<NuvemState>();
    let antiga = estado.0.lock().unwrap_or_else(|e| e.into_inner()).take();
    if let Some(n) = antiga {
        n.encerrar();
    }
    let nova = iniciar_no_app(app);
    let st = nova.status();
    *estado.0.lock().unwrap_or_else(|e| e.into_inner()) = Some(nova);
    Ok(st)
}

/// `horlux nuvem`: uma volta agora, pelo terminal.
pub fn cli() {
    let n = preparar(None);
    n.partes.volta();
    println!("{}", serde_json::to_string_pretty(&n.status()).unwrap_or_default());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn destino_recusa_caminhos_para_fora() {
        let r = Path::new("/b/refs");
        assert_eq!(destino(r, "refs/x/a.png").unwrap(), PathBuf::from("/b/refs/x/a.png"));
        for ruim in ["refs/../segredo", "refs//etc/passwd", "outro.db", "refs/", "refs/..\\x"] {
            assert!(destino(r, ruim).is_err(), "{ruim}");
        }
    }

    #[test]
    fn conexao_reaproveitada_que_morreu_e_refeita() {
        use std::io::{Read, Write};
        let porta = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", porta.local_addr().unwrap());
        let servidor = std::thread::spawn(move || {
            let mut pedidos = 0;
            for responde in [vec![true, false], vec![true]] {
                let (mut c, _) = porta.accept().unwrap();
                for r in responde {
                    let mut b = [0u8; 8192];
                    assert!(c.read(&mut b).unwrap() > 0);
                    pedidos += 1;
                    if r {
                        let corpo = r#"{"results":[{"type":"ok","response":{"type":"close"}}]}"#;
                        write!(c, "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\r\n{corpo}", corpo.len()).unwrap();
                    }
                }
            }
            pedidos
        });
        let r = Remoto::novo(Config { url, token: "t".into() }).unwrap();
        r.comandos(vec![]).unwrap();
        r.comandos(vec![]).unwrap(); // a mesma conexão cai sem responder
        assert_eq!(servidor.join().unwrap(), 3);
    }

    #[test]
    fn pedacos_cobrem_o_arquivo() {
        assert_eq!(n_pedacos(0), 1);
        assert_eq!(n_pedacos(PEDACO), 1);
        assert_eq!(n_pedacos(PEDACO + 1), 2);
    }

    #[test]
    fn url_da_turso_vira_https() {
        assert_eq!(normalizar_url(" libsql://x.turso.io/ "), "https://x.turso.io");
        assert_eq!(normalizar_url("https://x.turso.io"), "https://x.turso.io");
    }

    #[test]
    fn instantaneo_e_estavel() {
        let dir = std::env::temp_dir().join(format!("horlux-nuvem-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("a.db");
        let c = rusqlite::Connection::open(&db).unwrap();
        c.execute_batch("PRAGMA journal_mode=WAL; CREATE TABLE t(x); INSERT INTO t VALUES (1);").unwrap();
        let a = instantaneo(&db, &dir).unwrap().unwrap();
        let b = instantaneo(&db, &dir).unwrap().unwrap();
        assert_eq!(hash_de(&a), hash_de(&b), "sem mudança, a cópia tem que dar o mesmo hash");
        c.execute("INSERT INTO t VALUES (2)", []).unwrap();
        let d = instantaneo(&db, &dir).unwrap().unwrap();
        assert_ne!(hash_de(&a), hash_de(&d));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
