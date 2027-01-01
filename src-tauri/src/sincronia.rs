//! Sincronização por registro entre os PCs (sem saber nada de rede).
//!
//! Cada PC tem o banco completo e trabalha sozinho. Gatilhos anotam em
//! `sync_fila` o que mudou; a fila vira eventos em `sync_saida`, que vão para
//! um diário comum na nuvem (`sync_eventos`). Cada PC aplica os eventos que
//! ainda não viu. Nenhum arquivo é trocado: tudo acontece em transações, então
//! o app e os `horlux mcp` podem continuar abertos.
//!
//! Por que dois PCs chegam ao mesmo resultado:
//! - Linha nova tem id único: cada PC cria ids na própria faixa
//!   (`slot * 1_000_000`), dada pela nuvem. Ids abaixo de 1 milhão são de antes.
//! - Edição viaja por coluna, com a hora dela (`sync_colunas`). Vale a mais
//!   recente; a que perde fica em `sync_perdidas`.
//! - Contador viaja como diferença e se soma.
//! - Evento repetido não conta duas vezes: o `uid` é único na nuvem, e o
//!   `cursor` local anda na mesma transação que aplica os dados.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;

use rusqlite::types::Value;
use rusqlite::{params, params_from_iter, Connection, OptionalExtension, Transaction, TransactionBehavior};
use serde_json::{json, Map, Value as Json};
use sha2::{Digest, Sha256};

pub const FAIXA: i64 = 1_000_000;
const LOTE: usize = 200;
const LOTE_BYTES: usize = 1024 * 1024;
const AGORA_MS: &str = "CAST(unixepoch('subsec') * 1000 AS INTEGER)";

// ---------------------------------------------------------------- descrição dos bancos

pub struct Tabela {
    pub nome: &'static str,
    pub chave: &'static str,
    /// Chave numérica criada na faixa do PC. `false`: texto, ou a chave de outra tabela.
    pub gera_id: bool,
    pub colunas: &'static [&'static str],
    /// Somam em vez de substituir.
    pub contadores: &'static [&'static str],
    /// Não viajam: são deste PC ou calculadas a partir do resto.
    pub locais: &'static [&'static str],
    /// Colunas (ou a própria chave) que guardam o id de outra tabela.
    pub refs: &'static [(&'static str, &'static str)],
    /// Com o mesmo id, só é a mesma linha se estas também baterem.
    pub identidade: &'static [&'static str],
    /// A mesma chave pode nascer em dois PCs (texto escolhido pela pessoa).
    pub chave_natural: bool,
}

pub type Linha = BTreeMap<String, Value>;

pub struct Banco {
    pub nome: &'static str,
    /// Versão do esquema. Um PC com o app antigo não aplica eventos de um mais novo.
    pub esquema: i64,
    pub tabelas: &'static [Tabela],
    pub abrir: fn(&Path) -> Result<Connection, String>,
    /// Recalcula o que deriva das linhas tocadas (`None`: tudo).
    pub depois: fn(&Connection, Option<&[(String, String)]>) -> rusqlite::Result<()>,
    /// Ao entrar na nuvem: o que da versão local ainda vale sobre a da nuvem.
    pub conciliar: fn(&str, &Linha, &Linha) -> Vec<&'static str>,
}

impl Banco {
    fn tabela(&self, nome: &str) -> Option<&'static Tabela> {
        self.tabelas.iter().find(|t| t.nome == nome)
    }
}

impl Tabela {
    fn viajam(&self) -> impl Iterator<Item = &'static str> {
        self.colunas.iter().chain(self.contadores).copied()
    }
    fn todas(&self) -> Vec<&'static str> {
        std::iter::once(self.chave).chain(self.viajam()).chain(self.locais.iter().copied()).collect()
    }
    fn chave_numerica(&self) -> bool {
        self.gera_id || self.refs.iter().any(|(c, _)| *c == self.chave)
    }
    fn valor_da_chave(&self, chave: &str) -> Value {
        match chave.parse::<i64>() {
            Ok(n) if self.chave_numerica() => Value::Integer(n),
            _ => Value::Text(chave.to_string()),
        }
    }
}

// ---------------------------------------------------------------- estrutura local

/// Tabelas de controle, iguais nos dois bancos.
pub const ESQUEMA_LOCAL: &str = "
CREATE TABLE IF NOT EXISTS sync_local (
    id         INTEGER PRIMARY KEY CHECK (id = 1),
    pc         TEXT NOT NULL DEFAULT '',
    slot       INTEGER NOT NULL DEFAULT 0,
    maquina    TEXT NOT NULL DEFAULT '',
    nuvem      TEXT NOT NULL DEFAULT '',
    unido      INTEGER NOT NULL DEFAULT 0,
    base_minha INTEGER NOT NULL DEFAULT 0,
    cursor     INTEGER NOT NULL DEFAULT 0,
    aplicando  INTEGER NOT NULL DEFAULT 0,
    gatilhos   TEXT NOT NULL DEFAULT ''
);
INSERT OR IGNORE INTO sync_local (id) VALUES (1);
CREATE TABLE IF NOT EXISTS sync_fila (
    seq     INTEGER PRIMARY KEY AUTOINCREMENT,
    tabela  TEXT NOT NULL,
    chave   TEXT NOT NULL,
    op      TEXT NOT NULL,
    colunas TEXT NOT NULL DEFAULT '',
    somas   TEXT NOT NULL DEFAULT '',
    em      INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS sync_saida (
    ord    INTEGER PRIMARY KEY AUTOINCREMENT,
    uid    TEXT NOT NULL,
    pc     TEXT NOT NULL,
    tabela TEXT NOT NULL,
    chave  TEXT NOT NULL,
    op     TEXT NOT NULL,
    corpo  TEXT NOT NULL,
    em     INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS sync_colunas (
    tabela TEXT NOT NULL,
    chave  TEXT NOT NULL,
    coluna TEXT NOT NULL,
    em     INTEGER NOT NULL,
    pc     TEXT NOT NULL,
    PRIMARY KEY (tabela, chave, coluna)
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS sync_perdidas (
    id     INTEGER PRIMARY KEY,
    tabela TEXT NOT NULL,
    chave  TEXT NOT NULL,
    coluna TEXT NOT NULL,
    valor,
    em     INTEGER NOT NULL,
    pc     TEXT NOT NULL,
    quando TEXT NOT NULL DEFAULT (datetime('now'))
);";

fn sql_gatilhos(b: &Banco) -> String {
    let quando = "WHEN (SELECT aplicando = 0 AND unido = 1 FROM sync_local)";
    let mut s = String::new();
    for t in b.tabelas {
        let (n, k) = (t.nome, t.chave);
        let cols: Vec<String> =
            t.colunas.iter().map(|c| format!("CASE WHEN old.{c} IS NOT new.{c} THEN '{c},' ELSE '' END")).collect();
        let somas: Vec<String> = t
            .contadores
            .iter()
            .map(|c| format!("CASE WHEN old.{c} <> new.{c} THEN '{c}=' || (new.{c} - old.{c}) || ',' ELSE '' END"))
            .collect();
        let cols = if cols.is_empty() { "''".into() } else { cols.join(" || ") };
        let somas = if somas.is_empty() { "''".into() } else { somas.join(" || ") };
        s += &format!(
            "DROP TRIGGER IF EXISTS sync_{n}_i; DROP TRIGGER IF EXISTS sync_{n}_u; DROP TRIGGER IF EXISTS sync_{n}_d;
             CREATE TRIGGER sync_{n}_i AFTER INSERT ON {n} {quando} BEGIN
                 INSERT INTO sync_fila (tabela, chave, op, em) VALUES ('{n}', new.{k}, 'I', {AGORA_MS});
             END;
             CREATE TRIGGER sync_{n}_u AFTER UPDATE ON {n} {quando} BEGIN
                 INSERT INTO sync_fila (tabela, chave, op, colunas, somas, em)
                 SELECT '{n}', new.{k}, 'U', c, d, {AGORA_MS} FROM (SELECT {cols} AS c, {somas} AS d) WHERE c <> '' OR d <> '';
             END;
             CREATE TRIGGER sync_{n}_d AFTER DELETE ON {n} {quando} BEGIN
                 INSERT INTO sync_fila (tabela, chave, op, em) VALUES ('{n}', old.{k}, 'D', {AGORA_MS});
             END;\n"
        );
        if t.gera_id {
            // O próximo id na faixa deste PC. Usado nos INSERTs do cérebro.
            s += &format!(
                "DROP VIEW IF EXISTS novo_id_{n};
                 CREATE VIEW novo_id_{n} AS
                 SELECT COALESCE((SELECT MAX({k}) FROM {n}
                                  WHERE {k} BETWEEN s.slot * {FAIXA} AND s.slot * {FAIXA} + {FAIXA} - 1),
                                 s.slot * {FAIXA}) + 1 AS id
                 FROM sync_local s;\n"
            );
        }
    }
    s
}

/// Cria (ou refaz, se a descrição mudou) os gatilhos e as visões de id.
pub fn instalar(conn: &Connection, b: &Banco) -> rusqlite::Result<()> {
    let sql = sql_gatilhos(b);
    let marca = hash_de(sql.as_bytes());
    let atual = |c: &Connection| c.query_row("SELECT gatilhos FROM sync_local", [], |r| r.get::<_, String>(0));
    if atual(conn)? == marca {
        return Ok(());
    }
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    if atual(&tx)? != marca {
        tx.execute_batch(&sql)?;
        tx.execute("UPDATE sync_local SET gatilhos = ?1", [&marca])?;
    }
    tx.commit()
}

pub fn hash_de(b: &[u8]) -> String {
    Sha256::digest(b).iter().map(|x| format!("{x:02x}")).collect()
}

fn aleatorio() -> String {
    let mut b = [0u8; 12];
    getrandom::fill(&mut b).expect("sem fonte de números aleatórios");
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn para_json(v: &Value) -> Json {
    match v {
        Value::Null | Value::Blob(_) => Json::Null,
        Value::Integer(n) => json!(n),
        Value::Real(f) => json!(f),
        Value::Text(s) => json!(s),
    }
}

fn de_json(v: &Json) -> Value {
    match v {
        Json::Null => Value::Null,
        Json::Bool(b) => Value::Integer(*b as i64),
        Json::Number(n) => n.as_i64().map(Value::Integer).unwrap_or_else(|| Value::Real(n.as_f64().unwrap_or(0.0))),
        Json::String(s) => Value::Text(s.clone()),
        outro => Value::Text(outro.to_string()),
    }
}

fn texto(v: &Value) -> String {
    match v {
        Value::Integer(n) => n.to_string(),
        Value::Text(s) => s.clone(),
        Value::Real(f) => f.to_string(),
        _ => String::new(),
    }
}

// ---------------------------------------------------------------- nuvem, vista daqui

/// O banco comum: executa comandos em ordem e devolve as linhas de cada um.
pub trait Deposito {
    fn executar(&self, cmds: Vec<(&str, Vec<Value>)>) -> Result<Vec<Vec<Vec<Value>>>, String>;
}

pub const ESQUEMA_NUVEM: &str = "
CREATE TABLE IF NOT EXISTS sync_eventos (
    seq     INTEGER PRIMARY KEY AUTOINCREMENT,
    uid     TEXT NOT NULL UNIQUE,
    banco   TEXT NOT NULL,
    esquema INTEGER NOT NULL,
    pc      TEXT NOT NULL,
    tabela  TEXT NOT NULL,
    chave   TEXT NOT NULL,
    op      TEXT NOT NULL,
    corpo   TEXT NOT NULL,
    em      INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS sync_eventos_banco ON sync_eventos (banco, seq);
CREATE TABLE IF NOT EXISTS sync_pcs (
    slot INTEGER PRIMARY KEY AUTOINCREMENT,
    pc   TEXT NOT NULL UNIQUE,
    nome TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS sync_meta (chave TEXT PRIMARY KEY, valor TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS sync_arquivos (nome TEXT PRIMARY KEY, hash TEXT NOT NULL, pedacos INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS sync_pedacos (hash TEXT NOT NULL, idx INTEGER NOT NULL, dados BLOB NOT NULL, PRIMARY KEY (hash, idx));";

pub fn preparar_nuvem(d: &dyn Deposito) -> Result<(), String> {
    d.executar(ESQUEMA_NUVEM.split(';').map(str::trim).filter(|s| !s.is_empty()).map(|s| (s, vec![])).collect()).map(|_| ())
}

struct Evento {
    seq: i64,
    esquema: i64,
    pc: String,
    tabela: String,
    chave: String,
    op: String,
    corpo: Json,
    em: i64,
}

/// Quem é este PC, para reconhecer um banco copiado de outro.
pub struct Eu<'a> {
    pub maquina: &'a str,
    pub nome: &'a str,
    pub nuvem: &'a str,
}

/// Estado anterior da nuvem (cópia inteira do banco), usado só na primeira vez.
pub struct Legado {
    pub conn: Connection,
    /// Este PC não mudou nada desde a última vez: basta adotar o da nuvem.
    pub sem_mudancas_locais: bool,
}

/// Coisas de fora do motor, necessárias só ao entrar na nuvem.
pub struct Entrada<'a> {
    pub legado: &'a dyn Fn() -> Result<Option<Legado>, String>,
    pub backup: &'a dyn Fn(&Connection) -> Result<(), String>,
}

#[derive(Debug, Default, PartialEq)]
pub struct Resumo {
    pub recebidos: usize,
    pub enviados: usize,
    pub entrou: bool,
    /// Este PC acabou de publicar o estado inicial.
    pub base_pronta: bool,
    /// Há eventos de uma versão mais nova do app: este PC precisa atualizar.
    pub desatualizado: bool,
}

fn e2s(e: rusqlite::Error) -> String {
    format!("banco local: {e}")
}

fn escrita(conn: &Connection) -> Result<Transaction<'_>, String> {
    Transaction::new_unchecked(conn, TransactionBehavior::Immediate).map_err(e2s)
}

/// Mudanças daqui que a nuvem ainda não tem.
pub fn pendentes(conn: &Connection) -> i64 {
    conn.query_row("SELECT (SELECT COUNT(*) FROM sync_fila) + (SELECT COUNT(*) FROM sync_saida)", [], |r| r.get(0)).unwrap_or(0)
}

/// Uma volta completa: entra na nuvem se preciso, recebe e envia.
pub fn sincronizar(conn: &Connection, b: &Banco, d: &dyn Deposito, eu: &Eu, entrada: &Entrada) -> Result<Resumo, String> {
    // As linhas chegam na ordem do diário; a checagem de chave estrangeira linha a linha só atrapalharia.
    conn.pragma_update(None, "foreign_keys", false).map_err(e2s)?;
    let mut r = Resumo::default();
    let pc = identidade(conn, eu)?;
    let unido: bool = conn.query_row("SELECT unido FROM sync_local", [], |r| r.get(0)).map_err(e2s)?;
    if !unido {
        entrar(conn, b, d, eu, &pc, entrada)?;
        r.entrou = true;
    }
    // Recebe antes de enviar, mas uma versão antiga ainda envia o que é dela.
    loop {
        let cursor: i64 = conn.query_row("SELECT cursor FROM sync_local", [], |r| r.get(0)).map_err(e2s)?;
        let evs = buscar(d, b, cursor)?;
        let n = evs.len();
        if n > 0 {
            let (novos, desatualizado) = aplicar(conn, b, &evs, &pc)?;
            r.recebidos += novos;
            r.desatualizado = desatualizado;
        }
        if n < LOTE || r.desatualizado {
            break;
        }
    }
    r.enviados = enviar(conn, b, d, &pc)?;
    let base_minha: bool = conn.query_row("SELECT base_minha FROM sync_local", [], |r| r.get(0)).map_err(e2s)?;
    if base_minha {
        let k = format!("pronta:{}", b.nome);
        d.executar(vec![("INSERT OR IGNORE INTO sync_meta (chave, valor) VALUES (?1, ?2)", vec![Value::Text(k), Value::Text(pc)])])?;
        conn.execute("UPDATE sync_local SET base_minha = 0", []).map_err(e2s)?;
        r.base_pronta = true;
    }
    Ok(r)
}

/// Devolve o id deste PC. Banco novo, copiado de outro PC ou ligado a outra
/// nuvem ganha id novo e entra de novo (sem perder linhas: ver `mesclar`).
fn identidade(conn: &Connection, eu: &Eu) -> Result<String, String> {
    let ler = |c: &Connection| {
        c.query_row("SELECT pc, maquina, nuvem FROM sync_local", [], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?))
        })
        .map_err(e2s)
    };
    let certo = |(pc, m, n): &(String, String, String)| !pc.is_empty() && m == eu.maquina && n == eu.nuvem;
    let atual = ler(conn)?;
    if certo(&atual) {
        return Ok(atual.0);
    }
    let tx = escrita(conn)?;
    let atual = ler(&tx)?;
    if certo(&atual) {
        return Ok(atual.0);
    }
    let pc = aleatorio();
    tx.execute(
        "UPDATE sync_local SET pc = ?1, maquina = ?2, nuvem = ?3, slot = 0, unido = 0, base_minha = 0, cursor = 0",
        params![pc, eu.maquina, eu.nuvem],
    )
    .map_err(e2s)?;
    tx.execute_batch("DELETE FROM sync_fila; DELETE FROM sync_saida;").map_err(e2s)?;
    tx.commit().map_err(e2s)?;
    Ok(pc)
}

// ---------------------------------------------------------------- receber

fn buscar(d: &dyn Deposito, b: &Banco, cursor: i64) -> Result<Vec<Evento>, String> {
    let r = d.executar(vec![(
        "SELECT seq, esquema, pc, tabela, chave, op, corpo, em FROM sync_eventos
         WHERE banco = ?1 AND seq > ?2 ORDER BY seq LIMIT ?3",
        vec![Value::Text(b.nome.into()), Value::Integer(cursor), Value::Integer(LOTE as i64)],
    )])?;
    let int = |v: &Value| if let Value::Integer(n) = v { *n } else { 0 };
    r.into_iter()
        .flatten()
        .map(|l| {
            if l.len() < 8 {
                return Err("evento incompleto na nuvem".to_string());
            }
            Ok(Evento {
                seq: int(&l[0]),
                esquema: int(&l[1]),
                pc: texto(&l[2]),
                tabela: texto(&l[3]),
                chave: texto(&l[4]),
                op: texto(&l[5]),
                corpo: serde_json::from_str(&texto(&l[6])).map_err(|e| format!("evento ilegível na nuvem: {e}"))?,
                em: int(&l[7]),
            })
        })
        .collect()
}

fn carimbo(c: &Connection, t: &str, chave: &str, col: &str) -> rusqlite::Result<Option<(i64, String)>> {
    c.prepare_cached("SELECT em, pc FROM sync_colunas WHERE tabela = ?1 AND chave = ?2 AND coluna = ?3")?
        .query_row([t, chave, col], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()
}

fn carimbar(c: &Connection, t: &str, chave: &str, col: &str, em: i64, pc: &str) -> rusqlite::Result<()> {
    c.prepare_cached("INSERT OR REPLACE INTO sync_colunas (tabela, chave, coluna, em, pc) VALUES (?1, ?2, ?3, ?4, ?5)")?
        .execute(params![t, chave, col, em, pc])
        .map(|_| ())
}

fn guardar_perdida(c: &Connection, t: &str, chave: &str, col: &str, valor: &Value, em: i64, pc: &str) -> rusqlite::Result<()> {
    if col.ends_with("_at") {
        return Ok(()); // horário de uso não é edição de ninguém
    }
    c.execute(
        "INSERT INTO sync_perdidas (tabela, chave, coluna, valor, em, pc) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![t, chave, col, valor, em, pc],
    )
    .map(|_| ())
}

/// Aplica os eventos novos e anda o cursor, numa transação só.
/// Devolve quantos vieram de outros PCs e se parou por versão mais nova.
fn aplicar(conn: &Connection, b: &Banco, evs: &[Evento], pc: &str) -> Result<(usize, bool), String> {
    let tx = escrita(conn)?;
    let r = aplicar_em(&tx, b, evs, pc).map_err(e2s)?;
    tx.commit().map_err(e2s)?;
    Ok(r)
}

fn aplicar_em(tx: &Connection, b: &Banco, evs: &[Evento], pc: &str) -> rusqlite::Result<(usize, bool)> {
    // O que mudou aqui ganha carimbo antes, para poder disputar com o que chega.
    esvaziar_fila(tx, b, pc)?;
    // Outro processo deste PC pode já ter aplicado parte destes eventos.
    let mut cursor: i64 = tx.query_row("SELECT cursor FROM sync_local", [], |r| r.get(0))?;
    let nao_enviadas: BTreeSet<(String, String)> = tx
        .prepare("SELECT tabela, chave FROM sync_saida WHERE op = 'U'")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    tx.execute("UPDATE sync_local SET aplicando = 1", [])?;
    let mut tocados = Vec::new();
    let mut desatualizado = false;
    for e in evs.iter().filter(|e| e.seq > cursor).collect::<Vec<_>>() {
        if e.esquema > b.esquema {
            desatualizado = true;
            break;
        }
        cursor = e.seq;
        let Some(t) = b.tabela(&e.tabela) else { continue };
        let pendente = nao_enviadas.contains(&(e.tabela.clone(), e.chave.clone()));
        aplicar_evento(tx, t, e, pc, pendente)?;
        if e.pc != pc {
            tocados.push((e.tabela.clone(), e.chave.clone()));
        }
    }
    (b.depois)(tx, Some(&tocados))?;
    tx.execute("UPDATE sync_local SET aplicando = 0, cursor = ?1", [cursor])?;
    Ok((tocados.len(), desatualizado))
}

fn aplicar_evento(tx: &Connection, t: &Tabela, e: &Evento, pc: &str, pendente: bool) -> rusqlite::Result<()> {
    let (n, k) = (t.nome, t.chave);
    let chave = t.valor_da_chave(&e.chave);
    if e.op == "D" {
        tx.execute(&format!("DELETE FROM {n} WHERE {k} = ?1"), [&chave])?;
        return tx.execute("DELETE FROM sync_colunas WHERE tabela = ?1 AND chave = ?2", [n, &e.chave]).map(|_| ());
    }
    let vazio = Map::new();
    let campo = |nome: &str| e.corpo.get(nome).and_then(Json::as_object).unwrap_or(&vazio);
    let (valores, horas, somas) = (campo("v"), campo("t"), campo("d"));
    let existe = tx.query_row(&format!("SELECT 1 FROM {n} WHERE {k} = ?1"), [&chave], |_| Ok(())).optional()?.is_some();

    if !existe {
        if e.op != "I" {
            return Ok(()); // apagada aqui
        }
        // Só colunas conhecidas: os nomes entram no SQL.
        let cols: Vec<&str> = t.viajam().filter(|c| valores.contains_key(*c)).collect();
        let marcas: Vec<String> = (2..cols.len() + 2).map(|i| format!("?{i}")).collect();
        let args: Vec<Value> = std::iter::once(chave).chain(cols.iter().map(|c| de_json(&valores[*c]))).collect();
        tx.execute(
            &format!("INSERT OR IGNORE INTO {n} ({}) VALUES ({})",
                std::iter::once(k).chain(cols.iter().copied()).collect::<Vec<_>>().join(", "),
                std::iter::once("?1".to_string()).chain(marcas).collect::<Vec<_>>().join(", ")),
            params_from_iter(args),
        )?;
        if t.chave_natural {
            for c in t.colunas {
                carimbar(tx, n, &e.chave, c, e.em, &e.pc)?;
            }
        }
        return Ok(());
    }
    if e.op == "I" && !t.chave_natural {
        return Ok(()); // já temos esta linha
    }
    for c in t.colunas.iter().filter(|c| valores.contains_key(**c)) {
        let em = horas.get(*c).and_then(Json::as_i64).unwrap_or(e.em);
        let novo = de_json(&valores[*c]);
        let aqui = carimbo(tx, n, &e.chave, c)?;
        let vence = aqui.as_ref().is_none_or(|(h, p)| (em, e.pc.as_str()) > (*h, p.as_str()));
        let atual: Value = tx.query_row(&format!("SELECT {c} FROM {n} WHERE {k} = ?1"), [&chave], |r| r.get(0))?;
        let (hora_daqui, pc_daqui) = aqui.unwrap_or_default();
        if !vence {
            if atual != novo && e.pc != pc && pc_daqui != e.pc {
                guardar_perdida(tx, n, &e.chave, c, &novo, em, &e.pc)?;
            }
            continue;
        }
        if atual != novo && pendente && pc_daqui == pc {
            guardar_perdida(tx, n, &e.chave, c, &atual, hora_daqui, pc)?;
        }
        tx.execute(&format!("UPDATE OR IGNORE {n} SET {c} = ?2 WHERE {k} = ?1"), params![chave, novo])?;
        carimbar(tx, n, &e.chave, c, em, &e.pc)?;
    }
    // A própria soma já está contada aqui.
    if e.pc != pc {
        for c in t.contadores {
            if let Some(x) = somas.get(*c).and_then(Json::as_i64) {
                tx.execute(&format!("UPDATE {n} SET {c} = {c} + ?2 WHERE {k} = ?1"), params![chave, x])?;
            }
        }
    }
    Ok(())
}

// ---------------------------------------------------------------- enviar

#[derive(Default)]
struct Mudanca {
    nova: bool,
    apagada: bool,
    em: i64,
    colunas: BTreeMap<String, i64>,
    somas: BTreeMap<String, i64>,
}

/// Junta o que há na fila por linha e transforma em eventos na saída.
fn esvaziar_fila(tx: &Connection, b: &Banco, pc: &str) -> rusqlite::Result<()> {
    let mut ordem: Vec<(String, String)> = Vec::new();
    let mut por_linha: HashMap<(String, String), Mudanca> = HashMap::new();
    {
        let mut st = tx.prepare_cached("SELECT tabela, chave, op, colunas, somas, em FROM sync_fila ORDER BY seq")?;
        let mut linhas = st.query([])?;
        while let Some(l) = linhas.next()? {
            let id: (String, String) = (l.get(0)?, l.get(1)?);
            let (op, cols, somas, em): (String, String, String, i64) = (l.get(2)?, l.get(3)?, l.get(4)?, l.get(5)?);
            let m = por_linha.entry(id.clone()).or_insert_with(|| {
                ordem.push(id);
                Mudanca::default()
            });
            m.em = em;
            match op.as_str() {
                "I" => {
                    m.nova = true;
                    m.apagada = false;
                }
                "D" => m.apagada = true,
                _ => {
                    for c in cols.split(',').filter(|c| !c.is_empty()) {
                        m.colunas.insert(c.to_string(), em);
                    }
                    for (c, x) in somas.split(',').filter_map(|s| s.split_once('=')) {
                        *m.somas.entry(c.to_string()).or_default() += x.parse::<i64>().unwrap_or(0);
                    }
                }
            }
        }
    }
    if ordem.is_empty() {
        return Ok(());
    }
    for id in ordem {
        let m = por_linha.remove(&id).unwrap_or_default();
        let (nome, chave) = (&id.0, &id.1);
        let Some(t) = b.tabela(nome) else { continue };
        let (op, corpo) = if m.apagada {
            if m.nova {
                continue; // nasceu e morreu sem ninguém ver
            }
            tx.execute("DELETE FROM sync_colunas WHERE tabela = ?1 AND chave = ?2", [nome, chave])?;
            ("D", json!({}))
        } else {
            let Some(linha) = ler_linha(tx, t, &t.valor_da_chave(chave))? else { continue };
            let mut v = Map::new();
            if m.nova {
                for c in t.viajam() {
                    v.insert(c.into(), para_json(&linha[c]));
                }
                if t.chave_natural {
                    for c in t.colunas {
                        carimbar(tx, nome, chave, c, m.em, pc)?;
                    }
                }
                ("I", json!({ "v": v }))
            } else {
                let mut horas = Map::new();
                for (c, em) in &m.colunas {
                    let Some(valor) = linha.get(c) else { continue };
                    // Relógio atrasado: quem editou depois de ver a versão do outro PC tem que ganhar dela.
                    let em = carimbo(tx, nome, chave, c)?.map_or(*em, |(h, _)| (*em).max(h + 1));
                    carimbar(tx, nome, chave, c, em, pc)?;
                    v.insert(c.clone(), para_json(valor));
                    horas.insert(c.clone(), json!(em));
                }
                ("U", json!({ "v": v, "t": horas, "d": m.somas }))
            }
        };
        tx.execute(
            "INSERT INTO sync_saida (uid, pc, tabela, chave, op, corpo, em) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![aleatorio(), pc, nome, chave, op, corpo.to_string(), m.em],
        )?;
    }
    tx.execute("DELETE FROM sync_fila", []).map(|_| ())
}

fn enviar(conn: &Connection, b: &Banco, d: &dyn Deposito, pc: &str) -> Result<usize, String> {
    let ha_fila: bool = conn.query_row("SELECT EXISTS (SELECT 1 FROM sync_fila)", [], |r| r.get(0)).map_err(e2s)?;
    if ha_fila {
        let tx = escrita(conn)?;
        esvaziar_fila(&tx, b, pc).map_err(e2s)?;
        tx.commit().map_err(e2s)?;
    }
    let mut total = 0;
    loop {
        let mut lote = Vec::new();
        let (mut ultimo, mut bytes) = (0i64, 0usize);
        {
            let mut st = conn
                .prepare_cached("SELECT ord, uid, pc, tabela, chave, op, corpo, em FROM sync_saida ORDER BY ord LIMIT ?1")
                .map_err(e2s)?;
            let mut linhas = st.query([LOTE as i64]).map_err(e2s)?;
            while let Some(l) = linhas.next().map_err(e2s)? {
                let s = |i: usize| l.get::<_, String>(i).map_err(e2s);
                let corpo = s(6)?;
                if !lote.is_empty() && bytes + corpo.len() > LOTE_BYTES {
                    break;
                }
                bytes += corpo.len();
                ultimo = l.get(0).map_err(e2s)?;
                lote.push(json!({
                    "uid": s(1)?, "pc": s(2)?, "tabela": s(3)?, "chave": s(4)?, "op": s(5)?,
                    "corpo": corpo, "em": l.get::<_, i64>(7).map_err(e2s)?,
                }));
            }
        }
        if lote.is_empty() {
            return Ok(total);
        }
        total += lote.len();
        // Um comando só: ou o lote inteiro entra, em ordem, ou nada entra.
        // Repetir depois de uma resposta perdida não duplica (`uid` único).
        d.executar(vec![(
            "INSERT OR IGNORE INTO sync_eventos (uid, banco, esquema, pc, tabela, chave, op, corpo, em)
             SELECT json_extract(value, '$.uid'), ?2, ?3, json_extract(value, '$.pc'), json_extract(value, '$.tabela'),
                    json_extract(value, '$.chave'), json_extract(value, '$.op'), json_extract(value, '$.corpo'), json_extract(value, '$.em')
             FROM json_each(?1) ORDER BY key",
            vec![Value::Text(Json::Array(lote).to_string()), Value::Text(b.nome.into()), Value::Integer(b.esquema)],
        )])?;
        conn.execute("DELETE FROM sync_saida WHERE ord <= ?1", [ultimo]).map_err(e2s)?;
    }
}

fn ler_linha(c: &Connection, t: &Tabela, chave: &Value) -> rusqlite::Result<Option<Linha>> {
    let cols = t.todas();
    c.prepare_cached(&format!("SELECT {} FROM {} WHERE {} = ?1", cols.join(", "), t.nome, t.chave))?
        .query_row([chave], |r| montar(&cols, r))
        .optional()
}

fn montar(cols: &[&str], r: &rusqlite::Row) -> rusqlite::Result<Linha> {
    cols.iter().enumerate().map(|(i, c)| Ok((c.to_string(), r.get::<_, Value>(i)?))).collect()
}

fn ler_tabela(c: &Connection, t: &Tabela) -> rusqlite::Result<Vec<Linha>> {
    let cols = t.todas();
    let mut st = c.prepare(&format!("SELECT {} FROM {} ORDER BY rowid", cols.join(", "), t.nome))?;
    let l = st.query_map([], |r| montar(&cols, r))?.collect();
    l
}

fn inserir(c: &Connection, t: &Tabela, l: &Linha) -> rusqlite::Result<usize> {
    let cols = t.todas();
    let marcas: Vec<String> = (1..=cols.len()).map(|i| format!("?{i}")).collect();
    c.prepare_cached(&format!("INSERT OR IGNORE INTO {} ({}) VALUES ({})", t.nome, cols.join(", "), marcas.join(", ")))?
        .execute(params_from_iter(cols.iter().map(|x| &l[*x])))
}

// ---------------------------------------------------------------- entrar na nuvem

/// Primeira vez deste banco nesta nuvem. O primeiro PC publica o estado
/// inicial; os outros partem do diário e somam o que só eles têm.
fn entrar(conn: &Connection, b: &Banco, d: &dyn Deposito, eu: &Eu, pc: &str, entrada: &Entrada) -> Result<(), String> {
    let t = |s: &str| Value::Text(s.to_string());
    let (base, pronta) = (format!("base:{}", b.nome), format!("pronta:{}", b.nome));
    let r = d.executar(vec![
        ("INSERT OR IGNORE INTO sync_pcs (pc, nome) VALUES (?1, ?2)", vec![t(pc), t(eu.nome)]),
        ("SELECT slot FROM sync_pcs WHERE pc = ?1", vec![t(pc)]),
        ("INSERT OR IGNORE INTO sync_meta (chave, valor) VALUES (?1, ?2)", vec![t(&base), t(pc)]),
        (
            "SELECT m.valor, p.nome, (SELECT 1 FROM sync_meta WHERE chave = ?2)
             FROM sync_meta m LEFT JOIN sync_pcs p ON p.pc = m.valor WHERE m.chave = ?1",
            vec![t(&base), t(&pronta)],
        ),
    ])?;
    let slot = match r.get(1).and_then(|l| l.first()).and_then(|l| l.first()) {
        Some(Value::Integer(n)) if *n > 0 => *n,
        _ => return Err("a nuvem não deu um número a este PC".into()),
    };
    let dono = r.get(3).and_then(|l| l.first()).filter(|l| l.len() >= 3).ok_or("nuvem sem estado inicial")?;
    let primeiro = texto(&dono[0]) == pc;
    if !primeiro && dono[2] == Value::Null {
        return Err(format!("esperando {} terminar o primeiro envio", texto(&dono[1])));
    }

    if primeiro {
        let legado = (entrada.legado)()?;
        (entrada.backup)(conn)?;
        let tx = escrita(conn)?;
        if ja_entrou(&tx)? {
            return Ok(());
        }
        if let Some(l) = &legado {
            mesclar(&tx, b, &l.conn, !l.sem_mudancas_locais, &BTreeSet::new(), slot, 0).map_err(e2s)?;
        }
        tx.execute_batch("DELETE FROM sync_fila; DELETE FROM sync_saida; DELETE FROM sync_colunas;").map_err(e2s)?;
        tx.execute("UPDATE sync_local SET unido = 1, base_minha = 1, slot = ?1, cursor = 0", [slot]).map_err(e2s)?;
        for t in b.tabelas {
            tx.execute(
                &format!("INSERT INTO sync_fila (tabela, chave, op, em) SELECT '{}', {}, 'I', 0 FROM {} ORDER BY rowid", t.nome, t.chave, t.nome),
                [],
            )
            .map_err(e2s)?;
        }
        return tx.commit().map_err(e2s);
    }

    // Refaz o estado da nuvem num banco em memória, pelo mesmo caminho de sempre.
    let fonte = (b.abrir)(Path::new(":memory:"))?;
    fonte.pragma_update(None, "foreign_keys", false).map_err(e2s)?;
    let mut apagadas = BTreeSet::new();
    let mut cursor = 0;
    loop {
        let evs = buscar(d, b, cursor)?;
        let Some(ult) = evs.last() else { break };
        cursor = ult.seq;
        apagadas.extend(evs.iter().filter(|e| e.op == "D").map(|e| (e.tabela.clone(), e.chave.clone())));
        if aplicar(&fonte, b, &evs, "")?.1 {
            return Err("atualize o Horlux neste PC: os outros já usam uma versão mais nova".into());
        }
        if evs.len() < LOTE {
            break;
        }
    }
    (entrada.backup)(conn)?;
    let tx = escrita(conn)?;
    if ja_entrou(&tx)? {
        return Ok(());
    }
    mesclar(&tx, b, &fonte, true, &apagadas, slot, cursor).map_err(e2s)?;
    tx.commit().map_err(e2s)
}

/// Outro processo deste PC (app ou `horlux mcp`) pode ter entrado enquanto este baixava.
fn ja_entrou(tx: &Connection) -> Result<bool, String> {
    tx.query_row("SELECT unido FROM sync_local", [], |r| r.get(0)).map_err(e2s)
}

/// Troca o conteúdo local pelo de `fonte` e soma de volta o que só existe
/// aqui. Linha local que não está na fonte ganha id novo na faixa deste PC (o
/// antigo pode já ser de outra coisa) e entra na fila de envio.
fn mesclar(
    tx: &Connection,
    b: &Banco,
    fonte: &Connection,
    com_locais: bool,
    apagadas: &BTreeSet<(String, String)>,
    slot: i64,
    cursor: i64,
) -> rusqlite::Result<()> {
    let mut locais: Vec<(&'static Tabela, Vec<Linha>)> = Vec::new();
    for t in b.tabelas {
        locais.push((t, ler_tabela(tx, t)?));
    }
    tx.execute("UPDATE sync_local SET aplicando = 1, unido = 1, slot = ?1, cursor = ?2", [slot, cursor])?;
    tx.execute_batch("DELETE FROM sync_fila; DELETE FROM sync_saida; DELETE FROM sync_colunas;")?;
    for t in b.tabelas.iter().rev() {
        tx.execute(&format!("DELETE FROM {}", t.nome), [])?;
    }
    let mut da_nuvem: HashMap<(&str, String), Linha> = HashMap::new();
    for (t, linhas) in &locais {
        let por_chave: HashMap<String, &Linha> = linhas.iter().map(|l| (texto(&l[t.chave]), l)).collect();
        for mut l in ler_tabela(fonte, t)? {
            let chave = texto(&l[t.chave]);
            // A pasta do projeto, por exemplo, é a deste PC.
            if let Some(minha) = por_chave.get(&chave).filter(|m| mesma(t, m, &l)) {
                for c in t.locais {
                    l.insert(c.to_string(), minha[*c].clone());
                }
            }
            inserir(tx, t, &l)?;
            da_nuvem.insert((t.nome, chave), l);
        }
    }
    {
        let mut st = fonte.prepare("SELECT tabela, chave, coluna, em, pc FROM sync_colunas")?;
        let mut ls = st.query([])?;
        while let Some(l) = ls.next()? {
            let s = |i: usize| l.get::<_, String>(i);
            carimbar(tx, &s(0)?, &s(1)?, &s(2)?, l.get(3)?, &s(4)?)?;
        }
    }
    tx.execute("UPDATE sync_local SET aplicando = 0", [])?;

    if com_locais {
        let mut novos_ids: HashMap<(&str, i64), i64> = HashMap::new();
        let mut a_ligar = Vec::new();
        for (t, linhas) in &locais {
            for l in linhas {
                let chave = texto(&l[t.chave]);
                let mut l = l.clone();
                // Chave que é o id de outra linha (relatório da tarefa) acompanha a mudança dela.
                for (c, alvo) in t.refs.iter().filter(|(_, alvo)| *alvo != t.nome) {
                    if let Value::Integer(n) = l[*c] {
                        if let Some(m) = novos_ids.get(&(*alvo, n)) {
                            l.insert(c.to_string(), Value::Integer(*m));
                        }
                    }
                }
                let nova_chave = texto(&l[t.chave]);
                if let Some(r) = da_nuvem.get(&(t.nome, nova_chave.clone())).filter(|r| mesma(t, &l, r)) {
                    for c in (b.conciliar)(t.nome, &l, r) {
                        tx.execute(
                            &format!("UPDATE {} SET {c} = ?2 WHERE {} = ?1", t.nome, t.chave),
                            params![l[t.chave], l[c]],
                        )?;
                        a_ligar.push((*t, l[t.chave].clone(), c));
                    }
                    continue;
                }
                if apagadas.contains(&(t.nome.to_string(), chave)) {
                    continue;
                }
                if let (true, Value::Integer(id)) = (t.gera_id, l[t.chave].clone()) {
                    if id < FAIXA {
                        let novo: i64 = tx.query_row(&format!("SELECT id FROM novo_id_{}", t.nome), [], |r| r.get(0))?;
                        novos_ids.insert((t.nome, id), novo);
                        l.insert(t.chave.to_string(), Value::Integer(novo));
                    }
                }
                inserir(tx, t, &l)?;
                for (c, _) in t.refs.iter().filter(|(_, alvo)| *alvo == t.nome) {
                    a_ligar.push((*t, l[t.chave].clone(), c));
                }
            }
        }
        // Referências à própria tabela (`superseded_by`) apontam para linhas que vieram depois.
        for (t, chave, c) in a_ligar {
            if !t.refs.iter().any(|(r, alvo)| *r == c && *alvo == t.nome) {
                continue;
            }
            let atual: Value =
                tx.query_row(&format!("SELECT {c} FROM {} WHERE {} = ?1", t.nome, t.chave), [&chave], |r| r.get(0)).optional()?.unwrap_or(Value::Null);
            if let Value::Integer(n) = atual {
                if let Some(m) = novos_ids.get(&(t.nome, n)) {
                    tx.execute(&format!("UPDATE {} SET {c} = ?2 WHERE {} = ?1", t.nome, t.chave), params![chave, m])?;
                }
            }
        }
    }
    (b.depois)(tx, None)
}

fn mesma(t: &Tabela, a: &Linha, b: &Linha) -> bool {
    t.identidade.iter().all(|c| a[*c] == b[*c])
}

// ---------------------------------------------------------------- os dois bancos do Horlux

const fn tabela(nome: &'static str) -> Tabela {
    Tabela {
        nome,
        chave: "id",
        gera_id: true,
        colunas: &[],
        contadores: &[],
        locais: &[],
        refs: &[],
        identidade: &[],
        chave_natural: false,
    }
}

/// O cérebro. Tabelas citadas por outras vêm antes. Mudou uma tabela numa
/// migração? Atualize aqui também; os gatilhos se refazem sozinhos ao abrir.
/// `metrics` fica de fora: mede o uso deste PC.
pub static CEREBRO: Banco = Banco {
    nome: "brain",
    esquema: crate::brain::db::VERSAO_DO_ESQUEMA,
    abrir: |p| crate::brain::Brain::open(p).map(|b| b.into_conn()).map_err(|e| e.to_string()),
    depois: crate::brain::db::recalcular_confianca,
    conciliar: |tabela, aqui, la| match tabela {
        "memories" => {
            let mut c = Vec::new();
            if texto(&aqui["updated_at"]) > texto(&la["updated_at"]) {
                c.extend(["title", "summary", "content", "updated_at"]);
            }
            // Só os finais: ACTIVE daqui pode ser só atraso.
            if matches!(texto(&aqui["status"]).as_str(), "SUPERSEDED" | "INVALIDATED") && la["status"] == Value::Text("ACTIVE".into()) {
                c.extend(["status", "superseded_by"]);
            }
            c
        }
        "agents" if aqui["archived_at"] != Value::Null && la["archived_at"] == Value::Null => vec!["archived_at"],
        "tasks" if la["outcome"] == Value::Text("RUNNING".into()) && aqui["outcome"] != la["outcome"] => {
            vec!["outcome", "finished_at", "end_commit"]
        }
        _ => vec![],
    },
    tabelas: &[
        Tabela {
            gera_id: false,
            colunas: &["name", "project", "engine", "shape", "color", "instructions", "auto_mode", "pinned", "created_at", "archived_at", "repo_url", "skills", "team"],
            locais: &["folder"],
            chave_natural: true,
            ..tabela("agents")
        },
        Tabela {
            colunas: &[
                "project", "scope", "type", "title", "summary", "content", "status", "superseded_by", "created_at", "updated_at",
                "agent", "priority", "last_accessed_at", "last_used_at",
            ],
            contadores: &["access_count", "use_count", "successful_use_count", "rejected_count"],
            locais: &["confidence", "last_verified_at"],
            refs: &[("superseded_by", "memories")],
            identidade: &["created_at", "project", "type"],
            ..tabela("memories")
        },
        Tabela {
            colunas: &["project", "title", "problem", "outcome", "out_of_scope", "status", "created_by", "created_at", "updated_at"],
            identidade: &["created_at", "project", "title"],
            ..tabela("goals")
        },
        Tabela {
            colunas: &[
                "project", "goal_id", "title", "description", "acceptance", "verify_command", "status", "blocked_reason", "progress",
                "next_step", "priority", "assignee", "branch", "pr_url", "created_by", "closed_by", "created_at", "updated_at",
                "claimed_at", "finished_at", "area", "critical", "rules", "reproved", "rating",
            ],
            refs: &[("goal_id", "goals")],
            identidade: &["created_at", "project"],
            ..tabela("work_items")
        },
        // `raw_notes`, `raw_facts` e `rule_sources` não entram: as palavras do cliente ficam neste PC.
        Tabela {
            colunas: &["project", "code", "kind", "text", "version", "status", "assumed", "author", "created_at", "updated_at", "approved_at"],
            identidade: &["created_at", "project", "code", "version"],
            ..tabela("rules")
        },
        Tabela {
            colunas: &["project", "work_item_id", "asker", "text", "status", "answer", "answered_by", "created_at", "updated_at"],
            refs: &[("work_item_id", "work_items")],
            identidade: &["created_at", "project", "text"],
            ..tabela("questions")
        },
        Tabela {
            colunas: &["project", "kind", "body", "version", "status", "author", "created_at", "updated_at", "approved_at"],
            identidade: &["created_at", "project", "kind", "version"],
            ..tabela("docs")
        },
        Tabela {
            colunas: &["item_id", "depends_on_id", "created_at"],
            refs: &[("item_id", "work_items"), ("depends_on_id", "work_items")],
            identidade: &["item_id", "depends_on_id"],
            ..tabela("work_item_deps")
        },
        Tabela {
            colunas: &[
                "project", "agent", "session_id", "started_at", "finished_at", "start_commit", "end_commit", "outcome", "work_item_id",
                "tokens_in", "tokens_cache_write", "tokens_cache_read", "tokens_out", "model", "error",
                "tokens_cache_5m", "calls", "compactions", "context_peak", "request", "activity", "request_rating",
            ],
            refs: &[("work_item_id", "work_items")],
            identidade: &["started_at", "agent", "project"],
            ..tabela("tasks")
        },
        Tabela {
            colunas: &[
                "project", "commit_hash", "type", "command", "environment", "status", "total_tests", "passed_tests", "failed_tests",
                "output_ref", "executed_by", "executed_at", "task_id",
            ],
            refs: &[("task_id", "tasks")],
            identidade: &["executed_at", "command"],
            ..tabela("verifications")
        },
        Tabela {
            colunas: &[
                "memory_id", "type", "source_path", "source_ref", "commit_hash", "verification_id", "description", "result",
                "created_at", "verified_at",
            ],
            refs: &[("memory_id", "memories"), ("verification_id", "verifications")],
            identidade: &["memory_id", "created_at", "type", "source_path"],
            ..tabela("evidences")
        },
        Tabela {
            colunas: &["memory_id", "type", "agent", "task_id", "note", "created_at"],
            refs: &[("memory_id", "memories"), ("task_id", "tasks")],
            identidade: &["memory_id", "created_at", "type"],
            ..tabela("memory_feedback")
        },
        Tabela {
            colunas: &["memory_id", "agent", "task_id", "query", "rank", "score", "sent", "tokens", "created_at"],
            refs: &[("memory_id", "memories"), ("task_id", "tasks")],
            identidade: &["memory_id", "created_at", "query"],
            ..tabela("memory_access")
        },
        Tabela {
            colunas: &["from_id", "to_id", "type", "agent", "note", "created_at"],
            refs: &[("from_id", "memories"), ("to_id", "memories")],
            identidade: &["from_id", "to_id", "type"],
            ..tabela("memory_relations")
        },
        Tabela {
            colunas: &["task_id", "hash", "subject", "author", "branch", "committed_at", "files"],
            refs: &[("task_id", "tasks")],
            identidade: &["task_id", "hash"],
            ..tabela("task_commits")
        },
        Tabela {
            chave: "task_id",
            gera_id: false,
            colunas: &["report", "checks", "created_at"],
            refs: &[("task_id", "tasks")],
            ..tabela("task_reports")
        },
        Tabela {
            colunas: &["memory_id", "from_status", "to_status", "reason", "task_id", "created_at"],
            refs: &[("memory_id", "memories"), ("task_id", "tasks")],
            identidade: &["memory_id", "created_at", "to_status"],
            ..tabela("memory_status_events")
        },
    ],
};

/// As conversas. `sessoes` fica de fora: a sessão do Claude Code só existe no
/// PC em que foi criada.
pub static CONVERSAS: Banco = Banco {
    nome: "conversas",
    esquema: 1,
    abrir: |p| crate::agentes::historico::abrir(p).map_err(|e| e.to_string()),
    depois: |_, _| Ok(()),
    conciliar: |_, _, _| vec![],
    tabelas: &[Tabela { gera_id: false, colunas: &["pet_id", "tipo", "de", "texto", "em"], ..tabela("mensagens") }],
};

#[cfg(test)]
#[path = "sincronia_testes.rs"]
mod testes;
