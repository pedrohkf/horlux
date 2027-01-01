//! O que deu certo e serve de novo: um script, uma receita (como pesquisar num site) ou um componente do
//! projeto. O agente guarda uma vez com `tool_save`; as próximas conversas recebem a lista e usam.
//!
//! É uma memória comum (escopo `ferramenta`), no projeto dela ou em `ferramentas`, que vale para todos. O
//! script mora no texto da memória e só vira arquivo quando alguém abre: assim ele vai para os outros PCs
//! com a sincronização. Rodar continua passando pela aprovação, que mostra o código.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use rusqlite::params;
use serde::Deserialize;

use super::db::{default_path, slug, Brain, BrainError, Memory, NewMemory};
use super::entregas::{descrever, resolver, NovoPonteiro};

pub const ESCOPO: &str = "ferramenta";
/// O projeto das que servem em qualquer lugar.
pub const GERAL: &str = "ferramentas";
const PASTA: &str = "ferramentas";
const NOME_MAX: usize = 80;
const QUANDO_MAX: usize = 300;
const COMO_MAX: usize = 4000;
const CODIGO_MAX: usize = 20_000;
/// O que entra na mensagem de quem começa.
const PARECIDAS: usize = 4;
const MAIS_USADAS: usize = 2;
/// Falhou tantas vezes a mais do que funcionou: sai da lista até alguém consertar.
const FALHAS_MAX: i64 = 3;
const CERCA: &str = "`````";
/// Começos de chave conhecidos. Pega o descuido, não é um cofre.
const SEGREDOS: &[&str] = &["sk-ant-", "sk-proj-", "ghp_", "gho_", "github_pat_", "AKIA", "xoxb-", "xoxp-", "-----BEGIN"];
/// Palavras de pedido que não dizem o assunto.
const VAZIAS: &[&str] = &["para", "como", "esse", "essa", "isso", "este", "esta", "fazer", "faca", "quero", "preciso", "mais", "pode", "projeto", "criar", "crie", "novo", "nova", "usar", "quando", "sobre", "onde", "todos", "todas", "uma", "voce"];

#[derive(Debug, Default, Clone, Deserialize)]
#[serde(default)]
pub struct Ferramenta {
    pub name: String,
    /// `script`, `recipe` ou `component`.
    pub kind: String,
    pub when: String,
    pub how: String,
    /// O script que o agente rodou. O app copia: mandar o código de novo só gastaria.
    pub path: String,
    pub pointers: Vec<NovoPonteiro>,
    pub everywhere: bool,
}

fn tipo(kind: &str) -> Option<&'static str> {
    Some(match kind {
        "script" => "script",
        "recipe" => "receita",
        "component" => "componente",
        _ => return None,
    })
}

fn nome_de_arquivo(n: &str) -> bool {
    !n.is_empty() && n.len() <= 60 && !n.starts_with(['.', '-']) && n.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
}

/// O tipo e, se houver, o arquivo e o código que `save_tool` escreveu.
fn partes(texto: &str) -> (&str, Option<(&str, &str)>) {
    let tipo = texto.lines().next().and_then(|l| l.strip_prefix("**Tipo:** ")).unwrap_or("receita");
    let codigo = texto.rsplit_once(&format!("\n{CERCA} ")).and_then(|(_, r)| {
        let (nome, resto) = r.split_once('\n')?;
        Some((nome, resto.strip_suffix(&format!("\n{CERCA}"))?)).filter(|(n, _)| nome_de_arquivo(n))
    });
    (tipo, codigo)
}

/// O nome e o código de um script do projeto, da pasta temporária ou de uma ferramenta aberta. De outro lugar
/// não: a memória vai para a nuvem, e um caminho errado levaria um arquivo pessoal junto.
fn ler_script(pasta: &Path, caminho: &str) -> Result<(String, String), String> {
    let real = pasta.join(caminho.trim()).canonicalize().map_err(|_| "'path': não achei o script")?;
    let pode = [Some(pasta.to_path_buf()), Some(std::env::temp_dir()), raiz().ok()].into_iter().flatten().filter_map(|p| p.canonicalize().ok()).any(|p| real.starts_with(p));
    if !pode {
        return Err("'path': o script precisa estar no projeto ou na pasta temporária".into());
    }
    let nome = real.file_name().unwrap_or_default().to_string_lossy().into_owned();
    if !real.is_file() || !nome_de_arquivo(&nome) {
        return Err("'path': o nome do arquivo só pode ter letras, números, ponto, traço e _".into());
    }
    if real.metadata().map_or(true, |m| m.len() > CODIGO_MAX as u64) {
        return Err(format!("'path': o script passa de {CODIGO_MAX} bytes"));
    }
    let codigo = std::fs::read_to_string(&real).map_err(|_| "'path': não é um arquivo de texto")?;
    if codigo.trim().is_empty() || codigo.contains(CERCA) {
        return Err("'path': o script está vazio ou tem cinco crases seguidas".into());
    }
    Ok((nome, codigo))
}

fn raiz() -> Result<PathBuf, BrainError> {
    Ok(default_path()?.parent().map(Path::to_path_buf).unwrap_or_default().join(PASTA))
}

/// Escreve o script no disco, sempre do que está na memória, e devolve o caminho.
fn escrever(raiz: &Path, m: &Memory) -> Result<Option<PathBuf>, BrainError> {
    let (_, Some((nome, codigo))) = partes(&m.content) else { return Ok(None) };
    let dir = raiz.join(format!("{}-{}", slug(&m.title), m.id));
    let erro = |e: std::io::Error| BrainError::msg(format!("Não consegui preparar a ferramenta: {e}"));
    std::fs::create_dir_all(&dir).map_err(erro)?;
    std::fs::write(dir.join(nome), codigo).map_err(erro)?;
    Ok(Some(dir.join(nome)))
}

/// A ferramenta aberta por `read`: o texto, com o caminho do script no lugar de `{arquivo}`.
pub fn abrir(m: &Memory, pasta: Option<&Path>) -> Result<String, BrainError> {
    let mut t = m.content.clone();
    if let Some(p) = escrever(&raiz()?, m)? {
        let p = p.to_string_lossy();
        t = format!("{}\n\nReady to run at: {p}", t.replace("{arquivo}", &p));
    }
    if let Some(pasta) = pasta {
        for p in resolver(pasta, &m.evidence, false) {
            t.push_str(&format!("\n- {}", descrever(&p)));
        }
    }
    Ok(t)
}

/// As ferramentas que um comando usa: o número e a pasta de cada uma.
pub fn no_comando(comando: &str) -> Vec<(i64, String)> {
    let mut vistas = HashSet::new();
    comando
        .match_indices(&format!("/{PASTA}/"))
        .filter_map(|(i, m)| {
            let dir: String = comando[i + m.len()..].chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect();
            Some((dir.rsplit_once('-')?.1.parse().ok()?, dir))
        })
        .filter(|(id, _)| vistas.insert(*id))
        .collect()
}

/// O código que o comando vai rodar, para a pessoa conferir antes de permitir. Lido do disco: é o que roda.
pub fn codigo_do_comando(comando: &str) -> Option<String> {
    let raiz = raiz().ok()?;
    let l: Vec<String> = no_comando(comando)
        .into_iter()
        .flat_map(|(_, dir)| std::fs::read_dir(raiz.join(dir)).into_iter().flatten().flatten())
        .filter_map(|a| Some(format!("--- {} (ferramenta guardada)\n{}", a.file_name().to_string_lossy(), std::fs::read_to_string(a.path()).ok()?)))
        .collect();
    (!l.is_empty()).then(|| l.join("\n\n"))
}

/// Os começos das palavras que dizem o assunto: "pesquisar" e "pesquisa" contam como a mesma.
fn assuntos(texto: &str) -> HashSet<String> {
    texto
        .split(|c: char| !c.is_alphanumeric())
        .map(slug)
        .filter(|p| p.chars().count() >= 4 && !VAZIAS.contains(&p.as_str()))
        .map(|p| p.chars().take(5).collect())
        .collect()
}

impl Brain {
    /// Guarda, ou troca a que tem o mesmo nome no mesmo lugar.
    pub fn save_tool(&self, project: &str, agente: &str, pasta: &Path, f: &Ferramenta) -> Result<i64, BrainError> {
        let tipo = tipo(&f.kind).ok_or_else(|| BrainError::msg("'kind' é script, recipe ou component"))?;
        let (nome, quando, como) = (f.name.trim(), f.when.trim(), f.how.trim());
        let mut erros = vec![];
        if slug(nome).is_empty() || nome.chars().count() > NOME_MAX {
            erros.push(format!("'name' vai de 1 a {NOME_MAX} letras"));
        }
        if quando.is_empty() || quando.chars().count() > QUANDO_MAX {
            erros.push(format!("'when' vai de 1 a {QUANDO_MAX} letras"));
        }
        if como.is_empty() || como.chars().count() > COMO_MAX {
            erros.push(format!("'how' vai de 1 a {COMO_MAX} letras"));
        }
        let mut script = None;
        if f.kind == "script" {
            match ler_script(pasta, &f.path) {
                Ok(s) => script = Some(s),
                Err(e) => erros.push(e),
            }
            if !como.contains("{arquivo}") {
                erros.push("'how' traz o comando com {arquivo} no lugar do caminho do script".into());
            }
        }
        if f.kind == "component" && (f.pointers.is_empty() || f.everywhere) {
            erros.push("Componente precisa de 'pointers' e vale só neste projeto".into());
        }
        if f.everywhere && !f.pointers.is_empty() {
            erros.push("Com 'everywhere' não há ponteiro: outro projeto não tem esses arquivos".into());
        }
        let tudo = format!("{nome}\n{quando}\n{como}\n{}", script.as_ref().map_or("", |(_, c)| c.as_str()));
        if let Some(s) = SEGREDOS.iter().find(|s| tudo.contains(**s)) {
            erros.push(format!("Parece haver uma chave ou senha ({s}...). Leia do ambiente em vez de guardar"));
        }
        if !erros.is_empty() {
            return Err(BrainError::msg(format!("Corrija e mande de novo:\n- {}", erros.join("\n- "))));
        }
        self.check_pointers(pasta, &f.pointers)?;

        let projeto = if f.everywhere { GERAL } else { project };
        let velha = self.tools(projeto)?.into_iter().find(|m| m.project == projeto && slug(&m.title) == slug(nome)).map(|m| m.id);
        let mut texto = format!("**Tipo:** {tipo}\n\n**Quando usar:** {quando}\n\n**Como usar:**\n{como}");
        if let Some((arquivo, codigo)) = &script {
            texto.push_str(&format!("\n\n{CERCA} {arquivo}\n{}\n{CERCA}", codigo.trim_end()));
        }
        let id = self.save(&NewMemory {
            project: projeto,
            scope: ESCOPO,
            kind: "CONVENTION",
            title: nome,
            summary: Some(quando),
            content: &texto,
            sources: "",
            commit_ref: None,
            supersedes: velha,
            agent: Some(agente),
            priority: None,
        })?;
        self.add_pointers(id, pasta, &f.pointers)?;
        Ok(id)
    }

    /// As deste projeto e as que valem para todos, das que mais deram certo para as que menos.
    fn tools(&self, project: &str) -> Result<Vec<Memory>, BrainError> {
        let mut st = self.conn.prepare_cached(
            "SELECT id FROM memories WHERE scope = ?1 AND project IN (?2, ?3) AND status IN ('ACTIVE', 'NEEDS_VERIFICATION', 'DISPUTED')
             ORDER BY successful_use_count - rejected_count DESC, id DESC LIMIT 200",
        )?;
        let ids: Vec<i64> = st.query_map(params![ESCOPO, project, GERAL], |r| r.get(0))?.collect::<Result<_, _>>()?;
        ids.into_iter().filter_map(|i| self.read(i).transpose()).collect()
    }

    /// A lista que entra na mensagem, e quantas são. No meio da conversa, só as que têm muito a ver com o pedido.
    /// `roda`: este papel tem terminal de comandos; sem ele, script não serve.
    pub fn tools_block(&self, project: &str, pedido: &str, nova: bool, roda: bool) -> Result<Option<(String, usize)>, BrainError> {
        let pedido = assuntos(pedido);
        let mut l: Vec<(usize, Memory)> = self
            .tools(project)?
            .into_iter()
            .filter(|m| m.rejected_count - m.successful_use_count < FALHAS_MAX && (roda || partes(&m.content).0 != "script"))
            .map(|m| (assuntos(&format!("{} {}", m.title, m.summary)).intersection(&pedido).count(), m))
            .collect();
        // Estável: com o mesmo tanto em comum, fica na frente a que mais deu certo.
        l.sort_by_key(|(n, _)| std::cmp::Reverse(*n));
        let minimo = if nova { 1 } else { 2 };
        let (serve, resto): (Vec<_>, Vec<_>) = l.into_iter().partition(|(n, _)| *n >= minimo);
        let usadas = resto.into_iter().filter(|(_, m)| nova && m.successful_use_count > 0).take(MAIS_USADAS);
        let linhas: Vec<String> = serve
            .into_iter()
            .take(PARECIDAS)
            .chain(usadas)
            .map(|(_, m)| {
                let mut placar = String::new();
                for (n, o_que) in [(m.successful_use_count, "deu certo"), (m.rejected_count, "falhou")] {
                    if n > 0 {
                        placar.push_str(&format!(", {o_que} {n}x"));
                    }
                }
                format!("- #{} {} ({}{placar}): {}", m.id, m.title, partes(&m.content).0, m.summary)
            })
            .collect();
        Ok((!linhas.is_empty()).then(|| {
            let t = format!(
                "[Ferramentas prontas] Feitas em outras conversas e guardadas porque deram certo. Se uma serve ao pedido, abra com read e o número e use, em vez de fazer de novo. Se nenhuma serve, ignore.\n{}",
                linhas.join("\n")
            );
            (t, linhas.len())
        }))
    }

    /// O app viu o script rodar. Ferramenta que não existe mais é ignorada.
    pub fn count_tool_use(&self, id: i64, deu_certo: bool, agente: &str) -> Result<(), BrainError> {
        if self.read(id)?.is_some_and(|m| m.scope == ESCOPO) {
            self.add_feedback(id, if deu_certo { "USEFUL" } else { "INCORRECT" }, Some(agente), Some("O app viu o script rodar"))?;
        }
        Ok(())
    }

    pub fn forget_tool(&self, id: i64) -> Result<(), BrainError> {
        if !self.read(id)?.is_some_and(|m| m.scope == ESCOPO) {
            return Err(BrainError::msg(format!("#{id} não é uma ferramenta")));
        }
        self.set_status(id, super::db::STATUS_INVALIDATED)
    }
}

/// A pessoa não quer mais esta ferramenta: os agentes deixam de recebê-la. O texto continua no histórico.
#[tauri::command(async)]
pub fn brain_tool_forget(id: i64) -> Result<(), String> {
    Brain::open_default().and_then(|b| b.forget_tool(id)).map_err(|e| e.to_string())
}

#[cfg(test)]
mod testes {
    use super::*;

    fn cena(nome: &str) -> (Brain, PathBuf) {
        let d = std::env::temp_dir().join(format!("horlux-fer-{}-{nome}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("app/src")).unwrap();
        std::fs::write(d.join("app/src/Botao.tsx"), "export function Botao() {}\n").unwrap();
        std::fs::write(d.join("app/buscar.py"), "print('```')\nprint(1)\n").unwrap();
        (Brain::open(&d.join("brain.db")).unwrap(), d.join("app"))
    }

    fn script(nome: &str, quando: &str) -> Ferramenta {
        Ferramenta {
            name: nome.into(),
            kind: "script".into(),
            when: quando.into(),
            how: "python3 {arquivo} <termo>".into(),
            path: "buscar.py".into(),
            everywhere: true,
            ..Default::default()
        }
    }

    #[test]
    fn script_volta_igual_e_o_mesmo_nome_troca() {
        let (b, p) = cena("volta");
        let um = b.save_tool("app", "t--back", &p, &script("Buscar preços", "Pesquisar preço de concorrente")).unwrap();
        let m = b.read(um).unwrap().unwrap();
        let arquivo = escrever(&p.join("saida"), &m).unwrap().unwrap();
        assert_eq!(std::fs::read_to_string(&arquivo).unwrap(), "print('```')\nprint(1)");
        assert_eq!(no_comando(&format!("cd /x && python3 '/a/ferramentas/{}/buscar.py' y", arquivo.parent().unwrap().file_name().unwrap().to_string_lossy()))[0].0, um);
        assert!(no_comando("ls /a/ferramentas/ && cat /b/ferramentas/leia").is_empty());

        let dois = b.save_tool("outro", "x--qa", &p, &script("buscar precos", "Pesquisar preço de concorrente")).unwrap();
        assert_eq!(b.read(um).unwrap().unwrap().superseded_by, Some(dois));
        b.forget_tool(dois).unwrap();
        assert!(b.tools_block("app", "pesquisar preços", true, true).unwrap().is_none());
    }

    #[test]
    fn recusa_segredo_caminho_e_componente_sem_ponteiro() {
        let (b, p) = cena("recusa");
        let ruim = |f: Ferramenta| b.save_tool("app", "t--back", &p, &f).unwrap_err().to_string();
        std::fs::write(p.join("chave.py"), "K='ghp_abc'").unwrap();
        assert!(ruim(Ferramenta { path: "chave.py".into(), ..script("a", "b") }).contains("chave ou senha"));
        for x in ["", "nao.py", "/etc/hostname", "src"] {
            assert!(ruim(Ferramenta { path: x.into(), ..script("a", "b") }).contains("'path'"), "{x}");
        }
        assert!(ruim(Ferramenta { how: "python3 x".into(), ..script("a", "b") }).contains("{arquivo}"));
        let botao = Ferramenta { kind: "component".into(), everywhere: false, ..script("Botão", "Todo botão") };
        assert!(ruim(botao.clone()).contains("'pointers'"));
        let aponta = |s: &str| vec![NovoPonteiro { path: "src/Botao.tsx".into(), symbol: s.into(), ..Default::default() }];
        assert!(ruim(Ferramenta { pointers: aponta("Nada"), ..botao.clone() }).contains("Nada"));
        let id = b.save_tool("app", "t--front", &p, &Ferramenta { pointers: aponta("Botao"), ..botao }).unwrap();
        assert!(abrir(&b.read(id).unwrap().unwrap(), Some(&p)).unwrap().contains("`src/Botao.tsx:1` Botao (igual)"));
    }

    #[test]
    fn lista_so_o_que_serve_a_este_projeto_e_a_este_papel() {
        let (b, p) = cena("lista");
        let geral = b.save_tool("app", "t--back", &p, &script("Buscar preços", "Pesquisar preço em lojas")).unwrap();
        b.save_tool("outro", "x--back", &p, &Ferramenta { everywhere: false, ..script("Pesquisar no outro", "Pesquisar preço") }).unwrap();
        let ver = |pedido: &str, nova, roda| b.tools_block("app", pedido, nova, roda).unwrap();
        let (t, n) = ver("faça uma pesquisa de mercado", true, true).unwrap();
        assert!(n == 1 && t.contains(&format!("#{geral} Buscar preços (script)")), "{t}");
        assert!(ver("pesquisa", true, false).is_none(), "quem não roda comando não recebe script");
        assert!(ver("mude a cor do botão", true, true).is_none());
        assert!(ver("agora pesquise outra coisa", false, true).is_none() && ver("pesquise os preços", false, true).is_some());

        b.count_tool_use(geral, true, "t--back").unwrap();
        assert!(ver("mude a cor do botão", true, true).unwrap().0.contains("deu certo 1x"), "a que já serviu aparece");
        for _ in 0..4 {
            b.count_tool_use(geral, false, "t--back").unwrap();
        }
        assert!(ver("pesquisa", true, true).is_none(), "falhou demais: sai da lista");
        b.count_tool_use(999, true, "t--back").unwrap();
    }
}
