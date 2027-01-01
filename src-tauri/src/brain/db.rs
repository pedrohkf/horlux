//! Cérebro: banco de memórias (SQLite + FTS5), busca e métricas de uso.
//!
//! Nomes em inglês, seguindo `docs/cerebro/`. O esquema é versionado com
//! `PRAGMA user_version` (ver `MIGRATIONS`) e toda escrita abre a transação
//! já como escritor (`BEGIN IMMEDIATE`), para vários processos poderem
//! gravar no mesmo arquivo sem erro de "banco ocupado".

use std::path::{Path, PathBuf};
use std::time::Duration;

use rusqlite::{params, Connection, ErrorCode, OptionalExtension, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};

/// Tipos aceitos em `memories.type`.
pub const TYPES: &[&str] = &[
    "ARCHITECTURE",
    "DECISION",
    "CONTRACT",
    "IMPLEMENTATION",
    "CONVENTION",
    "BUG",
    "TASK",
    "GENERAL",
];

/// Status de uma memória.
/// - `ACTIVE`: conhecimento atual.
/// - `NEEDS_VERIFICATION` e `DISPUTED`: aparecem na busca, com aviso.
/// - `SUPERSEDED` e `INVALIDATED`: nunca aparecem como conhecimento atual
///   (continuam legíveis por id, para preservar o histórico).
pub const STATUS_ACTIVE: &str = "ACTIVE";
pub const STATUS_NEEDS_VERIFICATION: &str = "NEEDS_VERIFICATION";
pub const STATUS_SUPERSEDED: &str = "SUPERSEDED";
pub const STATUS_INVALIDATED: &str = "INVALIDATED";
pub const STATUS_DISPUTED: &str = "DISPUTED";
pub const STATUSES: &[&str] =
    &[STATUS_ACTIVE, STATUS_NEEDS_VERIFICATION, STATUS_SUPERSEDED, STATUS_INVALIDATED, STATUS_DISPUTED];

/// Tipos de evidência.
pub const EVIDENCE_KINDS: &[&str] = &[
    "SOURCE_CODE",
    "UNIT_TEST",
    "INTEGRATION_TEST",
    "E2E_TEST",
    "SPECIFICATION",
    "API_CONTRACT",
    "DOCUMENTATION",
    "GIT_COMMIT",
    "HUMAN_REVIEW",
    "AGENT_REPORT",
];
/// O que a evidência faz com a afirmação: sustenta, contradiz, ou não conclui.
pub const EVIDENCE_RESULTS: &[&str] = &["SUPPORTS", "CONTRADICTS", "INCONCLUSIVE"];
pub const VERIFICATION_KINDS: &[&str] = &["UNIT", "INTEGRATION", "E2E", "LINT", "BUILD", "OTHER"];
pub const VERIFICATION_STATUSES: &[&str] = &["PASS", "FAIL", "PARTIAL", "ERROR"];
/// Como uma tarefa (uma mensagem enviada a um agente, e a resposta) terminou.
pub const TASK_OUTCOMES: &[&str] = &["RUNNING", "DONE", "ERROR", "STOPPED"];
const TEXT_MAX: usize = 500;

/// Importância estrutural da memória, de 1 (baixa) a 5 (alta). Não é relevância
/// para uma consulta nem confiabilidade; padrão 3.
pub const PRIORITY_MIN: i64 = 1;
pub const PRIORITY_MAX: i64 = 5;
pub const PRIORITY_DEFAULT: i64 = 3;

const DEFAULT_LIMIT: i64 = 5;
const MAX_LIMIT: i64 = 10;
/// Quantas candidatas o ranking reordena por resultado pedido, e o teto.
const CANDIDATE_FACTOR: i64 = 4;
const MAX_CANDIDATES: i64 = 40;
const SUMMARY_MAX: usize = 160;
const BUSY_TIMEOUT: Duration = Duration::from_secs(10);
/// Tentativas extras de abrir a transação quando o banco está ocupado.
const BUSY_RETRIES: u32 = 3;

#[derive(Debug, thiserror::Error)]
pub enum BrainError {
    #[error("{0}")]
    Message(String),
    #[error(transparent)]
    Sql(#[from] rusqlite::Error),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

impl BrainError {
    pub(super) fn msg(s: impl Into<String>) -> Self {
        BrainError::Message(s.into())
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResult {
    pub id: i64,
    pub project: String,
    pub scope: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub title: String,
    pub summary: String,
    /// `ACTIVE`, `NEEDS_VERIFICATION` ou `DISPUTED`: os dois últimos pedem aviso.
    pub status: String,
    /// Nota do ranking (0 a 1, ver `ranking.rs`). Só ordena; não é confiança.
    pub score: f64,
}

/// Uma relação vista de uma das pontas: `from` e `to` são os ids na ordem em
/// que foi gravada, e `other_title` é o título da memória do outro lado.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Relation {
    pub from: i64,
    pub to: i64,
    #[serde(rename = "type")]
    pub kind: String,
    pub other_title: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Memory {
    pub id: i64,
    pub project: String,
    pub scope: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub title: String,
    pub summary: String,
    pub content: String,
    pub status: String,
    pub superseded_by: Option<i64>,
    /// Importância estrutural, de 1 a 5.
    pub priority: i64,
    /// Confiança estimada de 0 a 1, quando houver base para estimar (evidências); `None` se não.
    pub confidence: Option<f64>,
    pub created_at: String,
    /// Última alteração do **conteúdo** (título, resumo, texto). Acesso, status e evidências não mexem nela.
    pub updated_at: String,
    pub last_accessed_at: Option<String>,
    pub last_used_at: Option<String>,
    pub last_verified_at: Option<String>,
    /// Vezes em que foi recuperada (busca ou leitura).
    pub access_count: i64,
    pub use_count: i64,
    pub successful_use_count: i64,
    pub rejected_count: i64,
    /// Id do agente que escreveu a memória; `None` se não veio de um agente.
    pub agent: Option<String>,
    pub evidence: Vec<Evidence>,
}

/// Uma evidência: aponta para o artefato original (arquivo, commit, execução), sem copiá-lo.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Evidence {
    pub id: i64,
    pub memory_id: i64,
    #[serde(rename = "type")]
    pub kind: String,
    pub source_path: Option<String>,
    /// Símbolo ou linha dentro do arquivo.
    pub source_ref: Option<String>,
    /// Commit em que a evidência foi observada.
    pub commit_hash: Option<String>,
    pub verification_id: Option<i64>,
    /// O que esta evidência demonstra.
    pub description: String,
    pub result: String,
    pub created_at: String,
    /// Quando foi verificada; vazio se só foi declarada.
    pub verified_at: Option<String>,
}

#[derive(Debug, Default)]
pub struct NewEvidence<'a> {
    pub memory_id: i64,
    pub kind: &'a str,
    pub source_path: Option<&'a str>,
    pub source_ref: Option<&'a str>,
    pub commit_hash: Option<&'a str>,
    /// Execução que sustenta a evidência. Só o harness cria verificações.
    pub verification_id: Option<i64>,
    pub description: &'a str,
    /// Obrigatório coerente com a verificação, se houver; senão `SUPPORTS` por padrão.
    pub result: Option<&'a str>,
}

/// Uma execução de testes ou de outra verificação.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Verification {
    pub id: i64,
    pub project: String,
    pub commit_hash: Option<String>,
    #[serde(rename = "type")]
    pub kind: String,
    pub command: String,
    pub environment: String,
    pub status: String,
    pub total_tests: i64,
    pub passed_tests: i64,
    pub failed_tests: i64,
    /// Onde estão os logs completos (caminho ou URL). Os logs não ficam no banco.
    pub output_ref: Option<String>,
    pub executed_by: Option<String>,
    pub executed_at: String,
    /// Tarefa durante a qual a verificação foi observada, se houve.
    pub task_id: Option<i64>,
}

/// Uma tarefa: uma mensagem enviada a um agente e a resposta dele.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    pub id: i64,
    pub project: String,
    pub agent: String,
    pub session_id: Option<String>,
    pub started_at: String,
    pub finished_at: Option<String>,
    /// Commit do projeto quando a tarefa começou e quando terminou (vazio fora de um repositório git).
    pub start_commit: Option<String>,
    pub end_commit: Option<String>,
    pub outcome: String,
}

#[derive(Debug, Default)]
pub struct NewVerification<'a> {
    pub project: &'a str,
    pub commit_hash: Option<&'a str>,
    pub kind: &'a str,
    pub command: &'a str,
    pub environment: &'a str,
    pub status: &'a str,
    pub total_tests: i64,
    pub passed_tests: i64,
    pub failed_tests: i64,
    pub output_ref: Option<&'a str>,
    pub executed_by: Option<&'a str>,
    pub task_id: Option<i64>,
}

#[derive(Debug, Default)]
pub struct Search<'a> {
    pub query: &'a str,
    pub project: Option<&'a str>,
    pub kind: Option<&'a str>,
    /// Escopo da feature em andamento; as memórias dele vêm antes das `general`.
    pub scope: Option<&'a str>,
    pub limit: Option<i64>,
    /// Projeto de quem busca: as refs de design de outros projetos não aparecem. Vazio: vê todas.
    pub viewer: Option<&'a str>,
}

#[derive(Debug)]
pub struct NewMemory<'a> {
    pub project: &'a str,
    pub scope: &'a str,
    pub kind: &'a str,
    pub title: &'a str,
    pub summary: Option<&'a str>,
    pub content: &'a str,
    /// Arquivos que a memória cita, separados por vírgula, ponto e vírgula ou quebra de linha.
    /// Viram evidências `SOURCE_CODE` declaradas (ainda não verificadas).
    pub sources: &'a str,
    /// Commit citado; vira uma evidência `GIT_COMMIT` declarada.
    pub commit_ref: Option<&'a str>,
    /// Memória antiga que esta substitui; ela é preservada, só marcada.
    pub supersedes: Option<i64>,
    /// Agente autor (id do pet), vindo de `HORLUX_AGENTE`.
    pub agent: Option<&'a str>,
    /// Importância de 1 a 5; padrão 3.
    pub priority: Option<i64>,
}

/// Alterações em uma memória existente. Só o que vier preenchido muda.
#[derive(Debug, Default)]
pub struct MemoryEdit<'a> {
    pub title: Option<&'a str>,
    pub summary: Option<&'a str>,
    pub content: Option<&'a str>,
    pub priority: Option<i64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    /// (ferramenta, chamadas, tokens).
    pub calls: Vec<(String, i64, i64)>,
    pub searches_with_results: i64,
    pub searches_followed_by_read: i64,
    pub searches_without_results: i64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GraphNode {
    /// "memory:1", "project:app", "agent:pet-1", "source:src/x.rs", "scope:feature:pix".
    pub id: String,
    /// "memory", "project", "source", "scope" ou "agent".
    pub category: String,
    pub label: String,
    /// Só para memórias: tipo (DECISION, BUG...) e status (ACTIVE, SUPERSEDED).
    #[serde(rename = "type")]
    pub kind: Option<String>,
    pub status: Option<String>,
    /// Quantas arestas tocam o nó; serve para dimensionar a bolinha.
    pub degree: u32,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GraphEdge {
    pub from: String,
    pub to: String,
    /// "project", "source", "scope", "agent" ou "supersedes".
    #[serde(rename = "type")]
    pub kind: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Graph {
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
}

/// Até quantas notas o grafo aparece inteiro. Acima disso ele vira visão geral.
pub const GRAPH_WHOLE: i64 = 500;
/// Notas ligadas mostradas em volta de uma nota.
const GRAPH_AROUND: i64 = 60;
/// Escopos na visão geral: cada feature pode criar um, então só entram os maiores.
const GRAPH_SCOPES: i64 = 30;

/// Que parte do grafo a tela quer ver.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GraphQuery {
    pub project: Option<String>,
    pub agent: Option<String>,
    pub hide_superseded: bool,
    /// Quantas notas trazer quando elas não cabem todas.
    pub limit: Option<i64>,
    /// Só esta nota e as ligadas a ela.
    pub focus: Option<i64>,
    /// `focus` só vale se o cérebro não couber inteiro na tela.
    pub focus_if_large: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphView {
    /// "all", "overview" (só os centros), "part" (as notas principais) ou "local" (em volta de uma nota).
    pub mode: &'static str,
    /// Notas que passam nos filtros, e quantas delas vieram.
    pub total: i64,
    pub shown: i64,
    /// Notas de cada tipo, entre as que passam nos filtros.
    pub types: Vec<(String, i64)>,
    /// Todos os projetos e agentes com notas, para os filtros.
    pub projects: Vec<String>,
    pub agents: Vec<String>,
    #[serde(flatten)]
    pub graph: Graph,
}

pub struct Brain {
    pub(super) conn: Connection,
}

// ---------------------------------------------------------------------
// Abertura e migrações
// ---------------------------------------------------------------------

type Migration = fn(&Transaction) -> rusqlite::Result<()>;

/// Uma migração por versão do esquema: `MIGRATIONS[0]` leva da versão 0 à 1,
/// e assim por diante. Nunca edite uma migração já publicada; acrescente outra.
const MIGRATIONS: &[Migration] = &[migrate_v1, migrate_v2, migrate_v3, migrate_v4, migrate_v5, migrate_v6, migrate_v7, migrate_v8, migrate_v9, migrate_v10, migrate_v11, super::trabalho::migrar_v12, migrate_v13, super::time::migrar_v14, super::documentos::migrar_v15, super::metricas::migrar_v16, super::pesquisa::migrar_v17, super::metricas::migrar_v18, super::metricas::migrar_v19];
pub const VERSAO_DO_ESQUEMA: i64 = MIGRATIONS.len() as i64;

const SCHEMA_V1: &str = "
CREATE TABLE memories (
    id            INTEGER PRIMARY KEY,
    project       TEXT NOT NULL,
    scope         TEXT NOT NULL DEFAULT 'general',
    type          TEXT NOT NULL,
    title         TEXT NOT NULL,
    summary       TEXT NOT NULL,
    content       TEXT NOT NULL,
    sources       TEXT NOT NULL DEFAULT '',
    commit_ref    TEXT,
    status        TEXT NOT NULL DEFAULT 'ACTIVE',
    superseded_by INTEGER REFERENCES memories(id),
    created_at    TEXT NOT NULL DEFAULT (datetime('now')),
    updated_at    TEXT NOT NULL DEFAULT (datetime('now')),
    agent         TEXT
);
CREATE INDEX memories_filter ON memories(project, scope, status);

CREATE VIRTUAL TABLE memories_fts USING fts5(
    title, summary, content,
    content='memories', content_rowid='id',
    tokenize='unicode61 remove_diacritics 2'
);

CREATE TRIGGER memories_ai AFTER INSERT ON memories BEGIN
    INSERT INTO memories_fts(rowid, title, summary, content)
    VALUES (new.id, new.title, new.summary, new.content);
END;
CREATE TRIGGER memories_ad AFTER DELETE ON memories BEGIN
    INSERT INTO memories_fts(memories_fts, rowid, title, summary, content)
    VALUES ('delete', old.id, old.title, old.summary, old.content);
END;
CREATE TRIGGER memories_au AFTER UPDATE ON memories BEGIN
    INSERT INTO memories_fts(memories_fts, rowid, title, summary, content)
    VALUES ('delete', old.id, old.title, old.summary, old.content);
    INSERT INTO memories_fts(rowid, title, summary, content)
    VALUES (new.id, new.title, new.summary, new.content);
END;

-- Uma linha por chamada MCP: base para medir se o cérebro compensa.
-- `ids` vai no formato ',1,2,3,' (vírgulas nas pontas): `instr(search.ids, read.ids)`
-- casa um id inteiro e nunca pedaço de outro (',1,' não está em ',12,').
CREATE TABLE metrics (
    id              INTEGER PRIMARY KEY,
    ts              TEXT NOT NULL DEFAULT (datetime('now')),
    tool            TEXT NOT NULL,
    response_tokens INTEGER NOT NULL,
    ids             TEXT NOT NULL DEFAULT ''
);
";

/// Versão 1: esquema em inglês. Se existir o banco antigo (tabela `notas`, em
/// português), copia o que há nele traduzindo tipos e status, e o apaga.
fn migrate_v1(tx: &Transaction) -> rusqlite::Result<()> {
    tx.execute_batch(SCHEMA_V1)?;
    let legacy: bool = tx
        .prepare("SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'notas'")?
        .exists([])?;
    if !legacy {
        return Ok(());
    }
    let has_agent: bool = tx
        .prepare("SELECT 1 FROM pragma_table_info('notas') WHERE name = 'agente'")?
        .exists([])?;
    let agent = if has_agent { "agente" } else { "NULL" };
    tx.execute_batch(&format!(
        "INSERT INTO memories (id, project, scope, type, title, summary, content, sources, commit_ref,
                               status, superseded_by, created_at, updated_at, agent)
         SELECT id, projeto,
                CASE escopo WHEN 'geral' THEN 'general' ELSE escopo END,
                CASE tipo
                    WHEN 'decisao' THEN 'DECISION'
                    WHEN 'descartado' THEN 'DECISION'
                    WHEN 'capacidade' THEN 'IMPLEMENTATION'
                    WHEN 'contrato-api' THEN 'CONTRACT'
                    WHEN 'gotcha' THEN 'BUG'
                    WHEN 'estado' THEN 'TASK'
                    ELSE 'GENERAL'
                END,
                titulo, resumo, conteudo, fontes, commit_ref,
                CASE status WHEN 'ativa' THEN 'ACTIVE' ELSE 'SUPERSEDED' END,
                substituida_por, criado_em, atualizado_em, {agent}
         FROM notas;
         DROP TABLE notas_fts;
         DROP TABLE notas;
         DROP TABLE IF EXISTS metricas;"
    ))?;
    Ok(())
}

/// Versão 2: prioridade, confiança, datas de uso e contadores. O gatilho de
/// atualização passa a reindexar só quando título, resumo ou conteúdo mudam:
/// registrar um acesso não pode reescrever o índice de busca.
fn migrate_v2(tx: &Transaction) -> rusqlite::Result<()> {
    tx.execute_batch(
        "ALTER TABLE memories ADD COLUMN priority INTEGER NOT NULL DEFAULT 3
            CHECK (priority BETWEEN 1 AND 5);
         ALTER TABLE memories ADD COLUMN confidence REAL CHECK (confidence IS NULL OR confidence BETWEEN 0 AND 1);
         ALTER TABLE memories ADD COLUMN last_accessed_at TEXT;
         ALTER TABLE memories ADD COLUMN last_used_at TEXT;
         ALTER TABLE memories ADD COLUMN last_verified_at TEXT;
         ALTER TABLE memories ADD COLUMN access_count INTEGER NOT NULL DEFAULT 0;
         ALTER TABLE memories ADD COLUMN use_count INTEGER NOT NULL DEFAULT 0;
         ALTER TABLE memories ADD COLUMN successful_use_count INTEGER NOT NULL DEFAULT 0;
         ALTER TABLE memories ADD COLUMN rejected_count INTEGER NOT NULL DEFAULT 0;

         DROP TRIGGER memories_au;
         CREATE TRIGGER memories_au AFTER UPDATE OF title, summary, content ON memories BEGIN
             INSERT INTO memories_fts(memories_fts, rowid, title, summary, content)
             VALUES ('delete', old.id, old.title, old.summary, old.content);
             INSERT INTO memories_fts(rowid, title, summary, content)
             VALUES (new.id, new.title, new.summary, new.content);
         END;",
    )
}

/// Versão 3: evidências e verificações. As colunas `sources` e `commit_ref` das
/// memórias viram evidências (declaradas, sem verificação) e são removidas, para
/// haver uma fonte só da verdade. A confiança é recalculada a partir delas.
fn migrate_v3(tx: &Transaction) -> rusqlite::Result<()> {
    tx.execute_batch(
        "CREATE TABLE verifications (
             id           INTEGER PRIMARY KEY,
             project      TEXT NOT NULL,
             commit_hash  TEXT,
             type         TEXT NOT NULL,
             command      TEXT NOT NULL,
             environment  TEXT NOT NULL DEFAULT '',
             status       TEXT NOT NULL,
             total_tests  INTEGER NOT NULL DEFAULT 0 CHECK (total_tests >= 0),
             passed_tests INTEGER NOT NULL DEFAULT 0 CHECK (passed_tests >= 0),
             failed_tests INTEGER NOT NULL DEFAULT 0 CHECK (failed_tests >= 0),
             output_ref   TEXT,
             executed_by  TEXT,
             executed_at  TEXT NOT NULL DEFAULT (datetime('now'))
         );
         CREATE INDEX verifications_project ON verifications(project, commit_hash);

         CREATE TABLE evidences (
             id              INTEGER PRIMARY KEY,
             memory_id       INTEGER NOT NULL REFERENCES memories(id) ON DELETE CASCADE,
             type            TEXT NOT NULL,
             source_path     TEXT,
             source_ref      TEXT,
             commit_hash     TEXT,
             verification_id INTEGER REFERENCES verifications(id),
             description     TEXT NOT NULL,
             result          TEXT NOT NULL DEFAULT 'SUPPORTS',
             created_at      TEXT NOT NULL DEFAULT (datetime('now')),
             verified_at     TEXT
         );
         CREATE INDEX evidences_memory ON evidences(memory_id);
         CREATE INDEX evidences_verification ON evidences(verification_id);
         CREATE INDEX evidences_path ON evidences(source_path);",
    )?;

    let rows: Vec<(i64, String, Option<String>)> = tx
        .prepare("SELECT id, sources, commit_ref FROM memories")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<Result<_, _>>()?;
    for (id, sources, commit) in &rows {
        for path in split_sources(sources) {
            tx.execute(
                "INSERT INTO evidences (memory_id, type, source_path, description)
                 VALUES (?1, 'SOURCE_CODE', ?2, 'Fonte declarada ao salvar a memória; ainda não verificada')",
                params![id, path],
            )?;
        }
        if let Some(c) = commit.as_deref().map(str::trim).filter(|c| !c.is_empty()) {
            tx.execute(
                "INSERT INTO evidences (memory_id, type, commit_hash, description)
                 VALUES (?1, 'GIT_COMMIT', ?2, 'Commit declarado ao salvar a memória; ainda não verificado')",
                params![id, c],
            )?;
        }
        refresh_trust(tx, *id)?;
    }
    tx.execute_batch("ALTER TABLE memories DROP COLUMN sources; ALTER TABLE memories DROP COLUMN commit_ref;")?;
    Ok(())
}

/// Versão 4: tarefas. Cada mensagem enviada a um agente abre uma tarefa, que
/// guarda o commit de antes e o de depois; as verificações observadas durante
/// ela apontam para a tarefa (`verifications.task_id`).
fn migrate_v4(tx: &Transaction) -> rusqlite::Result<()> {
    tx.execute_batch(
        "CREATE TABLE tasks (
             id           INTEGER PRIMARY KEY,
             project      TEXT NOT NULL,
             agent        TEXT NOT NULL,
             session_id   TEXT,
             started_at   TEXT NOT NULL DEFAULT (datetime('now')),
             finished_at  TEXT,
             start_commit TEXT,
             end_commit   TEXT,
             outcome      TEXT NOT NULL DEFAULT 'RUNNING'
                          CHECK (outcome IN ('RUNNING', 'DONE', 'ERROR', 'STOPPED'))
         );
         CREATE INDEX tasks_agent ON tasks(agent, started_at);
         ALTER TABLE verifications ADD COLUMN task_id INTEGER REFERENCES tasks(id);
         CREATE INDEX verifications_task ON verifications(task_id);",
    )
}

/// Versão 5: agentes. Cada agente do app é uma linha, em vez de uma entrada
/// escrita à mão no código. `memories.agent` e `tasks.agent` continuam texto
/// livre (há agentes externos, como uma sessão do Claude Code ligada por MCP),
/// então não há chave estrangeira: o `id` daqui é o mesmo texto que eles usam.
/// Um agente nunca é apagado, só arquivado, para não perder o que se liga a ele.
fn migrate_v5(tx: &Transaction) -> rusqlite::Result<()> {
    tx.execute_batch(
        "CREATE TABLE agents (
             id           TEXT PRIMARY KEY,
             name         TEXT NOT NULL,
             project      TEXT NOT NULL,
             engine       TEXT NOT NULL CHECK (engine IN ('claude-code', 'codex', 'gemini')),
             shape        TEXT NOT NULL DEFAULT 'circulo'
                          CHECK (shape IN ('circulo', 'gota', 'triangulo', 'quadrado', 'blob')),
             color        TEXT NOT NULL DEFAULT '#8e8e93',
             folder       TEXT,
             instructions TEXT NOT NULL DEFAULT '',
             auto_mode    INTEGER NOT NULL DEFAULT 0 CHECK (auto_mode IN (0, 1)),
             pinned       INTEGER NOT NULL DEFAULT 0 CHECK (pinned IN (0, 1)),
             created_at   TEXT NOT NULL DEFAULT (datetime('now')),
             archived_at  TEXT
         );
         CREATE INDEX agents_active ON agents(archived_at, name);",
    )
}

/// Versão 6: feedback sobre o uso de memórias (`MemoryFeedback`). Os contadores
/// em `memories` (`use_count`, `successful_use_count`, `rejected_count`) já
/// existiam; o feedback é o que os alimenta e alimenta a utilidade do ranking.
fn migrate_v6(tx: &Transaction) -> rusqlite::Result<()> {
    tx.execute_batch(
        "CREATE TABLE memory_feedback (
             id         INTEGER PRIMARY KEY,
             memory_id  INTEGER NOT NULL REFERENCES memories(id),
             type       TEXT NOT NULL
                        CHECK (type IN ('USEFUL', 'IRRELEVANT', 'OUTDATED', 'INCORRECT', 'CONTRADICTORY')),
             agent      TEXT,
             task_id    INTEGER REFERENCES tasks(id),
             note       TEXT,
             created_at TEXT NOT NULL DEFAULT (datetime('now'))
         );
         CREATE INDEX memory_feedback_memory ON memory_feedback(memory_id);",
    )
}

/// Versão 7: acessos e relações. `memory_access` guarda, por busca, cada
/// memória achada com a posição e a nota, e se ela foi de fato enviada ao
/// agente (`sent`) ou ficou de fora do limite. `memory_relations` liga
/// memórias com os 6 tipos da especificação; as trocas de versão que já
/// existiam em `superseded_by` viram relações `SUPERSEDES`.
fn migrate_v7(tx: &Transaction) -> rusqlite::Result<()> {
    tx.execute_batch(
        "CREATE TABLE memory_access (
             id        INTEGER PRIMARY KEY,
             memory_id INTEGER NOT NULL REFERENCES memories(id),
             agent     TEXT,
             task_id   INTEGER REFERENCES tasks(id),
             query     TEXT NOT NULL,
             rank      INTEGER NOT NULL,
             score     REAL NOT NULL,
             sent      INTEGER NOT NULL CHECK (sent IN (0, 1)),
             tokens    INTEGER NOT NULL DEFAULT 0,
             created_at TEXT NOT NULL DEFAULT (datetime('now'))
         );
         CREATE INDEX memory_access_memory ON memory_access(memory_id);
         CREATE TABLE memory_relations (
             id         INTEGER PRIMARY KEY,
             from_id    INTEGER NOT NULL REFERENCES memories(id),
             to_id      INTEGER NOT NULL REFERENCES memories(id),
             type       TEXT NOT NULL
                        CHECK (type IN ('SUPPORTS', 'CONTRADICTS', 'SUPERSEDES', 'DEPENDS_ON', 'RELATED_TO', 'DERIVED_FROM')),
             agent      TEXT,
             note       TEXT,
             created_at TEXT NOT NULL DEFAULT (datetime('now')),
             CHECK (from_id <> to_id),
             UNIQUE (from_id, to_id, type)
         );
         CREATE INDEX memory_relations_to ON memory_relations(to_id);
         INSERT INTO memory_relations (from_id, to_id, type)
             SELECT superseded_by, id, 'SUPERSEDES' FROM memories
             WHERE superseded_by IS NOT NULL AND superseded_by <> id;",
    )
}

/// Versão 8: o que o harness viu da tarefa no Git (`task_commits`) e o
/// relatório que o agente entregou ao concluir (`task_reports`, um por tarefa).
fn migrate_v8(tx: &Transaction) -> rusqlite::Result<()> {
    tx.execute_batch(
        "CREATE TABLE task_commits (
             id           INTEGER PRIMARY KEY,
             task_id      INTEGER NOT NULL REFERENCES tasks(id),
             hash         TEXT NOT NULL,
             subject      TEXT NOT NULL,
             author       TEXT NOT NULL,
             branch       TEXT,
             committed_at TEXT NOT NULL,
             files        TEXT NOT NULL DEFAULT '',
             UNIQUE (task_id, hash)
         );
         CREATE INDEX task_commits_hash ON task_commits(hash);
         CREATE TABLE task_reports (
             task_id    INTEGER PRIMARY KEY REFERENCES tasks(id),
             report     TEXT NOT NULL,
             checks     TEXT NOT NULL DEFAULT '',
             created_at TEXT NOT NULL DEFAULT (datetime('now'))
         );",
    )
}

/// Versão 9: histórico das mudanças de status. A revalidação muda o status de
/// memórias sem o agente pedir; cada mudança guarda de onde veio, para o
/// histórico anterior não se perder e para dar para auditar o porquê.
fn migrate_v9(tx: &Transaction) -> rusqlite::Result<()> {
    tx.execute_batch(
        "CREATE TABLE memory_status_events (
             id          INTEGER PRIMARY KEY,
             memory_id   INTEGER NOT NULL REFERENCES memories(id),
             from_status TEXT NOT NULL,
             to_status   TEXT NOT NULL,
             reason      TEXT NOT NULL,
             task_id     INTEGER REFERENCES tasks(id),
             created_at  TEXT NOT NULL DEFAULT (datetime('now'))
         );
         CREATE INDEX memory_status_events_memory ON memory_status_events(memory_id);",
    )
}

/// Versão 10: endereço do repositório do projeto do agente. A pasta no disco
/// muda de PC para PC (e de sistema para sistema); o repositório é o mesmo, e a
/// pasta é montada em `<raiz do Horlux>/<projeto>` em cada máquina (`workspace`).
fn migrate_v10(tx: &Transaction) -> rusqlite::Result<()> {
    tx.execute_batch("ALTER TABLE agents ADD COLUMN repo_url TEXT;")
}

/// Versão 11: tabelas de controle da sincronização entre PCs (`sincronia.rs`).
/// Os gatilhos e as visões de id são criados à parte, por `sincronia::instalar`.
fn migrate_v11(tx: &Transaction) -> rusqlite::Result<()> {
    tx.execute_batch(crate::sincronia::ESQUEMA_LOCAL)
}

/// Versão 13: as skills de cada agente (lista JSON). NULL: usa todas as instaladas.
fn migrate_v13(tx: &Transaction) -> rusqlite::Result<()> {
    tx.execute_batch("ALTER TABLE agents ADD COLUMN skills TEXT;")
}

/// Refaz a confiança das memórias afetadas por linhas que chegaram de outro PC
/// (`None`: de todas). Ela não viaja, porque sai das evidências.
pub fn recalcular_confianca(conn: &Connection, tocados: Option<&[(String, String)]>) -> rusqlite::Result<()> {
    let mut ids = std::collections::BTreeSet::new();
    let mut juntar = |sql: &str, chave: Option<&str>| -> rusqlite::Result<()> {
        let mut st = conn.prepare_cached(sql)?;
        let linhas = st.query_map(rusqlite::params_from_iter(chave), |r| r.get::<_, i64>(0))?;
        for id in linhas {
            ids.insert(id?);
        }
        Ok(())
    };
    match tocados {
        None => juntar("SELECT id FROM memories", None)?,
        Some(l) => {
            for (tabela, chave) in l {
                let sql = match tabela.as_str() {
                    "memories" => "SELECT id FROM memories WHERE id = CAST(?1 AS INTEGER)",
                    "evidences" => "SELECT memory_id FROM evidences WHERE id = CAST(?1 AS INTEGER)",
                    "verifications" => "SELECT memory_id FROM evidences WHERE verification_id = CAST(?1 AS INTEGER)",
                    _ => continue,
                };
                juntar(sql, Some(chave))?;
            }
        }
    }
    for id in ids {
        refresh_trust(conn, id)?;
    }
    Ok(())
}

/// Resumo do cérebro (`overview`).
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Overview {
    pub active: i64,
    pub pending: i64,
    pub last_update: Option<String>,
    pub types: Vec<(String, i64)>,
    pub projects: Vec<(String, i64)>,
    /// `AAAA-MM-DD` e quantas notas nasceram no dia.
    pub days: Vec<(String, i64)>,
}

/// Uma memória na fila de revisão, com o porquê e as evidências para decidir.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewItem {
    pub id: i64,
    pub project: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub title: String,
    pub summary: String,
    pub content: String,
    pub status: String,
    pub priority: i64,
    pub confidence: Option<f64>,
    /// Por que entrou na fila (ex.: "'src/a.rs' mudou na tarefa #12").
    pub reason: Option<String>,
    pub flagged_at: Option<String>,
    pub evidence: Vec<Evidence>,
}

/// O que a revalidação de uma tarefa fez.
#[derive(Debug, Default, PartialEq)]
pub struct Revalidation {
    /// Memórias marcadas `NEEDS_VERIFICATION` porque um arquivo da evidência mudou.
    pub flagged: Vec<i64>,
    /// Voltaram a `ACTIVE`: o mesmo teste que as sustentava passou de novo.
    pub revalidated: Vec<i64>,
    /// Foram a `DISPUTED`: o mesmo teste falhou agora.
    pub disputed: Vec<i64>,
}

fn same_file(evidence_path: &str, changed: &str) -> bool {
    let (a, b) = (evidence_path.trim_start_matches("./"), changed.trim_start_matches("./"));
    a == b || a.ends_with(&format!("/{b}")) || b.ends_with(&format!("/{a}"))
}

pub const RELATION_KINDS: &[&str] = &["SUPPORTS", "CONTRADICTS", "SUPERSEDES", "DEPENDS_ON", "RELATED_TO", "DERIVED_FROM"];

pub const FEEDBACK_KINDS: &[&str] = &["USEFUL", "IRRELEVANT", "OUTDATED", "INCORRECT", "CONTRADICTORY"];

fn split_sources(sources: &str) -> Vec<&str> {
    sources
        .split(|c| c == ',' || c == ';' || c == '\n')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect()
}

/// Recalcula a confiança e a data da última verificação de uma memória a
/// partir das evidências dela. Chamado dentro da transação que as mudou.
fn refresh_trust(tx: &Connection, memory_id: i64) -> rusqlite::Result<()> {
    let rows: Vec<(String, String, Option<String>)> = tx
        .prepare_cached(
            "SELECT e.type, e.result, v.status
             FROM evidences e LEFT JOIN verifications v ON v.id = e.verification_id
             WHERE e.memory_id = ?1",
        )?
        .query_map([memory_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<Result<_, _>>()?;
    let views: Vec<super::trust::EvidenceView> = rows
        .iter()
        .map(|(k, r, v)| super::trust::EvidenceView { kind: k, result: r, verification: v.as_deref() })
        .collect();
    let confidence = super::trust::confidence(&views);
    let verified: Option<String> = tx.query_row(
        "SELECT MAX(verified_at) FROM evidences WHERE memory_id = ?1",
        [memory_id],
        |r| r.get(0),
    )?;
    tx.execute(
        "UPDATE memories SET confidence = ?2, last_verified_at = ?3 WHERE id = ?1",
        params![memory_id, confidence, verified],
    )?;
    Ok(())
}

/// `~/.horlux/brain.db`, ou o caminho em `HORLUX_BRAIN_DB`.
pub fn default_path() -> Result<PathBuf, BrainError> {
    if let Some(p) = std::env::var_os("HORLUX_BRAIN_DB") {
        return Ok(PathBuf::from(p));
    }
    let base = directories::BaseDirs::new()
        .ok_or_else(|| BrainError::msg("Não foi possível achar a pasta pessoal"))?;
    Ok(base.home_dir().join(".horlux").join("brain.db"))
}

fn is_busy(e: &rusqlite::Error) -> bool {
    matches!(e.sqlite_error_code(), Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked))
}

/// Repete uma operação enquanto o banco estiver ocupado. Há passos (como trocar
/// para WAL num banco novo) em que o SQLite devolve "ocupado" na hora, sem
/// esperar o `busy_timeout`; aberturas simultâneas esbarram nisso.
fn retry_busy<T>(mut f: impl FnMut() -> rusqlite::Result<T>) -> rusqlite::Result<T> {
    let mut tentativa = 0u32;
    loop {
        match f() {
            Err(e) if is_busy(&e) && tentativa < 20 => {
                tentativa += 1;
                std::thread::sleep(Duration::from_millis(20 * u64::from(tentativa.min(10))));
            }
            r => return r,
        }
    }
}

/// Abre uma transação de escrita. O `BEGIN IMMEDIATE` pega o direito de
/// escrever já no começo (a espera de `busy_timeout` vale aqui), em vez de
/// ler primeiro e falhar na hora ao tentar virar escritor. Se ainda assim o
/// banco estiver ocupado, tenta de novo algumas vezes.
pub(super) fn begin_write(conn: &Connection) -> rusqlite::Result<Transaction<'_>> {
    let mut tentativa = 0;
    loop {
        match Transaction::new_unchecked(conn, TransactionBehavior::Immediate) {
            Err(e) if is_busy(&e) && tentativa < BUSY_RETRIES => {
                tentativa += 1;
                std::thread::sleep(Duration::from_millis(50 * u64::from(tentativa)));
            }
            r => return r,
        }
    }
}

/// Leva o banco até a última versão, sob o lock de escrita. Dois processos
/// abrindo ao mesmo tempo não aplicam a mesma migração duas vezes: o segundo
/// espera o primeiro e então lê a versão já atualizada.
fn migrate(conn: &Connection) -> Result<(), BrainError> {
    let atual: usize = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
    if atual >= MIGRATIONS.len() {
        return Ok(());
    }
    let tx = begin_write(conn)?;
    let atual: usize = tx.pragma_query_value(None, "user_version", |r| r.get(0))?;
    for (i, migracao) in MIGRATIONS.iter().enumerate().skip(atual) {
        migracao(&tx)?;
        tx.pragma_update(None, "user_version", (i + 1) as i64)?;
    }
    tx.commit()?;
    Ok(())
}

impl Brain {
    pub fn open_default() -> Result<Self, BrainError> {
        Self::open(&default_path()?)
    }

    pub fn open(path: &Path) -> Result<Self, BrainError> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let conn = Connection::open(path)?;
        // A espera vem antes de tudo, inclusive do `journal_mode`, que também pode disputar o arquivo.
        conn.busy_timeout(BUSY_TIMEOUT)?;
        // WAL: leitores não travam o escritor, e o app e os servidores MCP dividem o arquivo.
        retry_busy(|| conn.pragma_update(None, "journal_mode", "WAL"))?;
        retry_busy(|| match migrate(&conn) {
            Ok(()) => Ok(()),
            Err(BrainError::Sql(e)) => Err(e),
            Err(outra) => {
                // Erro que não é de SQL (não deveria acontecer aqui) não se repete.
                eprintln!("cérebro: migração falhou: {outra}");
                Err(rusqlite::Error::InvalidQuery)
            }
        })?;
        retry_busy(|| crate::sincronia::instalar(&conn, &crate::sincronia::CEREBRO))?;
        // Depois das migrações: elas copiam dados fora de ordem e `PRAGMA foreign_keys` não vale dentro de transação.
        conn.pragma_update(None, "foreign_keys", true)?;
        Ok(Brain { conn })
    }

    pub fn into_conn(self) -> Connection {
        self.conn
    }

    // -----------------------------------------------------------------
    // Busca
    // -----------------------------------------------------------------

    pub fn search(&self, b: &Search) -> Result<Vec<SearchResult>, BrainError> {
        let terms = fts_terms(b.query);
        if terms.is_empty() {
            return Err(BrainError::msg("A busca precisa de ao menos uma palavra"));
        }
        let limit = b.limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT);
        let mut all = self.search_all(b, &terms, limit)?;
        all.truncate(limit as usize);
        Ok(all)
    }

    /// Como `search`, mas registra o acesso: cada candidata com a posição e a
    /// nota, marcando as que foram enviadas ao agente (as `limit` primeiras) e
    /// as que ficaram de fora. Falha ao registrar nunca derruba a busca.
    pub fn search_logged(&self, b: &Search, agent: Option<&str>) -> Result<Vec<SearchResult>, BrainError> {
        let terms = fts_terms(b.query);
        if terms.is_empty() {
            return Err(BrainError::msg("A busca precisa de ao menos uma palavra"));
        }
        let limit = b.limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT);
        let mut all = self.search_all(b, &terms, limit)?;
        let _ = self.log_access(b.query, agent, &all, limit as usize);
        all.truncate(limit as usize);
        Ok(all)
    }

    fn log_access(&self, query: &str, agent: Option<&str>, found: &[SearchResult], sent: usize) -> Result<(), BrainError> {
        if found.is_empty() {
            return Ok(());
        }
        let tx = begin_write(&self.conn)?;
        let task: Option<i64> = match non_empty(agent) {
            Some(a) => tx
                .query_row("SELECT id FROM tasks WHERE agent = ?1 AND outcome = 'RUNNING' AND id > (SELECT slot * 1000000 FROM sync_local) AND id < (SELECT (slot + 1) * 1000000 FROM sync_local) ORDER BY id DESC LIMIT 1", [a], |r| r.get(0))
                .optional()?,
            None => None,
        };
        for (i, m) in found.iter().enumerate() {
            let was_sent = i < sent;
            // Custo aproximado: só o que foi enviado custa tokens ao agente.
            let tokens = if was_sent { ((m.title.chars().count() + m.summary.chars().count()) / 4) as i64 } else { 0 };
            tx.execute(
                "INSERT INTO memory_access (id, memory_id, agent, task_id, query, rank, score, sent, tokens)
                 VALUES ((SELECT id FROM novo_id_memory_access), ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![m.id, non_empty(agent), task, query, (i + 1) as i64, m.score, was_sent, tokens],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    fn search_all(&self, b: &Search, terms: &[String], limit: i64) -> Result<Vec<SearchResult>, BrainError> {
        // Tenta com todas as palavras; se nada casar, relaxa para qualquer uma.
        let e = self.query(&terms.join(" AND "), b, limit)?;
        if !e.is_empty() || terms.len() == 1 {
            return Ok(e);
        }
        self.query(&terms.join(" OR "), b, limit)
    }

    fn query(&self, fts: &str, b: &Search, limit: i64) -> Result<Vec<SearchResult>, BrainError> {
        // Pega mais candidatas do que o limite pelo bm25 e reordena pela fórmula completa.
        let candidates = (limit * CANDIDATE_FACTOR).min(MAX_CANDIDATES);
        let viewer = b.viewer.and_then(super::refs::prefixo_do_projeto);
        let mut stmt = self.conn.prepare_cached(
            "SELECT m.id, m.project, m.scope, m.type, m.title, m.summary, m.status,
                    bm25(memories_fts, 5.0, 2.0, 1.0), m.confidence, m.priority,
                    m.successful_use_count, m.rejected_count,
                    julianday('now') - julianday(MAX(m.updated_at, COALESCE(m.last_verified_at, m.updated_at)))
             FROM memories_fts
             JOIN memories m ON m.id = memories_fts.rowid
             WHERE memories_fts MATCH ?1
               AND m.status IN ('ACTIVE', 'NEEDS_VERIFICATION', 'DISPUTED')
               AND (?2 IS NULL OR m.project = ?2)
               AND (?3 IS NULL OR m.type = ?3)
               AND (?4 IS NULL OR m.scope IN (?4, 'general'))
               AND (?6 IS NULL OR m.project <> 'design' OR m.scope NOT LIKE 'ref:%:%'
                    OR substr(m.scope, 1, length(?6)) = ?6)
             ORDER BY bm25(memories_fts, 5.0, 2.0, 1.0)
             LIMIT ?5",
        )?;
        let rows = stmt.query_map(params![fts, b.project, b.kind, b.scope, candidates, viewer], |r| {
            let status: String = r.get(6)?;
            let score = super::ranking::score(&super::ranking::Signals {
                bm25: r.get(7)?,
                confidence: r.get(8)?,
                priority: r.get(9)?,
                successful_use_count: r.get(10)?,
                rejected_count: r.get(11)?,
                age_days: r.get(12)?,
                status: &status,
            });
            Ok(SearchResult {
                id: r.get(0)?,
                project: r.get(1)?,
                scope: r.get(2)?,
                kind: r.get(3)?,
                title: r.get(4)?,
                summary: r.get(5)?,
                status,
                score,
            })
        })?;
        let mut found: Vec<SearchResult> = rows.collect::<Result<_, _>>()?;
        // Com escopo pedido, o da feature vem antes do geral; dentro de cada grupo, a nota.
        let scoped = |m: &SearchResult| b.scope.is_some_and(|s| m.scope == s);
        found.sort_by(|a, c| {
            scoped(c)
                .cmp(&scoped(a))
                .then(c.score.total_cmp(&a.score))
                .then(a.id.cmp(&c.id))
        });
        Ok(found)
    }

    pub fn read(&self, id: i64) -> Result<Option<Memory>, BrainError> {
        Ok(self
            .conn
            .query_row(
                "SELECT id, project, scope, type, title, summary, content,
                        status, superseded_by, created_at, updated_at, agent,
                        priority, confidence, last_accessed_at, last_used_at, last_verified_at,
                        access_count, use_count, successful_use_count, rejected_count
                 FROM memories WHERE id = ?1",
                [id],
                |r| {
                    Ok(Memory {
                        id: r.get(0)?,
                        project: r.get(1)?,
                        scope: r.get(2)?,
                        kind: r.get(3)?,
                        title: r.get(4)?,
                        summary: r.get(5)?,
                        content: r.get(6)?,
                        status: r.get(7)?,
                        superseded_by: r.get(8)?,
                        created_at: r.get(9)?,
                        updated_at: r.get(10)?,
                        agent: r.get(11)?,
                        priority: r.get(12)?,
                        confidence: r.get(13)?,
                        last_accessed_at: r.get(14)?,
                        last_used_at: r.get(15)?,
                        last_verified_at: r.get(16)?,
                        access_count: r.get(17)?,
                        use_count: r.get(18)?,
                        successful_use_count: r.get(19)?,
                        rejected_count: r.get(20)?,
                        evidence: Vec::new(),
                    })
                },
            )
            .optional()?
            .map(|mut m| -> Result<Memory, BrainError> {
                m.evidence = self.evidence_of(m.id)?;
                if m.project == super::refs::PROJETO && m.scope.starts_with("ref:") {
                    m.content = super::refs::caminhos_deste_pc(&m.content);
                }
                Ok(m)
            })
            .transpose()?)
    }

    /// Evidências de uma memória, da mais antiga para a mais nova.
    pub fn evidence_of(&self, memory_id: i64) -> Result<Vec<Evidence>, BrainError> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT id, memory_id, type, source_path, source_ref, commit_hash, verification_id,
                    description, result, created_at, verified_at
             FROM evidences WHERE memory_id = ?1 ORDER BY id",
        )?;
        let rows = stmt.query_map([memory_id], |r| {
            Ok(Evidence {
                id: r.get(0)?,
                memory_id: r.get(1)?,
                kind: r.get(2)?,
                source_path: r.get(3)?,
                source_ref: r.get(4)?,
                commit_hash: r.get(5)?,
                verification_id: r.get(6)?,
                description: r.get(7)?,
                result: r.get(8)?,
                created_at: r.get(9)?,
                verified_at: r.get(10)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn verification(&self, id: i64) -> Result<Option<Verification>, BrainError> {
        Ok(self
            .conn
            .query_row(
                "SELECT id, project, commit_hash, type, command, environment, status, total_tests,
                        passed_tests, failed_tests, output_ref, executed_by, executed_at, task_id
                 FROM verifications WHERE id = ?1",
                [id],
                |r| {
                    Ok(Verification {
                        id: r.get(0)?,
                        project: r.get(1)?,
                        commit_hash: r.get(2)?,
                        kind: r.get(3)?,
                        command: r.get(4)?,
                        environment: r.get(5)?,
                        status: r.get(6)?,
                        total_tests: r.get(7)?,
                        passed_tests: r.get(8)?,
                        failed_tests: r.get(9)?,
                        output_ref: r.get(10)?,
                        executed_by: r.get(11)?,
                        executed_at: r.get(12)?,
                        task_id: r.get(13)?,
                    })
                },
            )
            .optional()?)
    }

    // -----------------------------------------------------------------
    // Escrita
    // -----------------------------------------------------------------

    pub fn save(&self, n: &NewMemory) -> Result<i64, BrainError> {
        if !TYPES.contains(&n.kind) {
            return Err(BrainError::msg(format!(
                "Tipo '{}' inválido. Use: {}",
                n.kind,
                TYPES.join(", ")
            )));
        }
        for (campo, valor) in [("project", n.project), ("title", n.title), ("content", n.content)] {
            if valor.trim().is_empty() {
                return Err(BrainError::msg(format!("O campo '{campo}' não pode ser vazio")));
            }
        }
        let priority = n.priority.unwrap_or(PRIORITY_DEFAULT);
        check_priority(priority)?;
        let summary = match n.summary.map(str::trim).filter(|s| !s.is_empty()) {
            Some(r) => r.to_string(),
            None => summary_of(n.content),
        };

        let tx = begin_write(&self.conn)?;
        if let Some(old) = n.supersedes {
            let exists: Option<String> = tx
                .query_row("SELECT status FROM memories WHERE id = ?1", [old], |r| r.get(0))
                .optional()?;
            if exists.is_none() {
                return Err(BrainError::msg(format!("Memória #{old} não existe")));
            }
        }
        tx.execute(
            "INSERT INTO memories (id, project, scope, type, title, summary, content, agent, priority)
             VALUES ((SELECT id FROM novo_id_memories), ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                n.project.trim(),
                n.scope.trim(),
                n.kind,
                n.title.trim(),
                summary,
                n.content,
                n.agent.map(str::trim).filter(|a| !a.is_empty()),
                priority
            ],
        )?;
        let id = tx.last_insert_rowid();
        for path in split_sources(n.sources) {
            tx.execute(
                "INSERT INTO evidences (id, memory_id, type, source_path, description)
                 VALUES ((SELECT id FROM novo_id_evidences), ?1, 'SOURCE_CODE', ?2, 'Fonte declarada ao salvar a memória; ainda não verificada')",
                params![id, path],
            )?;
        }
        if let Some(c) = n.commit_ref.map(str::trim).filter(|c| !c.is_empty()) {
            tx.execute(
                "INSERT INTO evidences (id, memory_id, type, commit_hash, description)
                 VALUES ((SELECT id FROM novo_id_evidences), ?1, 'GIT_COMMIT', ?2, 'Commit declarado ao salvar a memória; ainda não verificado')",
                params![id, c],
            )?;
        }
        refresh_trust(&tx, id)?;
        if let Some(old) = n.supersedes {
            tx.execute(
                // Trocar de versão não altera o texto da memória antiga: `updated_at` fica como está.
                "UPDATE memories SET status = 'SUPERSEDED', superseded_by = ?1 WHERE id = ?2",
                params![id, old],
            )?;
            tx.execute(
                "INSERT OR IGNORE INTO memory_relations (id, from_id, to_id, type, agent) VALUES ((SELECT id FROM novo_id_memory_relations), ?1, ?2, 'SUPERSEDES', ?3)",
                params![id, old, n.agent.map(str::trim).filter(|a| !a.is_empty())],
            )?;
        }
        tx.commit()?;
        Ok(id)
    }

    /// Registra uma execução de testes ou de outra verificação. Os logs completos
    /// ficam fora do banco; aqui vai só a referência (`output_ref`).
    pub fn add_verification(&self, v: &NewVerification) -> Result<i64, BrainError> {
        if v.project.trim().is_empty() {
            return Err(BrainError::msg("O campo 'project' não pode ser vazio"));
        }
        if v.command.trim().is_empty() {
            return Err(BrainError::msg("O campo 'command' não pode ser vazio"));
        }
        check_one_of("tipo de verificação", v.kind, VERIFICATION_KINDS)?;
        check_one_of("status de verificação", v.status, VERIFICATION_STATUSES)?;
        for (campo, valor) in [("command", Some(v.command)), ("output_ref", v.output_ref), ("environment", Some(v.environment))] {
            if valor.is_some_and(|x| x.chars().count() > TEXT_MAX) {
                return Err(BrainError::msg(format!("'{campo}' passa de {TEXT_MAX} caracteres: guarde o log fora do banco e passe só a referência")));
            }
        }
        if v.total_tests < 0 || v.passed_tests < 0 || v.failed_tests < 0 || v.passed_tests + v.failed_tests > v.total_tests {
            return Err(BrainError::msg("Contagem de testes incoerente: aprovados + falhos não pode passar do total"));
        }
        if v.status == "PASS" && v.failed_tests > 0 {
            return Err(BrainError::msg("Status PASS com testes falhos"));
        }
        let tx = begin_write(&self.conn)?;
        tx.execute(
            "INSERT INTO verifications (id, project, commit_hash, type, command, environment, status,
                                       total_tests, passed_tests, failed_tests, output_ref, executed_by, task_id)
             VALUES ((SELECT id FROM novo_id_verifications), ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            params![
                v.project.trim(),
                v.commit_hash.map(str::trim).filter(|c| !c.is_empty()),
                v.kind,
                v.command.trim(),
                v.environment.trim(),
                v.status,
                v.total_tests,
                v.passed_tests,
                v.failed_tests,
                v.output_ref.map(str::trim).filter(|c| !c.is_empty()),
                v.executed_by.map(str::trim).filter(|c| !c.is_empty()),
                v.task_id,
            ],
        )?;
        let id = tx.last_insert_rowid();
        tx.commit()?;
        Ok(id)
    }

    /// Abre uma tarefa para o agente. Um agente responde a uma mensagem por vez,
    /// então qualquer tarefa dele ainda `RUNNING` é de uma execução que morreu
    /// (o app fechou, o computador caiu) e passa a `ERROR`.
    pub fn start_task(&self, project: &str, agent: &str, session_id: Option<&str>, start_commit: Option<&str>) -> Result<i64, BrainError> {
        if project.trim().is_empty() || agent.trim().is_empty() {
            return Err(BrainError::msg("Tarefa precisa de projeto e agente"));
        }
        let tx = begin_write(&self.conn)?;
        tx.execute(
            "UPDATE tasks SET outcome = 'ERROR', finished_at = datetime('now')
             WHERE agent = ?1 AND outcome = 'RUNNING'
               -- As da faixa de outro PC podem estar rodando lá agora.
               AND (id < 1000000 OR id / 1000000 = (SELECT slot FROM sync_local))",
            [agent.trim()],
        )?;
        tx.execute(
            // Já nasce ligada à tarefa de trabalho que o agente tem em curso, se houver.
            "INSERT INTO tasks (id, project, agent, session_id, start_commit, work_item_id)
             VALUES ((SELECT id FROM novo_id_tasks), ?1, ?2, ?3, ?4,
                     (SELECT id FROM work_items WHERE assignee = ?2 AND project = ?1 AND status = 'DOING' ORDER BY claimed_at DESC LIMIT 1))",
            params![project.trim(), agent.trim(), non_empty(session_id), non_empty(start_commit)],
        )?;
        let id = tx.last_insert_rowid();
        tx.commit()?;
        Ok(id)
    }

    /// Fecha a tarefa com o resultado, o commit de depois e a sessão (só se ainda não havia uma).
    pub fn finish_task(&self, id: i64, outcome: &str, session_id: Option<&str>, end_commit: Option<&str>) -> Result<(), BrainError> {
        check_one_of("resultado de tarefa", outcome, TASK_OUTCOMES)?;
        if outcome == "RUNNING" {
            return Err(BrainError::msg("Uma tarefa que terminou não pode ficar RUNNING"));
        }
        let tx = begin_write(&self.conn)?;
        let n = tx.execute(
            "UPDATE tasks SET outcome = ?2, finished_at = datetime('now'),
                    session_id = COALESCE(session_id, ?3), end_commit = ?4
             WHERE id = ?1",
            params![id, outcome, non_empty(session_id), non_empty(end_commit)],
        )?;
        if n == 0 {
            return Err(BrainError::msg(format!("Tarefa #{id} não existe")));
        }
        tx.commit()?;
        Ok(())
    }

    /// Guarda os commits que o harness viu durante a tarefa. Repetir não duplica.
    pub fn add_task_commits(&self, task_id: i64, branch: Option<&str>, commits: &[super::git::GitCommit]) -> Result<(), BrainError> {
        if commits.is_empty() {
            return Ok(());
        }
        let tx = begin_write(&self.conn)?;
        for c in commits {
            tx.execute(
                "INSERT OR IGNORE INTO task_commits (id, task_id, hash, subject, author, branch, committed_at, files)
                 VALUES ((SELECT id FROM novo_id_task_commits), ?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![task_id, c.hash, c.subject, c.author, non_empty(branch), c.date, c.files.join("\n")],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn task_commits(&self, task_id: i64) -> Result<Vec<super::git::GitCommit>, BrainError> {
        let mut st = self.conn.prepare_cached(
            "SELECT hash, author, committed_at, subject, files FROM task_commits WHERE task_id = ?1 ORDER BY id",
        )?;
        let rows = st
            .query_map([task_id], |r| {
                let files: String = r.get(4)?;
                Ok(super::git::GitCommit {
                    hash: r.get(0)?,
                    author: r.get(1)?,
                    date: r.get(2)?,
                    subject: r.get(3)?,
                    files: files.lines().map(String::from).collect(),
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// A tarefa em andamento de um agente, se houver.
    pub fn running_task_of(&self, agent: &str) -> Result<Option<Task>, BrainError> {
        let id: Option<i64> = self
            .conn
            .query_row("SELECT id FROM tasks WHERE agent = ?1 AND outcome = 'RUNNING' AND id > (SELECT slot * 1000000 FROM sync_local) AND id < (SELECT (slot + 1) * 1000000 FROM sync_local) ORDER BY id DESC LIMIT 1", [agent.trim()], |r| r.get(0))
            .optional()?;
        match id {
            Some(id) => self.task(id),
            None => Ok(None),
        }
    }

    /// Guarda o relatório de conclusão e o resultado da conferência. Um por
    /// tarefa: um segundo relatório é recusado, para não reescrever o que o
    /// harness já conferiu.
    pub fn save_task_report(&self, task_id: i64, report: &str, checks: &str) -> Result<(), BrainError> {
        let tx = begin_write(&self.conn)?;
        let n = tx.execute("INSERT OR IGNORE INTO task_reports (task_id, report, checks) VALUES (?1, ?2, ?3)", params![task_id, report, checks])?;
        if n == 0 {
            return Err(BrainError::msg("Esta tarefa já tem um relatório de conclusão"));
        }
        tx.commit()?;
        Ok(())
    }

    pub fn task_report(&self, task_id: i64) -> Result<Option<(String, String)>, BrainError> {
        Ok(self
            .conn
            .query_row("SELECT report, checks FROM task_reports WHERE task_id = ?1", [task_id], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?)
    }

    pub fn task(&self, id: i64) -> Result<Option<Task>, BrainError> {
        Ok(self
            .conn
            .query_row(
                "SELECT id, project, agent, session_id, started_at, finished_at, start_commit, end_commit, outcome
                 FROM tasks WHERE id = ?1",
                [id],
                |r| {
                    Ok(Task {
                        id: r.get(0)?,
                        project: r.get(1)?,
                        agent: r.get(2)?,
                        session_id: r.get(3)?,
                        started_at: r.get(4)?,
                        finished_at: r.get(5)?,
                        start_commit: r.get(6)?,
                        end_commit: r.get(7)?,
                        outcome: r.get(8)?,
                    })
                },
            )
            .optional()?)
    }

    /// Verificações observadas durante uma tarefa, da mais antiga para a mais nova.
    pub fn verifications_of_task(&self, task_id: i64) -> Result<Vec<Verification>, BrainError> {
        let ids: Vec<i64> = self
            .conn
            .prepare_cached("SELECT id FROM verifications WHERE task_id = ?1 ORDER BY id")?
            .query_map([task_id], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        let mut out = Vec::with_capacity(ids.len());
        for id in ids {
            if let Some(v) = self.verification(id)? {
                out.push(v);
            }
        }
        Ok(out)
    }

    /// Liga uma evidência a uma memória e recalcula a confiança dela. A
    /// evidência precisa apontar para algo (arquivo, commit ou verificação) e
    /// dizer o que demonstra. Com `verification_id`, o resultado vem da
    /// execução (PASS sustenta, FAIL contradiz, o resto não conclui) e o commit
    /// testado é herdado dela.
    pub fn add_evidence(&self, e: &NewEvidence) -> Result<i64, BrainError> {
        check_one_of("tipo de evidência", e.kind, EVIDENCE_KINDS)?;
        if let Some(r) = e.result {
            check_one_of("resultado de evidência", r, EVIDENCE_RESULTS)?;
        }
        let description = e.description.trim();
        if description.is_empty() {
            return Err(BrainError::msg("Diga o que a evidência demonstra (campo 'description')"));
        }
        if description.chars().count() > TEXT_MAX {
            return Err(BrainError::msg(format!("'description' passa de {TEXT_MAX} caracteres")));
        }
        let (path, reference, commit) = (non_empty(e.source_path), non_empty(e.source_ref), non_empty(e.commit_hash));
        let free_form = matches!(e.kind, "HUMAN_REVIEW" | "AGENT_REPORT");
        if path.is_none() && commit.is_none() && e.verification_id.is_none() && !free_form {
            return Err(BrainError::msg("A evidência precisa apontar para algo: arquivo, commit ou verificação"));
        }

        let tx = begin_write(&self.conn)?;
        let project: Option<String> = tx
            .query_row("SELECT project FROM memories WHERE id = ?1", [e.memory_id], |r| r.get(0))
            .optional()?;
        let Some(project) = project else {
            return Err(BrainError::msg(format!("Memória #{} não existe", e.memory_id)));
        };

        let (mut result, mut commit, mut verified_at) = (e.result.unwrap_or("SUPPORTS").to_string(), commit.map(String::from), None);
        if let Some(vid) = e.verification_id {
            let v: Option<(String, String, Option<String>, String)> = tx
                .query_row(
                    "SELECT project, status, commit_hash, executed_at FROM verifications WHERE id = ?1",
                    [vid],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                )
                .optional()?;
            let Some((v_project, status, v_commit, executed_at)) = v else {
                return Err(BrainError::msg(format!("Verificação #{vid} não existe")));
            };
            if v_project != project {
                return Err(BrainError::msg(format!(
                    "A verificação #{vid} é do projeto '{v_project}', e a memória é de '{project}'"
                )));
            }
            let derived = match status.as_str() {
                "PASS" => "SUPPORTS",
                "FAIL" => "CONTRADICTS",
                _ => "INCONCLUSIVE",
            };
            if e.result.is_some_and(|r| r != derived) {
                return Err(BrainError::msg(format!(
                    "Resultado '{}' contradiz a verificação #{vid}, que terminou em {status}",
                    e.result.unwrap_or_default()
                )));
            }
            result = derived.to_string();
            commit = commit.or(v_commit);
            verified_at = Some(executed_at);
        } else if e.kind == "HUMAN_REVIEW" {
            verified_at = tx.query_row("SELECT datetime('now')", [], |r| r.get::<_, String>(0)).ok();
        }

        tx.execute(
            "INSERT INTO evidences (id, memory_id, type, source_path, source_ref, commit_hash, verification_id,
                                    description, result, verified_at)
             VALUES ((SELECT id FROM novo_id_evidences), ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![e.memory_id, e.kind, path, reference, commit, e.verification_id, description, result, verified_at],
        )?;
        let id = tx.last_insert_rowid();
        refresh_trust(&tx, e.memory_id)?;
        tx.commit()?;
        Ok(id)
    }

    /// As memórias que um agente escreveu e ainda valem: (id, título, texto, status).
    pub fn memories_of(&self, agente: &str) -> Result<Vec<(i64, String, String, String)>, BrainError> {
        let mut st = self.conn.prepare_cached(
            "SELECT id, title, content, status FROM memories WHERE agent = ?1 AND status NOT IN (?2, ?3) ORDER BY updated_at DESC, id DESC",
        )?;
        let l = st
            .query_map([agente, STATUS_SUPERSEDED, STATUS_INVALIDATED], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
            .collect::<Result<_, _>>()?;
        Ok(l)
    }

    /// Altera o texto ou a prioridade de uma memória. `updated_at` só muda se
    /// o conteúdo mudou (título, resumo ou texto); prioridade é metadado.
    /// Trocar o conteúdo sem informar resumo refaz o resumo a partir do novo texto.
    pub fn edit(&self, id: i64, e: &MemoryEdit) -> Result<(), BrainError> {
        if let Some(p) = e.priority {
            check_priority(p)?;
        }
        for (campo, v) in [("title", e.title), ("content", e.content)] {
            if v.is_some_and(|v| v.trim().is_empty()) {
                return Err(BrainError::msg(format!("O campo '{campo}' não pode ser vazio")));
            }
        }
        let semantic = e.title.is_some() || e.summary.is_some() || e.content.is_some();
        // Texto novo sem resumo novo: o resumo antigo ficaria contando a versão velha,
        // então ele é refeito a partir do conteúdo (como no `save`).
        let summary = e.summary.map(|s| s.trim().to_string()).or_else(|| e.content.map(summary_of));
        let tx = begin_write(&self.conn)?;
        let n = tx.execute(
            "UPDATE memories SET
                title    = COALESCE(?2, title),
                summary  = COALESCE(?3, summary),
                content  = COALESCE(?4, content),
                priority = COALESCE(?5, priority),
                updated_at = CASE WHEN ?6 THEN datetime('now') ELSE updated_at END
             WHERE id = ?1",
            params![
                id,
                e.title.map(str::trim),
                summary,
                e.content,
                e.priority,
                semantic
            ],
        )?;
        if n == 0 {
            return Err(BrainError::msg(format!("Memória #{id} não existe")));
        }
        tx.commit()?;
        Ok(())
    }

    pub(super) fn log_status_change(&self, id: i64, to: &str, reason: &str, task_id: Option<i64>) -> Result<(), BrainError> {
        let tx = begin_write(&self.conn)?;
        let from: String = tx.query_row("SELECT status FROM memories WHERE id = ?1", [id], |r| r.get(0))?;
        if from != to {
            tx.execute("UPDATE memories SET status = ?2 WHERE id = ?1", params![id, to])?;
            tx.execute(
                "INSERT INTO memory_status_events (id, memory_id, from_status, to_status, reason, task_id) VALUES ((SELECT id FROM novo_id_memory_status_events), ?1, ?2, ?3, ?4, ?5)",
                params![id, from, to, reason, task_id],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn status_history(&self, id: i64) -> Result<Vec<(String, String, String)>, BrainError> {
        let mut st = self.conn.prepare_cached("SELECT from_status, to_status, reason FROM memory_status_events WHERE memory_id = ?1 ORDER BY id")?;
        let rows = st.query_map([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// Fase 5. Ao fim de uma tarefa:
    /// 1. memórias `ACTIVE` do projeto, anteriores à tarefa, cuja evidência aponta
    ///    para um arquivo que mudou viram `NEEDS_VERIFICATION` (o arquivo mudar não
    ///    prova que a memória ficou falsa, só que a evidência pode estar velha);
    /// 2. se o mesmo comando de teste que sustentava uma memória marcada rodou
    ///    nesta tarefa, o resultado decide: passou, volta a `ACTIVE`; falhou, vai
    ///    a `DISPUTED`, com a nova execução ligada como evidência.
    /// Memória escrita durante a tarefa nunca é marcada: foi escrita já vendo o código novo.
    /// Nada é apagado, e cada mudança de status fica em `memory_status_events`.
    pub fn revalidate_task(&self, task_id: i64, changed_files: &[String]) -> Result<Revalidation, BrainError> {
        let (project, started_at): (String, String) = self
            .conn
            .query_row("SELECT project, started_at FROM tasks WHERE id = ?1", [task_id], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?
            .ok_or_else(|| BrainError::msg(format!("Tarefa #{task_id} não existe")))?;
        let mut out = Revalidation::default();

        if !changed_files.is_empty() {
            let rows: Vec<(i64, String)> = self
                .conn
                .prepare_cached(
                    "SELECT DISTINCT m.id, e.source_path FROM memories m JOIN evidences e ON e.memory_id = m.id
                     WHERE m.project = ?1 AND m.status = 'ACTIVE' AND m.created_at < ?2
                       -- Relatório e ferramenta conferem os próprios ponteiros ao serem lidos (`entregas`).
                       AND m.scope NOT IN ('entrega', 'ferramenta')
                       AND e.source_path IS NOT NULL AND e.result = 'SUPPORTS' ORDER BY m.id",
                )?
                .query_map(params![project, started_at], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<Result<_, _>>()?;
            for (id, path) in rows {
                if out.flagged.contains(&id) {
                    continue;
                }
                if let Some(f) = changed_files.iter().find(|f| same_file(&path, f)) {
                    self.log_status_change(id, "NEEDS_VERIFICATION", &format!("'{f}' mudou na tarefa #{task_id}"), Some(task_id))?;
                    out.flagged.push(id);
                }
            }
        }

        for v in self.verifications_of_task(task_id)? {
            if !matches!(v.kind.as_str(), "UNIT" | "INTEGRATION" | "E2E") || !matches!(v.status.as_str(), "PASS" | "FAIL") {
                continue;
            }
            let ids: Vec<i64> = self
                .conn
                .prepare_cached(
                    "SELECT DISTINCT m.id FROM memories m
                     JOIN evidences e ON e.memory_id = m.id
                     JOIN verifications old ON old.id = e.verification_id
                     WHERE m.project = ?1 AND m.status = 'NEEDS_VERIFICATION' AND old.command = ?2 AND old.id <> ?3
                       AND NOT EXISTS (SELECT 1 FROM evidences x WHERE x.memory_id = m.id AND x.verification_id = ?3)
                     ORDER BY m.id",
                )?
                .query_map(params![project, v.command, v.id], |r| r.get(0))?
                .collect::<Result<_, _>>()?;
            for id in ids {
                self.add_evidence(&NewEvidence {
                    memory_id: id,
                    kind: if v.kind == "UNIT" { "UNIT_TEST" } else if v.kind == "INTEGRATION" { "INTEGRATION_TEST" } else { "E2E_TEST" },
                    source_path: None,
                    source_ref: None,
                    commit_hash: None,
                    verification_id: Some(v.id),
                    description: &format!("Reexecução observada de `{}` na tarefa #{task_id}", v.command),
                    result: None,
                })?;
                if v.status == "PASS" {
                    self.log_status_change(id, "ACTIVE", &format!("`{}` passou de novo na tarefa #{task_id}", v.command), Some(task_id))?;
                    out.revalidated.push(id);
                } else {
                    self.log_status_change(id, "DISPUTED", &format!("`{}` falhou na tarefa #{task_id}", v.command), Some(task_id))?;
                    out.disputed.push(id);
                }
            }
        }
        // Uma memória marcada e já revalidada na mesma chamada não conta como pendente.
        out.flagged.retain(|id| !out.revalidated.contains(id) && !out.disputed.contains(id));
        Ok(out)
    }

    /// A fila de revisão: memórias que pedem uma pessoa. `DISPUTED` primeiro
    /// (há evidência contra), depois `NEEDS_VERIFICATION` das mais importantes
    /// e mais antigas para as mais novas.
    pub fn review_queue(&self, project: Option<&str>) -> Result<Vec<ReviewItem>, BrainError> {
        let rows: Vec<(i64, String, String, String, String, String, String, i64, Option<f64>)> = self
            .conn
            .prepare_cached(
                "SELECT id, project, type, title, summary, content, status, priority, confidence
                 FROM memories
                 WHERE status IN ('NEEDS_VERIFICATION', 'DISPUTED') AND (?1 IS NULL OR project = ?1)
                 ORDER BY CASE status WHEN 'DISPUTED' THEN 0 ELSE 1 END, priority DESC, id",
            )?
            .query_map([project], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?))
            })?
            .collect::<Result<_, _>>()?;
        let mut out = Vec::with_capacity(rows.len());
        for (id, project, kind, title, summary, content, status, priority, confidence) in rows {
            let last: Option<(String, String)> = self
                .conn
                .query_row(
                    "SELECT reason, created_at FROM memory_status_events WHERE memory_id = ?1 AND to_status = ?2 ORDER BY id DESC LIMIT 1",
                    params![id, status],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            out.push(ReviewItem {
                id,
                project,
                kind,
                title,
                summary,
                content,
                status,
                priority,
                confidence,
                reason: last.as_ref().map(|l| l.0.clone()),
                flagged_at: last.map(|l| l.1),
                evidence: self.evidence_of(id)?,
            });
        }
        Ok(out)
    }

    /// Decisão de uma pessoa sobre uma memória da fila. `CONFIRM`: continua
    /// valendo, vira `ACTIVE` com uma evidência `HUMAN_REVIEW` que sustenta.
    /// `INVALIDATE`: não vale mais, vira `INVALIDATED` com uma `HUMAN_REVIEW`
    /// que contradiz (continua legível por id, mas sai das buscas). O texto não muda.
    pub fn review_memory(&self, id: i64, decision: &str, note: Option<&str>) -> Result<(), BrainError> {
        check_one_of("Decisão", decision, &["CONFIRM", "INVALIDATE"])?;
        let status: String = self
            .conn
            .query_row("SELECT status FROM memories WHERE id = ?1", [id], |r| r.get(0))
            .optional()?
            .ok_or_else(|| BrainError::msg(format!("Memória #{id} não existe")))?;
        if status != "NEEDS_VERIFICATION" && status != "DISPUTED" {
            return Err(BrainError::msg(format!("A memória #{id} está {status} e não está na fila de revisão")));
        }
        let note = non_empty(note);
        let (to, result, default_note) = if decision == "CONFIRM" {
            ("ACTIVE", "SUPPORTS", "Uma pessoa revisou e a memória continua valendo")
        } else {
            ("INVALIDATED", "CONTRADICTS", "Uma pessoa revisou e a memória não vale mais")
        };
        self.add_evidence(&NewEvidence {
            memory_id: id,
            kind: "HUMAN_REVIEW",
            source_path: None,
            source_ref: None,
            commit_hash: None,
            verification_id: None,
            description: note.unwrap_or(default_note),
            result: Some(result),
        })?;
        self.log_status_change(id, to, &format!("Revisão humana: {}", note.unwrap_or(default_note)), None)
    }

    /// Muda o status. Não mexe em `updated_at`: o texto continua o mesmo.
    pub fn set_status(&self, id: i64, status: &str) -> Result<(), BrainError> {
        if !STATUSES.contains(&status) {
            return Err(BrainError::msg(format!("Status '{status}' inválido. Use: {}", STATUSES.join(", "))));
        }
        let tx = begin_write(&self.conn)?;
        let n = tx.execute("UPDATE memories SET status = ?2 WHERE id = ?1", params![id, status])?;
        if n == 0 {
            return Err(BrainError::msg(format!("Memória #{id} não existe")));
        }
        tx.commit()?;
        Ok(())
    }

    /// Registra que estas memórias foram recuperadas agora (busca ou leitura).
    /// Só metadados de acesso: `updated_at` e o índice de busca não são tocados.
    /// É feito numa instrução só e nunca derruba a chamada que o originou.
    /// Registra o feedback de um agente sobre uma memória e atualiza os
    /// contadores de uso. Não muda `updated_at` nem o status: uma opinião
    /// isolada não invalida uma memória (isso é a revalidação, Fase 5).
    pub fn add_feedback(&self, memory_id: i64, kind: &str, agent: Option<&str>, note: Option<&str>) -> Result<(), BrainError> {
        check_one_of("Feedback", kind, FEEDBACK_KINDS)?;
        let tx = begin_write(&self.conn)?;
        let task: Option<i64> = match non_empty(agent) {
            Some(a) => tx
                .query_row("SELECT id FROM tasks WHERE agent = ?1 AND outcome = 'RUNNING' AND id > (SELECT slot * 1000000 FROM sync_local) AND id < (SELECT (slot + 1) * 1000000 FROM sync_local) ORDER BY id DESC LIMIT 1", [a], |r| r.get(0))
                .optional()?,
            None => None,
        };
        if tx.query_row("SELECT 1 FROM memories WHERE id = ?1", [memory_id], |_| Ok(())).optional()?.is_none() {
            return Err(BrainError::msg(format!("A memória #{memory_id} não existe")));
        }
        tx.execute(
            "INSERT INTO memory_feedback (id, memory_id, type, agent, task_id, note) VALUES ((SELECT id FROM novo_id_memory_feedback), ?1, ?2, ?3, ?4, ?5)",
            params![memory_id, kind, non_empty(agent), task, non_empty(note)],
        )?;
        let column = if kind == "USEFUL" { "successful_use_count" } else { "rejected_count" };
        tx.execute(
            &format!("UPDATE memories SET use_count = use_count + 1, last_used_at = datetime('now'), {column} = {column} + 1 WHERE id = ?1"),
            [memory_id],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Liga duas memórias. `SUPERSEDES` não é criada aqui: trocar de versão
    /// muda o status da antiga, e isso só acontece por `save` com `supersedes`.
    /// `CONTRADICTS` também não muda status: contradição pede revalidação, não veredito.
    pub fn add_relation(&self, from: i64, to: i64, kind: &str, agent: Option<&str>, note: Option<&str>) -> Result<(), BrainError> {
        check_one_of("Relação", kind, RELATION_KINDS)?;
        if kind == "SUPERSEDES" {
            return Err(BrainError::msg("Para substituir uma memória, salve a nova com 'supersedes'"));
        }
        if from == to {
            return Err(BrainError::msg("Uma memória não se relaciona consigo mesma"));
        }
        let tx = begin_write(&self.conn)?;
        for id in [from, to] {
            if tx.query_row("SELECT 1 FROM memories WHERE id = ?1", [id], |_| Ok(())).optional()?.is_none() {
                return Err(BrainError::msg(format!("A memória #{id} não existe")));
            }
        }
        tx.execute(
            "INSERT OR IGNORE INTO memory_relations (id, from_id, to_id, type, agent, note) VALUES ((SELECT id FROM novo_id_memory_relations), ?1, ?2, ?3, ?4, ?5)",
            params![from, to, kind, non_empty(agent), non_empty(note)],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Relações de uma memória, nos dois sentidos, sem as de memórias já invalidadas.
    pub fn relations_of(&self, id: i64) -> Result<Vec<Relation>, BrainError> {
        let mut st = self.conn.prepare_cached(
            "SELECT r.from_id, r.to_id, r.type, m.title
             FROM memory_relations r
             JOIN memories m ON m.id = CASE WHEN r.from_id = ?1 THEN r.to_id ELSE r.from_id END
             WHERE (r.from_id = ?1 OR r.to_id = ?1) AND m.status <> 'INVALIDATED'
             ORDER BY r.id",
        )?;
        let rows = st
            .query_map([id], |r| Ok(Relation { from: r.get(0)?, to: r.get(1)?, kind: r.get(2)?, other_title: r.get(3)? }))?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn touch_access(&self, ids: &[i64]) {
        if ids.is_empty() {
            return;
        }
        let marks = vec!["?"; ids.len()].join(",");
        let sql = format!(
            "UPDATE memories SET last_accessed_at = datetime('now'), access_count = access_count + 1
             WHERE id IN ({marks})"
        );
        let _ = self.conn.execute(&sql, rusqlite::params_from_iter(ids));
    }

    /// Monta o grafo das memórias: cada memória é um nó, ligada ao projeto, ao
    /// escopo de feature, a cada arquivo citado nas evidências e, quando foi
    /// trocada, à memória que a substituiu. Projeto, escopo e arquivo viram nós
    /// compartilhados, e é neles que memórias diferentes se encontram.
    #[cfg(test)]
    pub fn graph(&self) -> Result<Graph, BrainError> {
        self.graph_of(None)
    }

    /// A parte do grafo que a tela pediu. O custo segue o que aparece, não o total guardado.
    pub fn graph_view(&self, q: &GraphQuery) -> Result<GraphView, BrainError> {
        const FILTER: &str = "(?1 IS NULL OR project = ?1) AND (?2 IS NULL OR agent = ?2) AND (?3 = 0 OR status != 'SUPERSEDED')";
        let filter = params![q.project, q.agent, q.hide_superseded];
        let names = |column: &str| -> Result<Vec<String>, BrainError> {
            Ok(self
                .conn
                .prepare(&format!("SELECT {column} FROM memories WHERE {column} IS NOT NULL GROUP BY 1 ORDER BY COUNT(*) DESC, 1"))?
                .query_map([], |r| r.get(0))?
                .collect::<Result<_, _>>()?)
        };
        let types: Vec<(String, i64)> = self
            .conn
            .prepare(&format!("SELECT type, COUNT(*) FROM memories WHERE {FILTER} GROUP BY type"))?
            .query_map(filter, |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?;
        let total: i64 = types.iter().map(|(_, n)| n).sum();
        let whole = total <= GRAPH_WHOLE;

        let (mode, ids) = if let Some(focus) = q.focus.filter(|_| !(q.focus_if_large && whole)) {
            ("local", Some(self.graph_around(focus)?))
        } else if whole && q.project.is_none() && q.agent.is_none() && !q.hide_superseded {
            ("all", None)
        } else if !whole && q.project.is_none() && q.agent.is_none() {
            ("overview", None)
        } else {
            let limit = if whole { GRAPH_WHOLE } else { q.limit.unwrap_or(300).clamp(1, 900) };
            let ids = self
                .conn
                .prepare(&format!(
                    "SELECT id FROM memories WHERE {FILTER}
                     ORDER BY status IN ('SUPERSEDED', 'INVALIDATED'), priority DESC, updated_at DESC, id DESC LIMIT ?4"
                ))?
                .query_map(params![q.project, q.agent, q.hide_superseded, limit], |r| r.get(0))?
                .collect::<Result<Vec<i64>, _>>()?;
            (if whole { "all" } else { "part" }, Some(ids))
        };
        let graph = if mode == "overview" { self.graph_overview(q.hide_superseded)? } else { self.graph_of(ids.as_deref())? };
        Ok(GraphView {
            mode,
            total,
            shown: graph.nodes.iter().filter(|n| n.category == "memory").count() as i64,
            types,
            projects: names("project")?,
            agents: names("agent")?,
            graph,
        })
    }

    /// A nota e as ligadas a ela: por substituição ou por citarem o mesmo arquivo.
    fn graph_around(&self, id: i64) -> Result<Vec<i64>, BrainError> {
        let mut ids: Vec<i64> = self
            .conn
            .prepare(
                "SELECT id FROM memories WHERE id != ?1 AND (
                     superseded_by = ?1
                     OR id = (SELECT superseded_by FROM memories WHERE id = ?1)
                     OR id IN (SELECT o.memory_id FROM evidences o JOIN evidences e ON e.source_path = o.source_path WHERE e.memory_id = ?1))
                 ORDER BY status IN ('SUPERSEDED', 'INVALIDATED'), priority DESC, updated_at DESC, id DESC LIMIT ?2",
            )?
            .query_map([id, GRAPH_AROUND], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        ids.push(id);
        Ok(ids)
    }

    /// Só os centros. `degree` é o número de notas de cada um, e há ligação entre
    /// dois centros que têm notas em comum.
    fn graph_overview(&self, hide_superseded: bool) -> Result<Graph, BrainError> {
        let visible = "(?1 = 0 OR status != 'SUPERSEDED')";
        let mut nodes: Vec<GraphNode> = Vec::new();
        for (category, extra, limit) in [("project", "1", i64::MAX), ("agent", "agent IS NOT NULL", i64::MAX), ("scope", "scope != 'general'", GRAPH_SCOPES)] {
            let mut st = self.conn.prepare(&format!(
                "SELECT {category}, COUNT(*) FROM memories WHERE {visible} AND {extra} GROUP BY 1 ORDER BY 2 DESC, 1 LIMIT ?2"
            ))?;
            for r in st.query_map(params![hide_superseded, limit], |r| Ok((r.get::<_, String>(0)?, r.get::<_, u32>(1)?)))? {
                let (label, degree) = r?;
                nodes.push(GraphNode { id: format!("{category}:{label}"), category: category.into(), label, kind: None, status: None, degree });
            }
        }
        let known: std::collections::HashSet<&str> = nodes.iter().map(|n| n.id.as_str()).collect();
        let mut edges: Vec<GraphEdge> = Vec::new();
        for (kind, extra) in [("agent", "agent IS NOT NULL"), ("scope", "scope != 'general'")] {
            let mut st = self.conn.prepare(&format!("SELECT DISTINCT {kind}, project FROM memories WHERE {visible} AND {extra} ORDER BY 1, 2"))?;
            for r in st.query_map([hide_superseded], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
                let (other, project) = r?;
                let from = format!("{kind}:{other}");
                if known.contains(from.as_str()) {
                    edges.push(GraphEdge { from, to: format!("project:{project}"), kind: "project".into() });
                }
            }
        }
        Ok(Graph { nodes, edges })
    }

    /// Resumo em números: notas ativas, por tipo e projeto, e as criadas por dia (hora local) em 26 semanas.
    pub fn overview(&self) -> Result<Overview, BrainError> {
        let pares = |sql: &str| -> Result<Vec<(String, i64)>, BrainError> {
            Ok(self.conn.prepare(sql)?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?)
        };
        let (active, pending, last_update) = self.conn.query_row(
            "SELECT COUNT(*) FILTER (WHERE status = 'ACTIVE'),
                    COUNT(*) FILTER (WHERE status IN ('NEEDS_VERIFICATION', 'DISPUTED')),
                    MAX(updated_at) FROM memories",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        Ok(Overview {
            active,
            pending,
            last_update,
            types: pares("SELECT type, COUNT(*) FROM memories WHERE status = 'ACTIVE' GROUP BY 1 ORDER BY 2 DESC, 1")?,
            projects: pares("SELECT project, COUNT(*) FROM memories WHERE status = 'ACTIVE' GROUP BY 1 ORDER BY 2 DESC, 1")?,
            days: pares(
                "SELECT date(created_at, 'localtime'), COUNT(*) FROM memories
                 WHERE created_at >= datetime('now', '-183 days') GROUP BY 1 ORDER BY 1",
            )?,
        })
    }

    /// Id e título das notas que valem, das mais novas para as mais antigas: o que a pesquisa precisa.
    pub fn titles(&self) -> Result<Vec<(i64, String)>, BrainError> {
        Ok(self
            .conn
            .prepare("SELECT id, title FROM memories WHERE status NOT IN ('SUPERSEDED', 'INVALIDATED') ORDER BY id DESC")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?)
    }

    /// Grafo das notas de `ids`, ou de todas.
    fn graph_of(&self, ids: Option<&[i64]>) -> Result<Graph, BrainError> {
        use std::collections::HashMap;

        let ids = ids.map(|l| format!("[{}]", l.iter().map(i64::to_string).collect::<Vec<_>>().join(",")));
        let mut stmt = self.conn.prepare(
            "SELECT id, project, scope, type, title, status, superseded_by, agent
             FROM memories WHERE ?1 IS NULL OR id IN (SELECT value FROM json_each(?1)) ORDER BY id",
        )?;
        let rows = stmt.query_map([&ids], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, String>(5)?,
                r.get::<_, Option<i64>>(6)?,
                r.get::<_, Option<String>>(7)?,
            ))
        })?;
        // Arquivos citados por memória: vêm das evidências.
        let mut sources_of: HashMap<i64, Vec<String>> = HashMap::new();
        {
            let mut st = self.conn.prepare(
                "SELECT DISTINCT memory_id, source_path FROM evidences
                 WHERE source_path IS NOT NULL AND (?1 IS NULL OR memory_id IN (SELECT value FROM json_each(?1))) ORDER BY id",
            )?;
            for r in st.query_map([&ids], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))? {
                let (m, p) = r?;
                sources_of.entry(m).or_default().push(p);
            }
        }

        let mut nodes: Vec<GraphNode> = Vec::new();
        let mut index: HashMap<String, usize> = HashMap::new();
        let mut edges: Vec<GraphEdge> = Vec::new();

        fn ensure(
            nodes: &mut Vec<GraphNode>,
            index: &mut HashMap<String, usize>,
            id: String,
            category: &str,
            label: &str,
        ) {
            if !index.contains_key(&id) {
                index.insert(id.clone(), nodes.len());
                nodes.push(GraphNode {
                    id,
                    category: category.into(),
                    label: label.into(),
                    kind: None,
                    status: None,
                    degree: 0,
                });
            }
        }

        for row in rows {
            let (id, project, scope, kind, title, status, superseded_by, agent) = row?;
            let memory = format!("memory:{id}");
            ensure(&mut nodes, &mut index, memory.clone(), "memory", &title);
            let i = index[&memory];
            nodes[i].kind = Some(kind);
            nodes[i].status = Some(status);

            let proj = format!("project:{project}");
            ensure(&mut nodes, &mut index, proj.clone(), "project", &project);
            edges.push(GraphEdge { from: memory.clone(), to: proj, kind: "project".into() });

            if let Some(agent) = agent {
                let ag = format!("agent:{agent}");
                ensure(&mut nodes, &mut index, ag.clone(), "agent", &agent);
                edges.push(GraphEdge { from: memory.clone(), to: ag, kind: "agent".into() });
            }

            if scope != "general" {
                let sc = format!("scope:{scope}");
                ensure(&mut nodes, &mut index, sc.clone(), "scope", &scope);
                edges.push(GraphEdge { from: memory.clone(), to: sc, kind: "scope".into() });
            }

            for source in sources_of.get(&id).map(Vec::as_slice).unwrap_or_default() {
                let s = format!("source:{source}");
                ensure(&mut nodes, &mut index, s.clone(), "source", source);
                edges.push(GraphEdge { from: memory.clone(), to: s, kind: "source".into() });
            }

            if let Some(new) = superseded_by {
                edges.push(GraphEdge { from: memory, to: format!("memory:{new}"), kind: "supersedes".into() });
            }
        }

        // Aresta para memória inexistente (banco editado à mão) não vira nó fantasma.
        edges.retain(|a| index.contains_key(&a.from) && index.contains_key(&a.to));
        for a in &edges {
            nodes[index[&a.from]].degree += 1;
            nodes[index[&a.to]].degree += 1;
        }
        Ok(Graph { nodes, edges })
    }

    /// Reconstrói o índice de busca a partir das memórias. É o conserto para o
    /// risco clássico do FTS5 de conteúdo externo: índice fora de sincronia
    /// com a tabela (por exemplo, depois de editar o banco à mão).
    pub fn reindex(&self) -> Result<i64, BrainError> {
        let tx = begin_write(&self.conn)?;
        tx.execute("INSERT INTO memories_fts(memories_fts) VALUES ('rebuild')", [])?;
        let n = tx.query_row("SELECT COUNT(*) FROM memories", [], |r| r.get(0))?;
        tx.commit()?;
        Ok(n)
    }

    // -----------------------------------------------------------------
    // Métricas
    // -----------------------------------------------------------------

    /// Registra uma chamada com o tamanho estimado da resposta (~4
    /// caracteres por token). Falha de métrica nunca derruba a chamada.
    pub fn record(&self, tool: &str, response: &str, ids: &[i64]) {
        let tokens = (response.chars().count() / 4) as i64;
        let ids = if ids.is_empty() {
            String::new()
        } else {
            let list: Vec<String> = ids.iter().map(i64::to_string).collect();
            format!(",{},", list.join(","))
        };
        let _ = self.conn.execute(
            "INSERT INTO metrics (tool, response_tokens, ids) VALUES (?1, ?2, ?3)",
            params![tool, tokens, ids],
        );
    }

    pub fn stats(&self) -> Result<Stats, BrainError> {
        let mut stmt = self.conn.prepare(
            "SELECT tool, COUNT(*), COALESCE(SUM(response_tokens), 0)
             FROM metrics GROUP BY tool ORDER BY tool",
        )?;
        let calls = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<Result<Vec<_>, _>>()?;

        // Uma busca "foi útil" se, depois dela, a IA abriu (`read`) algum item
        // que ela devolveu.
        let (with_results, with_read): (i64, i64) = self.conn.query_row(
            "SELECT COUNT(*),
                    COALESCE(SUM(EXISTS(
                        SELECT 1 FROM metrics l
                        WHERE l.tool = 'read' AND l.id > m.id
                          AND instr(m.ids, l.ids) > 0)), 0)
             FROM metrics m WHERE m.tool = 'search' AND m.ids != ''",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let without_results: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM metrics WHERE tool = 'search' AND ids = ''",
            [],
            |r| r.get(0),
        )?;

        Ok(Stats {
            calls,
            searches_with_results: with_results,
            searches_followed_by_read: with_read,
            searches_without_results: without_results,
        })
    }
}

// ---------------------------------------------------------------------
// Utilitários
// ---------------------------------------------------------------------

/// Consulta do usuário como termos FTS5. Só alfanuméricos e `. _ -` passam,
/// então não dá para injetar sintaxe de consulta.
///
/// - `"frase entre aspas"` casa as palavras juntas, na ordem;
/// - `chat-send`, `app.config.ts`, `user_id` viram frase (as palavras têm que
///   estar coladas), em vez de duas palavras soltas pela nota;
/// - o resto é palavra com prefixo (`"login"*`).
///
/// A ideia das frases e dos termos compostos vem da sanitização do Hermes
/// Agent (`hermes_state_search.py`, MIT); aqui é reescrita.
pub(super) fn fts_terms(q: &str) -> Vec<String> {
    let mut terms = Vec::new();
    for (i, part) in q.split('"').enumerate() {
        // Partes de índice ímpar estão dentro de um par de aspas. Aspa sem par
        // no fim deixa a última part (par) como texto solto.
        if i % 2 == 1 {
            let words: Vec<&str> = part
                .split(|c: char| !c.is_alphanumeric())
                .filter(|p| !p.is_empty())
                .collect();
            if !words.is_empty() {
                terms.push(format!("\"{}\"", words.join(" ")));
            }
            continue;
        }
        for tok in part.split_whitespace() {
            let clean: String = tok
                .chars()
                .filter(|c| c.is_alphanumeric() || matches!(c, '.' | '_' | '-'))
                .collect();
            let clean = clean.trim_matches(|c| matches!(c, '.' | '_' | '-'));
            if clean.chars().count() < 2 {
                continue;
            }
            terms.push(format!("\"{clean}\"*"));
        }
    }
    terms
}

pub(super) fn non_empty(v: Option<&str>) -> Option<&str> {
    v.map(str::trim).filter(|x| !x.is_empty())
}

fn check_one_of(what: &str, value: &str, allowed: &[&str]) -> Result<(), BrainError> {
    if allowed.contains(&value) {
        Ok(())
    } else {
        Err(BrainError::msg(format!("{what} '{value}' inválido. Use: {}", allowed.join(", "))))
    }
}

fn check_priority(p: i64) -> Result<(), BrainError> {
    if (PRIORITY_MIN..=PRIORITY_MAX).contains(&p) {
        Ok(())
    } else {
        Err(BrainError::msg(format!("Prioridade {p} inválida: use de {PRIORITY_MIN} a {PRIORITY_MAX}")))
    }
}

fn summary_of(content: &str) -> String {
    let line = content.trim().lines().next().unwrap_or("").trim();
    if line.chars().count() <= SUMMARY_MAX {
        return line.to_string();
    }
    let cut: String = line.chars().take(SUMMARY_MAX).collect();
    format!("{cut}…")
}

// ---------------------------------------------------------------------
// Agentes
// ---------------------------------------------------------------------

pub const ENGINES: &[&str] = &["claude-code", "codex", "gemini"];
pub const SHAPES: &[&str] = &["circulo", "gota", "triangulo", "quadrado", "blob"];

/// Um agente do app: quem aparece na barra lateral e conversa com você.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Agent {
    pub id: String,
    pub name: String,
    pub project: String,
    pub engine: String,
    pub shape: String,
    pub color: String,
    pub folder: Option<String>,
    pub repo_url: Option<String>,
    pub instructions: String,
    pub auto_mode: bool,
    pub pinned: bool,
    pub created_at: String,
    /// Skills que ele carrega. `None`: todas as instaladas.
    pub skills: Option<Vec<String>>,
    /// Só nos times: quem o compõe, com o orquestrador primeiro.
    pub team: Option<Vec<super::time::Membro>>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct NewAgent {
    pub name: String,
    pub project: String,
    pub engine: String,
    pub shape: Option<String>,
    pub color: Option<String>,
    pub folder: Option<String>,
    pub repo_url: Option<String>,
    pub instructions: String,
    pub auto_mode: bool,
    pub pinned: bool,
    pub skills: Option<Vec<String>>,
    pub team: Option<Vec<super::time::Membro>>,
}

/// "Revisor de Código" vira "revisor-de-codigo".
pub(crate) fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.to_lowercase().chars() {
        let c = match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            c => c,
        };
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    out.trim_end_matches('-').to_string()
}

pub(super) fn is_hex_color(c: &str) -> bool {
    c.len() == 7 && c.starts_with('#') && c[1..].chars().all(|x| x.is_ascii_hexdigit())
}

/// O endereço vai para a nuvem: entra no banco validado e sem usuário nem senha.
fn limpar_repo(url: Option<&str>) -> Result<Option<String>, BrainError> {
    non_empty(url).map(super::repositorio::limpar_url).transpose().map_err(BrainError::msg)
}

const AGENT_COLS: &str = "id, name, project, engine, shape, color, folder, instructions, auto_mode, pinned, created_at, repo_url, skills, team";
const MAX_SKILLS: usize = 100;

/// A lista como o banco guarda: JSON, sem repetição. Cada nome vira pasta depois.
fn skills_json(skills: Option<&[String]>) -> Result<Option<String>, BrainError> {
    let Some(l) = skills else { return Ok(None) };
    let mut unicas: Vec<&str> = vec![];
    for s in l {
        if s.is_empty() || s.len() > 64 || !s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') {
            return Err(BrainError::msg(format!("Skill '{s}' inválida")));
        }
        if !unicas.contains(&s.as_str()) {
            unicas.push(s);
        }
    }
    if unicas.len() > MAX_SKILLS {
        return Err(BrainError::msg(format!("Um agente leva até {MAX_SKILLS} skills")));
    }
    Ok(Some(serde_json::json!(unicas).to_string()))
}

fn agent_from_row(r: &rusqlite::Row) -> rusqlite::Result<Agent> {
    Ok(Agent {
        id: r.get(0)?,
        name: r.get(1)?,
        project: r.get(2)?,
        engine: r.get(3)?,
        shape: r.get(4)?,
        color: r.get(5)?,
        folder: r.get(6)?,
        instructions: r.get(7)?,
        auto_mode: r.get::<_, i64>(8)? == 1,
        pinned: r.get::<_, i64>(9)? == 1,
        created_at: r.get(10)?,
        repo_url: r.get(11)?,
        skills: r.get::<_, Option<String>>(12)?.and_then(|t| serde_json::from_str(&t).ok()),
        // Veio de outro PC: um time que este não entende vira agente comum.
        team: r.get::<_, Option<String>>(13)?.and_then(|t| serde_json::from_str(&t).ok()).filter(|t: &Vec<_>| super::time::validar(t).is_ok()).map(super::time::completar),
    })
}

impl Brain {
    /// Agentes ativos: fixados primeiro, depois por ordem de criação.
    pub fn list_agents(&self) -> Result<Vec<Agent>, BrainError> {
        let mut st = self.conn.prepare(&format!(
            "SELECT {AGENT_COLS} FROM agents WHERE archived_at IS NULL ORDER BY pinned DESC, created_at, name"
        ))?;
        let rows = st.query_map([], agent_from_row)?.collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn create_agent(&self, n: &NewAgent) -> Result<Agent, BrainError> {
        let name = n.name.trim();
        let project = n.project.trim();
        if name.is_empty() || project.is_empty() {
            return Err(BrainError::msg("Agente precisa de nome e projeto"));
        }
        check_one_of("Motor", &n.engine, ENGINES)?;
        let shape = n.shape.as_deref().unwrap_or("circulo");
        check_one_of("Forma", shape, SHAPES)?;
        let color = n.color.as_deref().unwrap_or("#8e8e93");
        if !is_hex_color(color) {
            return Err(BrainError::msg(format!("Cor '{color}' inválida. Use o formato #rrggbb")));
        }
        let repo_url = limpar_repo(n.repo_url.as_deref())?;
        let skills = skills_json(n.skills.as_deref())?;
        let team = match &n.team {
            Some(t) => {
                super::time::validar(t)?;
                Some(serde_json::json!(t).to_string())
            }
            None => None,
        };
        let base = slug(name);
        if base.is_empty() {
            return Err(BrainError::msg("O nome do agente precisa ter letras ou números"));
        }
        let tx = begin_write(&self.conn)?;
        // Ids de agentes arquivados também contam: memórias antigas ainda apontam para eles.
        let mut id = base.clone();
        let mut i = 2;
        while tx.query_row("SELECT 1 FROM agents WHERE id = ?1", [&id], |_| Ok(())).optional()?.is_some() {
            id = format!("{base}-{i}");
            i += 1;
        }
        tx.execute(
            "INSERT INTO agents (id, name, project, engine, shape, color, folder, instructions, auto_mode, pinned, repo_url, skills, team)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
            params![id, name, project, n.engine, shape, color, non_empty(n.folder.as_deref()), n.instructions.trim(), n.auto_mode, n.pinned, repo_url, skills, team],
        )?;
        let agent = tx.query_row(&format!("SELECT {AGENT_COLS} FROM agents WHERE id = ?1"), [&id], agent_from_row)?;
        tx.commit()?;
        Ok(agent)
    }

    /// Troca as skills de um agente. `None`: volta a usar todas as instaladas.
    pub fn set_agent_skills(&self, id: &str, skills: Option<&[String]>) -> Result<(), BrainError> {
        let skills = skills_json(skills)?;
        let tx = begin_write(&self.conn)?;
        let n = tx.execute("UPDATE agents SET skills = ?2 WHERE id = ?1", params![id, skills])?;
        tx.commit()?;
        if n == 0 {
            return Err(BrainError::msg(format!("Agente '{id}' não existe")));
        }
        Ok(())
    }

    /// Troca as instruções de um agente. Num time, elas vão junto do papel de cada membro.
    pub fn set_agent_instructions(&self, id: &str, texto: &str) -> Result<(), BrainError> {
        if self.conn.execute("UPDATE agents SET instructions = ?2 WHERE id = ?1", params![id, texto.trim()])? == 0 {
            return Err(BrainError::msg(format!("Agente '{id}' não existe")));
        }
        Ok(())
    }

    /// Guarda (ou limpa, se vazio) o endereço do repositório de um agente.
    pub fn set_agent_repo(&self, id: &str, url: Option<&str>) -> Result<(), BrainError> {
        let url = limpar_repo(url)?;
        let tx = begin_write(&self.conn)?;
        let n = tx.execute("UPDATE agents SET repo_url = ?2 WHERE id = ?1", params![id, url])?;
        tx.commit()?;
        if n == 0 {
            return Err(BrainError::msg(format!("Agente '{id}' não existe")));
        }
        Ok(())
    }

    /// Como `set_agent_repo`, mas só se o agente ainda não tiver endereço. Devolve se gravou.
    pub fn fill_agent_repo(&self, id: &str, url: &str) -> Result<bool, BrainError> {
        let url = limpar_repo(Some(url))?;
        let tx = begin_write(&self.conn)?;
        let n = tx.execute("UPDATE agents SET repo_url = ?2 WHERE id = ?1 AND trim(coalesce(repo_url, '')) = ''", params![id, url])?;
        tx.commit()?;
        Ok(n > 0)
    }

    /// Esconde o agente da lista sem apagar nada que se ligue a ele.
    pub fn archive_agent(&self, id: &str) -> Result<(), BrainError> {
        let tx = begin_write(&self.conn)?;
        let n = tx.execute(
            "UPDATE agents SET archived_at = datetime('now') WHERE id = ?1 AND archived_at IS NULL",
            [id],
        )?;
        tx.commit()?;
        if n == 0 {
            return Err(BrainError::msg(format!("Agente '{id}' não existe ou já está arquivado")));
        }
        Ok(())
    }

    /// Só quando a tabela nunca teve nenhum agente (nem arquivado): cria `first`.
    /// Devolve se criou.
    pub fn seed_first_agent(&self, first: &NewAgent) -> Result<bool, BrainError> {
        let empty: bool = self.conn.query_row("SELECT NOT EXISTS (SELECT 1 FROM agents)", [], |r| r.get(0))?;
        if empty {
            self.create_agent(first)?;
        }
        Ok(empty)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn temp_db() -> PathBuf {
        static N: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "horlux-brain-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        dir.join("brain.db")
    }

    /// Banco novo por teste: os testes rodam em paralelo e não podem dividir arquivo.
    fn brain() -> Brain {
        Brain::open(&temp_db()).unwrap()
    }

    fn mem<'a>(project: &'a str, kind: &'a str, title: &'a str, content: &'a str) -> NewMemory<'a> {
        NewMemory {
            project,
            scope: "general",
            kind,
            title,
            summary: None,
            content,
            sources: "",
            commit_ref: None,
            supersedes: None,
            agent: None,
            priority: None,
        }
    }

    fn q(query: &str) -> Search<'_> {
        Search { query, ..Default::default() }
    }

    #[test]
    fn saves_searches_and_reads() {
        let b = brain();
        let id = b
            .save(&mem("horlux", "IMPLEMENTATION", "Login GitHub device flow", "Usa OAuth device flow e guarda o token no chaveiro"))
            .unwrap();
        b.save(&mem("app", "IMPLEMENTATION", "Login e-mail e senha", "JWT com refresh token")).unwrap();

        assert_eq!(b.search(&q("login")).unwrap().len(), 2);
        let r = b.search(&Search { query: "chaveiro token", project: Some("horlux"), ..Default::default() }).unwrap();
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].id, id);
        assert!(b.read(id).unwrap().unwrap().content.contains("chaveiro"));
    }

    #[test]
    fn superseded_leaves_search_but_stays_readable() {
        let b = brain();
        let old = b.save(&mem("app", "DECISION", "Sessão por cookie", "Usar cookie de sessão")).unwrap();
        let mut new = mem("app", "DECISION", "Sessão por JWT", "Trocamos cookie por JWT");
        new.supersedes = Some(old);
        let new_id = b.save(&new).unwrap();

        let r = b.search(&q("sessão")).unwrap();
        assert_eq!(r.iter().map(|x| x.id).collect::<Vec<_>>(), vec![new_id]);

        let n = b.read(old).unwrap().unwrap();
        assert_eq!(n.status, STATUS_SUPERSEDED);
        assert_eq!(n.superseded_by, Some(new_id));
    }

    #[test]
    fn feature_scope_comes_before_general() {
        let b = brain();
        b.save(&mem("app", "DECISION", "Pagamento geral", "regra geral de pagamento")).unwrap();
        let mut f = mem("app", "GENERAL", "Pagamento pix", "pesquisa sobre pagamento pix");
        f.scope = "feature:pix";
        let fid = b.save(&f).unwrap();
        let mut other = mem("app", "GENERAL", "Pagamento boleto", "pesquisa sobre pagamento boleto");
        other.scope = "feature:boleto";
        b.save(&other).unwrap();

        let r = b.search(&Search { query: "pagamento", scope: Some("feature:pix"), ..Default::default() }).unwrap();
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].id, fid);
    }

    #[test]
    fn search_ignores_fts_syntax_and_rejects_empty() {
        let b = brain();
        b.save(&mem("app", "BUG", "Cuidado", "token expira")).unwrap();
        assert!(b.search(&q("\"token\" OR (")).is_ok());
        assert!(b.search(&q("!!")).is_err());
    }

    #[test]
    fn compound_term_needs_adjacent_words() {
        let b = brain();
        let adjacent = b.save(&mem("back", "CONTRACT", "Rota", "POST /chat-send recebe a mensagem")).unwrap();
        b.save(&mem("back", "BUG", "Solta", "send falha quando o chat está fechado")).unwrap();

        let r = b.search(&q("chat-send")).unwrap();
        assert_eq!(r.iter().map(|x| x.id).collect::<Vec<_>>(), vec![adjacent]);
    }

    #[test]
    fn quoted_phrase_respects_order() {
        let b = brain();
        let right = b.save(&mem("horlux", "IMPLEMENTATION", "Login", "usa device flow do GitHub")).unwrap();
        b.save(&mem("horlux", "BUG", "Fluxo", "o flow do device falha sem rede")).unwrap();

        let r = b.search(&q("\"device flow\"")).unwrap();
        assert_eq!(r.iter().map(|x| x.id).collect::<Vec<_>>(), vec![right]);
        // aspa sem par não quebra a consulta
        assert!(b.search(&q("device \"flow")).is_ok());
    }

    #[test]
    fn reindex_recovers_empty_index() {
        let b = brain();
        b.save(&mem("app", "DECISION", "Cache", "cache em memória por 5 minutos")).unwrap();
        b.conn.execute("INSERT INTO memories_fts(memories_fts) VALUES ('delete-all')", []).unwrap();
        assert!(b.search(&q("cache")).unwrap().is_empty());

        assert_eq!(b.reindex().unwrap(), 1);
        assert_eq!(b.search(&q("cache")).unwrap().len(), 1);
    }

    #[test]
    fn rejects_invalid_type() {
        let b = brain();
        assert!(b.save(&mem("app", "qualquer", "t", "c")).is_err());
        assert!(b.save(&mem("app", "decisao", "t", "c")).is_err(), "nomes em português não valem mais");
    }

    #[test]
    fn metrics_count_search_followed_by_read() {
        let b = brain();
        b.record("search", "abcdefgh", &[1, 2]);
        b.record("read", "abcdefgh", &[2]);
        b.record("search", "", &[]);
        let s = b.stats().unwrap();
        assert_eq!(s.searches_with_results, 1);
        assert_eq!(s.searches_followed_by_read, 1);
        assert_eq!(s.searches_without_results, 1);
    }

    #[test]
    fn graph_links_memories_by_project_source_and_supersedes() {
        let b = brain();
        let mut a = mem("app", "DECISION", "Sessão por cookie", "cookie");
        a.sources = "src/auth.rs, src/sessao.rs";
        let old = b.save(&a).unwrap();
        let mut n = mem("app", "DECISION", "Sessão por JWT", "jwt");
        n.sources = "src/auth.rs";
        n.scope = "feature:jwt";
        n.supersedes = Some(old);
        let new = b.save(&n).unwrap();

        let g = b.graph().unwrap();
        let has = |from: &str, to: &str, kind: &str| g.edges.iter().any(|a| a.from == from && a.to == to && a.kind == kind);
        assert!(has(&format!("memory:{old}"), &format!("memory:{new}"), "supersedes"));
        assert!(has(&format!("memory:{new}"), "project:app", "project"));
        assert!(has(&format!("memory:{new}"), "scope:feature:jwt", "scope"));
        // src/auth.rs é um nó só, compartilhado pelas duas memórias.
        let auth = g.nodes.iter().find(|n| n.id == "source:src/auth.rs").unwrap();
        assert_eq!(auth.degree, 2);
        assert_eq!(g.nodes.iter().filter(|n| n.category == "source").count(), 2);
        let n_old = g.nodes.iter().find(|n| n.id == format!("memory:{old}")).unwrap();
        assert_eq!(n_old.status.as_deref(), Some(STATUS_SUPERSEDED));
    }

    #[test]
    fn graph_view_shows_only_what_fits() {
        let b = brain();
        let ver = |q: GraphQuery| b.graph_view(&q).unwrap();
        let notas = |v: &GraphView| v.graph.nodes.iter().filter(|n| n.category == "memory").count() as i64;
        let mut a = NewMemory { agent: Some("pet-1"), ..mem("app", "DECISION", "Alvo", "x") };
        a.sources = "src/a.rs";
        let alvo = b.save(&a).unwrap();
        let mut c = mem("outro", "BUG", "Vizinha", "y");
        c.sources = "src/a.rs";
        let vizinha = b.save(&c).unwrap();

        // Pequeno: inteiro, mesmo quando a pesquisa pede uma nota.
        let v = ver(GraphQuery { focus: Some(alvo), focus_if_large: true, ..Default::default() });
        assert_eq!((v.mode, v.total, v.shown), ("all", 2, 2));
        assert_eq!(notas(&ver(GraphQuery { project: Some("app".into()), ..Default::default() })), 1);

        b.conn
            .execute(
                "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < ?1)
                 INSERT INTO memories (project, scope, type, title, summary, content) SELECT 'app', 'feature:' || i, 'TASK', 't' || i, '', '' FROM n",
                [GRAPH_WHOLE],
            )
            .unwrap();
        // Grande: só os centros, com a contagem de notas em cada um.
        let v = ver(GraphQuery::default());
        assert_eq!((v.mode, v.shown, notas(&v)), ("overview", 0, 0));
        assert_eq!(v.graph.nodes.iter().find(|n| n.id == "project:app").unwrap().degree as i64, GRAPH_WHOLE + 1);
        assert_eq!(v.graph.nodes.iter().filter(|n| n.category == "scope").count() as i64, GRAPH_SCOPES);
        assert!(v.graph.edges.iter().any(|e| e.from == "agent:pet-1" && e.to == "project:app"));
        assert_eq!(v.projects, ["app", "outro"]);

        // Um projeto grande vem em partes; `total` conta todas.
        let v = ver(GraphQuery { project: Some("app".into()), limit: Some(50), ..Default::default() });
        assert_eq!((v.mode, v.total, v.shown), ("part", GRAPH_WHOLE + 1, 50));

        // Em volta de uma nota: ela e a que cita o mesmo arquivo, mesmo de outro projeto.
        let v = ver(GraphQuery { focus: Some(alvo), focus_if_large: true, ..Default::default() });
        assert_eq!((v.mode, v.shown), ("local", 2));
        assert!(v.graph.nodes.iter().any(|n| n.id == format!("memory:{vizinha}")));
        assert_eq!(b.titles().unwrap().len() as i64, GRAPH_WHOLE + 2);
    }

    /// `cargo test --lib -- --ignored --nocapture graph_view_with_15k`
    #[test]
    #[ignore]
    fn graph_view_with_15k_is_fast() {
        let b = brain();
        b.conn
            .execute_batch(
                "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 15000)
                 INSERT INTO memories (project, scope, type, title, summary, content, agent)
                 SELECT 'p' || (i % 8), 'feature:' || (i % 200), 'TASK', 'nota ' || i, '', '', 'a' || (i % 6) FROM n;
                 INSERT INTO evidences (memory_id, type, source_path, description, result) SELECT id, 'SOURCE_CODE', 'src/' || (id % 3000) || '.rs', '', 'SUPPORTS' FROM memories;",
            )
            .unwrap();
        for (nome, q) in [
            ("visao geral", GraphQuery::default()),
            ("projeto", GraphQuery { project: Some("p1".into()), ..Default::default() }),
            ("local", GraphQuery { focus: Some(77), ..Default::default() }),
        ] {
            let t = std::time::Instant::now();
            let v = b.graph_view(&q).unwrap();
            println!("{nome}: {} nos em {:?}", v.graph.nodes.len(), t.elapsed());
        }
        let t = std::time::Instant::now();
        let g = b.graph().unwrap();
        println!("inteiro: {} nos em {:?}", g.nodes.len(), t.elapsed());
    }

    #[test]
    fn graph_links_memories_to_author_agent() {
        let b = brain();
        let a = b.save(&NewMemory { agent: Some("pet-1"), ..mem("app", "DECISION", "A", "x") }).unwrap();
        let c = b.save(&NewMemory { agent: Some("pet-1"), ..mem("app", "DECISION", "B", "y") }).unwrap();
        b.save(&mem("app", "DECISION", "C", "z")).unwrap();

        let g = b.graph().unwrap();
        let ag = g.nodes.iter().find(|n| n.id == "agent:pet-1").unwrap();
        assert_eq!(ag.category, "agent");
        assert_eq!(ag.degree, 2);
        assert!(g.edges.iter().any(|e| e.from == format!("memory:{a}") && e.to == "agent:pet-1" && e.kind == "agent"));
        assert!(g.edges.iter().any(|e| e.from == format!("memory:{c}") && e.to == "agent:pet-1"));
        assert_eq!(g.nodes.iter().filter(|n| n.category == "agent").count(), 1);
        assert_eq!(b.read(a).unwrap().unwrap().agent.as_deref(), Some("pet-1"));
    }

    // -- Fase 0: migrações e concorrência --------------------------------

    fn user_version(b: &Brain) -> i64 {
        b.conn.pragma_query_value(None, "user_version", |r| r.get(0)).unwrap()
    }

    fn novo(name: &str) -> NewAgent {
        NewAgent { name: name.into(), project: "horlux".into(), engine: "claude-code".into(), ..Default::default() }
    }

    #[test]
    fn overview_counts_active_pending_and_days() {
        let b = brain();
        b.save(&mem("p", "BUG", "a", "um")).unwrap();
        b.save(&mem("p", "BUG", "b", "dois")).unwrap();
        b.save(&mem("q", "TASK", "c", "três")).unwrap();
        b.conn.execute("UPDATE memories SET status = 'DISPUTED' WHERE title = 'c'", []).unwrap();
        b.conn.execute("UPDATE memories SET created_at = datetime('now', '-400 days') WHERE title = 'b'", []).unwrap();
        let o = b.overview().unwrap();
        assert_eq!((o.active, o.pending), (2, 1));
        assert_eq!(o.types, vec![("BUG".to_string(), 2)]);
        assert_eq!(o.projects, vec![("p".to_string(), 2)]);
        assert_eq!(o.days.iter().map(|d| d.1).sum::<i64>(), 2, "a nota antiga fica fora do calendário");
    }

    #[test]
    fn agents_are_created_listed_and_archived() {
        let b = Brain::open(&temp_db()).unwrap();
        let a = b.create_agent(&NewAgent { shape: Some("triangulo".into()), color: Some("#ff5a4d".into()), pinned: true, ..novo("Revisor de Código") }).unwrap();
        assert_eq!(a.id, "revisor-de-codigo");
        assert_eq!((a.shape.as_str(), a.pinned, a.auto_mode), ("triangulo", true, false));
        let b2 = b.create_agent(&novo("Revisor de Código")).unwrap();
        assert_eq!(b2.id, "revisor-de-codigo-2");
        assert_eq!(b.list_agents().unwrap().len(), 2);
        assert_eq!(b.list_agents().unwrap()[0].id, "revisor-de-codigo", "fixado vem primeiro");

        b.archive_agent("revisor-de-codigo").unwrap();
        assert_eq!(b.list_agents().unwrap().len(), 1);
        assert!(b.archive_agent("revisor-de-codigo").is_err());
        // O id arquivado não é reaproveitado.
        assert_eq!(b.create_agent(&novo("Revisor de Código")).unwrap().id, "revisor-de-codigo-3");
    }

    #[test]
    fn agent_skills_default_to_all_and_can_change() {
        let b = Brain::open(&temp_db()).unwrap();
        let l = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let atual = || b.list_agents().unwrap().remove(0).skills;
        assert_eq!(b.create_agent(&novo("X")).unwrap().skills, None);
        b.set_agent_skills("x", Some(&l(&["design-cores", "design-cores", "minha"]))).unwrap();
        assert_eq!(atual(), Some(l(&["design-cores", "minha"])));
        b.set_agent_skills("x", Some(&[])).unwrap();
        assert_eq!(atual(), Some(vec![]), "nenhuma é diferente de todas");
        b.set_agent_skills("x", None).unwrap();
        assert_eq!(atual(), None);
        assert!(b.set_agent_skills("x", Some(&l(&["../x"]))).is_err());
        assert!(b.set_agent_skills("nada", None).is_err());
    }

    #[test]
    fn agent_validation_rejects_bad_input() {
        let b = Brain::open(&temp_db()).unwrap();
        assert!(b.create_agent(&novo("  ")).is_err());
        assert!(b.create_agent(&NewAgent { engine: "gpt".into(), ..novo("X") }).is_err());
        assert!(b.create_agent(&NewAgent { shape: Some("estrela".into()), ..novo("X") }).is_err());
        assert!(b.create_agent(&NewAgent { color: Some("vermelho".into()), ..novo("X") }).is_err());
        assert!(b.create_agent(&novo("!!!")).is_err());
        assert!(b.list_agents().unwrap().is_empty());
    }

    #[test]
    fn first_agent_is_seeded_only_once() {
        let b = Brain::open(&temp_db()).unwrap();
        assert!(b.seed_first_agent(&novo("Orion")).unwrap());
        assert!(!b.seed_first_agent(&novo("Orion")).unwrap());
        // Nem depois de arquivar: apagar o Orion de propósito não o ressuscita.
        b.archive_agent("orion").unwrap();
        assert!(!b.seed_first_agent(&novo("Orion")).unwrap());
        assert!(b.list_agents().unwrap().is_empty());
    }

    #[test]
    fn feedback_updates_counters_but_not_text_date_or_status() {
        let b = Brain::open(&temp_db()).unwrap();
        let id = b.save(&mem("app", "DECISION", "Fica", "persiste")).unwrap();
        let antes = b.read(id).unwrap().unwrap();
        b.add_feedback(id, "USEFUL", Some("orion"), None).unwrap();
        b.add_feedback(id, "USEFUL", Some("orion"), Some("achei de primeira")).unwrap();
        b.add_feedback(id, "OUTDATED", Some("orion"), Some("o arquivo mudou")).unwrap();
        let depois = b.read(id).unwrap().unwrap();
        assert_eq!((depois.use_count, depois.successful_use_count, depois.rejected_count), (3, 2, 1));
        assert!(depois.last_used_at.is_some());
        assert_eq!(depois.updated_at, antes.updated_at);
        assert_eq!(depois.status, "ACTIVE", "uma opinião não invalida");
        assert!(b.add_feedback(id, "LEGAL", None, None).is_err());
        assert!(b.add_feedback(9999, "USEFUL", None, None).is_err());
    }

    #[test]
    fn feedback_is_tied_to_the_running_task() {
        let b = Brain::open(&temp_db()).unwrap();
        let id = b.save(&mem("app", "DECISION", "Fica", "persiste")).unwrap();
        let t = b.start_task("app", "orion", None, None).unwrap();
        b.add_feedback(id, "USEFUL", Some("orion"), None).unwrap();
        let got: Option<i64> = b.conn.query_row("SELECT task_id FROM memory_feedback", [], |r| r.get(0)).unwrap();
        assert_eq!(got, Some(t));
    }

    #[test]
    fn useful_memory_outranks_an_equal_rejected_one() {
        let b = Brain::open(&temp_db()).unwrap();
        let bom = b.save(&mem("app", "DECISION", "Cache do catálogo", "usa cache de trinta segundos")).unwrap();
        let ruim = b.save(&mem("app", "DECISION", "Cache do catálogo", "usa cache de trinta segundos")).unwrap();
        for _ in 0..3 {
            b.add_feedback(bom, "USEFUL", None, None).unwrap();
            b.add_feedback(ruim, "IRRELEVANT", None, None).unwrap();
        }
        let r = b.search(&Search { query: "cache catálogo", project: None, kind: None, scope: None, limit: None, viewer: None }).unwrap();
        assert_eq!(r.iter().map(|m| m.id).collect::<Vec<_>>(), vec![bom, ruim]);
        assert!(r[0].score > r[1].score);
    }

    #[test]
    fn higher_priority_wins_among_equally_relevant_and_scope_still_comes_first() {
        let b = Brain::open(&temp_db()).unwrap();
        let mut geral = mem("app", "DECISION", "Pagamento", "regra de pagamento por pix");
        geral.priority = Some(5);
        let g = b.save(&geral).unwrap();
        let mut feat = mem("app", "DECISION", "Pagamento", "regra de pagamento por pix");
        feat.scope = "feature:pix";
        feat.priority = Some(1);
        let f = b.save(&feat).unwrap();
        let r = b.search(&Search { query: "pagamento pix", project: None, kind: None, scope: Some("feature:pix"), limit: None, viewer: None }).unwrap();
        assert_eq!(r.iter().map(|m| m.id).collect::<Vec<_>>(), vec![f, g], "a feature vem antes do geral");
        let r = b.search(&Search { query: "pagamento pix", project: None, kind: None, scope: None, limit: None, viewer: None }).unwrap();
        assert_eq!(r[0].id, g, "sem escopo, a prioridade desempata");
    }

    #[test]
    fn search_logs_what_was_found_and_what_was_sent() {
        let b = Brain::open(&temp_db()).unwrap();
        for i in 0..4 {
            b.save(&mem("app", "DECISION", &format!("Cache {i}"), "cache do catálogo")).unwrap();
        }
        let q = Search { query: "cache", project: None, kind: None, scope: None, limit: Some(2), viewer: None };
        let t = b.start_task("app", "orion", None, None).unwrap();
        let r = b.search_logged(&q, Some("orion")).unwrap();
        assert_eq!(r.len(), 2);
        let rows: Vec<(i64, i64, i64, Option<i64>)> = b
            .conn
            .prepare("SELECT rank, sent, tokens, task_id FROM memory_access ORDER BY rank")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(rows.len(), 4, "as 4 achadas ficam registradas");
        assert_eq!(rows.iter().map(|r| r.1).collect::<Vec<_>>(), vec![1, 1, 0, 0], "só as 2 primeiras foram enviadas");
        assert!(rows[0].2 > 0 && rows[2].2 == 0, "só o enviado tem custo");
        assert!(rows.iter().all(|r| r.3 == Some(t)));
        // A busca sem registro não deixa rastro.
        b.search(&q).unwrap();
        let n: i64 = b.conn.query_row("SELECT COUNT(*) FROM memory_access", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 4);
    }

    #[test]
    fn relations_are_validated_unique_and_two_way() {
        let b = Brain::open(&temp_db()).unwrap();
        let a = b.save(&mem("app", "DECISION", "A", "a")).unwrap();
        let c = b.save(&mem("app", "DECISION", "C", "c")).unwrap();
        b.add_relation(a, c, "DEPENDS_ON", Some("orion"), None).unwrap();
        b.add_relation(a, c, "DEPENDS_ON", Some("orion"), None).unwrap();
        assert_eq!(b.relations_of(a).unwrap().len(), 1, "repetir não duplica");
        let do_outro_lado = b.relations_of(c).unwrap();
        assert_eq!((do_outro_lado[0].from, do_outro_lado[0].other_title.as_str()), (a, "A"));
        assert!(b.add_relation(a, a, "RELATED_TO", None, None).is_err());
        assert!(b.add_relation(a, 999, "RELATED_TO", None, None).is_err());
        assert!(b.add_relation(a, c, "AMIGA_DE", None, None).is_err());
        assert!(b.add_relation(a, c, "SUPERSEDES", None, None).is_err(), "só por save");
        b.add_relation(a, c, "CONTRADICTS", None, None).unwrap();
        assert_eq!(b.read(c).unwrap().unwrap().status, "ACTIVE", "contradição não muda status");
    }

    #[test]
    fn saving_with_supersedes_creates_the_relation() {
        let b = Brain::open(&temp_db()).unwrap();
        let old = b.save(&mem("app", "DECISION", "Velha", "v1")).unwrap();
        let new = b.save(&NewMemory { supersedes: Some(old), ..mem("app", "DECISION", "Nova", "v2") }).unwrap();
        let r = b.relations_of(new).unwrap();
        assert_eq!((r[0].kind.as_str(), r[0].from, r[0].to), ("SUPERSEDES", new, old));
    }

    #[test]
    fn task_commits_and_report_are_stored_once() {
        let b = Brain::open(&temp_db()).unwrap();
        let t = b.start_task("app", "orion", None, Some("aaaaaaa")).unwrap();
        let c = super::super::git::GitCommit { hash: "bbbbbbb".into(), author: "Ana".into(), date: "2026-11-11T10:00:00-03:00".into(), subject: "login".into(), files: vec!["a.rs".into(), "b rs".into()] };
        b.add_task_commits(t, Some("main"), &[c.clone()]).unwrap();
        b.add_task_commits(t, Some("main"), &[c.clone()]).unwrap();
        assert_eq!(b.task_commits(t).unwrap(), vec![c], "repetir não duplica");
        assert_eq!(b.running_task_of("orion").unwrap().unwrap().id, t);
        assert!(b.running_task_of("outro").unwrap().is_none());
        b.save_task_report(t, "{}", "").unwrap();
        assert!(b.save_task_report(t, "{\"x\":1}", "").is_err(), "um relatório por tarefa");
        assert_eq!(b.task_report(t).unwrap().unwrap().0, "{}");
    }

    fn old_memory_with_source(b: &Brain, project: &str, source: &str) -> i64 {
        let id = b.save(&NewMemory { sources: source, ..mem(project, "IMPLEMENTATION", "Feito", "assim") }).unwrap();
        b.conn.execute("UPDATE memories SET created_at = '2020-01-01 00:00:00' WHERE id = ?1", [id]).unwrap();
        id
    }

    #[test]
    fn changed_file_flags_only_old_active_memories_of_the_project() {
        let b = Brain::open(&temp_db()).unwrap();
        let alvo = old_memory_with_source(&b, "app", "src/a.rs");
        let texto_antes = b.read(alvo).unwrap().unwrap().updated_at;
        let outro_arquivo = old_memory_with_source(&b, "app", "src/b.rs");
        let outro_projeto = old_memory_with_source(&b, "site", "src/a.rs");
        let substituida = old_memory_with_source(&b, "app", "src/a.rs");
        b.set_status(substituida, "SUPERSEDED").unwrap();
        let t = b.start_task("app", "orion", None, None).unwrap();
        let nova = b.save(&NewMemory { sources: "src/a.rs", ..mem("app", "IMPLEMENTATION", "Escrita agora", "já vendo o código novo") }).unwrap();

        let r = b.revalidate_task(t, &["src/a.rs".to_string()]).unwrap();
        assert_eq!(r.flagged, vec![alvo]);
        let status = |id| b.read(id).unwrap().unwrap().status;
        assert_eq!(status(alvo), "NEEDS_VERIFICATION");
        for intacta in [outro_arquivo, outro_projeto, nova] {
            assert_eq!(status(intacta), "ACTIVE");
        }
        assert_eq!(status(substituida), "SUPERSEDED");
        let h = b.status_history(alvo).unwrap();
        assert_eq!((h[0].0.as_str(), h[0].1.as_str()), ("ACTIVE", "NEEDS_VERIFICATION"));
        assert!(h[0].2.contains("src/a.rs"));
        assert_eq!(b.read(alvo).unwrap().unwrap().updated_at, texto_antes, "mudar o status não mexe na data do texto");
        assert!(b.revalidate_task(t, &[]).unwrap().flagged.is_empty(), "sem arquivo mudado, nada acontece");
    }

    fn tested_memory(b: &Brain, cmd: &str) -> i64 {
        let t0 = b.start_task("app", "x", None, None).unwrap();
        let v = b
            .add_verification(&NewVerification { project: "app", kind: "UNIT", command: cmd, status: "PASS", total_tests: 1, passed_tests: 1, task_id: Some(t0), ..Default::default() })
            .unwrap();
        let id = old_memory_with_source(b, "app", "src/a.rs");
        b.add_evidence(&NewEvidence { memory_id: id, kind: "UNIT_TEST", source_path: None, source_ref: None, commit_hash: None, verification_id: Some(v), description: "teste", result: None }).unwrap();
        b.finish_task(t0, "DONE", None, None).unwrap();
        id
    }

    #[test]
    fn same_test_passing_again_revalidates_and_failing_disputes() {
        for (status, esperado) in [("PASS", "ACTIVE"), ("FAIL", "DISPUTED")] {
            let b = Brain::open(&temp_db()).unwrap();
            let id = tested_memory(&b, "cargo test");
            let t = b.start_task("app", "orion", None, None).unwrap();
            let (p, f) = if status == "PASS" { (1, 0) } else { (0, 1) };
            b.add_verification(&NewVerification { project: "app", kind: "UNIT", command: "cargo test", status, total_tests: 1, passed_tests: p, failed_tests: f, task_id: Some(t), ..Default::default() }).unwrap();
            let r = b.revalidate_task(t, &["src/a.rs".to_string()]).unwrap();
            assert_eq!(b.read(id).unwrap().unwrap().status, esperado, "{status}");
            assert!(r.flagged.is_empty(), "já resolvida na mesma chamada: {r:?}");
            let h = b.status_history(id).unwrap();
            assert_eq!(h.len(), 2, "marcada e depois decidida: {h:?}");
            assert_eq!(b.read(id).unwrap().unwrap().evidence.len(), 3);
            // Rodar de novo não duplica a evidência nem repete a decisão.
            b.revalidate_task(t, &[]).unwrap();
            assert_eq!(b.read(id).unwrap().unwrap().evidence.len(), 3);
        }
    }

    #[test]
    fn a_different_test_command_does_not_revalidate() {
        let b = Brain::open(&temp_db()).unwrap();
        let id = tested_memory(&b, "cargo test");
        let t = b.start_task("app", "orion", None, None).unwrap();
        b.add_verification(&NewVerification { project: "app", kind: "UNIT", command: "cargo test outra_coisa", status: "PASS", total_tests: 1, passed_tests: 1, task_id: Some(t), ..Default::default() }).unwrap();
        b.revalidate_task(t, &["src/a.rs".to_string()]).unwrap();
        assert_eq!(b.read(id).unwrap().unwrap().status, "NEEDS_VERIFICATION", "fica esperando revisão");
    }

    #[test]
    fn review_queue_lists_flagged_memories_and_a_person_resolves_them() {
        let b = Brain::open(&temp_db()).unwrap();
        let a = old_memory_with_source(&b, "app", "src/a.rs");
        let c = old_memory_with_source(&b, "app", "src/c.rs");
        let intacta = old_memory_with_source(&b, "app", "src/z.rs");
        let t = b.start_task("app", "orion", None, None).unwrap();
        b.revalidate_task(t, &["src/a.rs".to_string(), "src/c.rs".to_string()]).unwrap();
        b.set_status(c, "DISPUTED").unwrap();

        let fila = b.review_queue(None).unwrap();
        assert_eq!(fila.iter().map(|i| i.id).collect::<Vec<_>>(), vec![c, a], "DISPUTED primeiro");
        assert!(fila[1].reason.as_deref().unwrap().contains("src/a.rs"));
        assert!(!fila.iter().any(|i| i.id == intacta));
        assert!(b.review_queue(Some("outro")).unwrap().is_empty());

        let antes = b.read(a).unwrap().unwrap();
        b.review_memory(a, "CONFIRM", Some("conferi o arquivo")).unwrap();
        let depois = b.read(a).unwrap().unwrap();
        assert_eq!(depois.status, "ACTIVE");
        assert_eq!(depois.updated_at, antes.updated_at);
        let rev = depois.evidence.iter().find(|e| e.kind == "HUMAN_REVIEW").unwrap();
        assert!(rev.verified_at.is_some() && rev.result == "SUPPORTS");
        assert!(depois.confidence.unwrap() > antes.confidence.unwrap(), "revisão humana sustenta");
        assert!(b.status_history(a).unwrap().last().unwrap().2.contains("conferi o arquivo"));

        b.review_memory(c, "INVALIDATE", None).unwrap();
        assert_eq!(b.read(c).unwrap().unwrap().status, "INVALIDATED");
        assert!(b.review_queue(None).unwrap().is_empty());
        let r = b.search(&Search { query: "assim", project: None, kind: None, scope: None, limit: None, viewer: None }).unwrap();
        assert!(!r.iter().any(|m| m.id == c), "invalidada sai da busca");

        assert!(b.review_memory(a, "CONFIRM", None).is_err(), "só quem está na fila");
        assert!(b.review_memory(a, "TALVEZ", None).is_err());
        assert!(b.review_memory(999, "CONFIRM", None).is_err());
    }

    #[test]
    fn agents_table_exists_and_rejects_bad_values() {
        let b = Brain::open(&temp_db()).unwrap();
        b.conn
            .execute("INSERT INTO agents (id, name, project, engine) VALUES ('a1', 'Orion', 'horlux', 'claude-code')", [])
            .unwrap();
        let (shape, auto, archived): (String, i64, Option<String>) = b
            .conn
            .query_row("SELECT shape, auto_mode, archived_at FROM agents WHERE id = 'a1'", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap();
        assert_eq!((shape.as_str(), auto, archived), ("circulo", 0, None));
        assert!(b.conn.execute("INSERT INTO agents (id, name, project, engine) VALUES ('a2', 'X', 'p', 'gpt')", []).is_err());
        assert!(b.conn.execute("INSERT INTO agents (id, name, project, engine) VALUES ('a1', 'Dup', 'p', 'codex')", []).is_err());
    }

    #[test]
    fn new_database_is_at_latest_version_and_reopens_cleanly() {
        let path = temp_db();
        let b = Brain::open(&path).unwrap();
        assert_eq!(user_version(&b), MIGRATIONS.len() as i64);
        let id = b.save(&mem("app", "DECISION", "Fica", "persiste")).unwrap();
        drop(b);
        let b = Brain::open(&path).unwrap();
        assert_eq!(user_version(&b), MIGRATIONS.len() as i64);
        assert!(b.read(id).unwrap().is_some());
    }

    #[test]
    fn old_portuguese_database_is_migrated_not_lost() {
        let path = temp_db();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        {
            let c = Connection::open(&path).unwrap();
            c.execute_batch(
                "CREATE TABLE notas (id INTEGER PRIMARY KEY, projeto TEXT NOT NULL, escopo TEXT NOT NULL DEFAULT 'geral',
                    tipo TEXT NOT NULL, titulo TEXT NOT NULL, resumo TEXT NOT NULL, conteudo TEXT NOT NULL,
                    fontes TEXT NOT NULL DEFAULT '', commit_ref TEXT, status TEXT NOT NULL DEFAULT 'ativa',
                    substituida_por INTEGER, criado_em TEXT NOT NULL DEFAULT (datetime('now')),
                    atualizado_em TEXT NOT NULL DEFAULT (datetime('now')), agente TEXT);
                 CREATE VIRTUAL TABLE notas_fts USING fts5(titulo, resumo, conteudo, content='notas', content_rowid='id');
                 CREATE TABLE metricas (id INTEGER PRIMARY KEY, ts TEXT, ferramenta TEXT, tokens_resposta INTEGER, ids TEXT);
                 INSERT INTO notas (id, projeto, escopo, tipo, titulo, resumo, conteudo, status, substituida_por, agente)
                    VALUES (1, 'app', 'geral', 'gotcha', 'Velha', 'r', 'cookie quebra', 'substituida', 2, 'pet-1'),
                           (2, 'app', 'feature:x', 'contrato-api', 'Nova', 'r', 'jwt funciona', 'ativa', NULL, NULL);",
            )
            .unwrap();
        }
        let b = Brain::open(&path).unwrap();
        let old = b.read(1).unwrap().unwrap();
        assert_eq!((old.kind.as_str(), old.status.as_str(), old.scope.as_str()), ("BUG", "SUPERSEDED", "general"));
        assert_eq!((old.superseded_by, old.agent.as_deref()), (Some(2), Some("pet-1")));
        let new = b.read(2).unwrap().unwrap();
        assert_eq!((new.kind.as_str(), new.status.as_str(), new.scope.as_str()), ("CONTRACT", "ACTIVE", "feature:x"));
        // O índice de busca nasce já preenchido pelos gatilhos.
        assert_eq!(b.search(&q("jwt")).unwrap().len(), 1);
        let tabelas: i64 = b
            .conn
            .query_row("SELECT COUNT(*) FROM sqlite_master WHERE name IN ('notas', 'notas_fts', 'metricas')", [], |r| r.get(0))
            .unwrap();
        assert_eq!(tabelas, 0, "tabelas antigas apagadas");
    }

    #[test]
    fn many_writers_and_readers_never_lose_or_corrupt_data() {
        const THREADS: usize = 8;
        const EACH: usize = 25;
        let path = temp_db();
        // Cada thread abre a própria conexão, como processos separados fariam.
        let handles: Vec<_> = (0..THREADS)
            .map(|t| {
                let path = path.clone();
                std::thread::spawn(move || {
                    let b = Brain::open(&path).unwrap();
                    let mut ids = Vec::new();
                    for i in 0..EACH {
                        let title = format!("agente{t} nota{i}");
                        let agent = format!("pet-{t}");
                        let id = b
                            .save(&NewMemory { agent: Some(&agent), ..mem("app", "DECISION", &title, "conteudo comum concorrencia") })
                            .unwrap();
                        ids.push(id);
                        // Leituras no meio das escritas.
                        assert!(!b.search(&q("concorrencia")).unwrap().is_empty());
                        b.record("search", "x", &[id]);
                    }
                    ids
                })
            })
            .collect();
        let mut all: Vec<i64> = handles.into_iter().flat_map(|h| h.join().expect("thread falhou")).collect();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), THREADS * EACH, "ids repetidos ou escritas perdidas");

        let b = Brain::open(&path).unwrap();
        let total: i64 = b.conn.query_row("SELECT COUNT(*) FROM memories", [], |r| r.get(0)).unwrap();
        assert_eq!(total as usize, THREADS * EACH);
        let indexed: i64 = b
            .conn
            .query_row("SELECT COUNT(*) FROM memories_fts WHERE memories_fts MATCH 'concorrencia'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(indexed as usize, THREADS * EACH, "índice de busca fora de sincronia");
        let ok: String = b.conn.query_row("PRAGMA integrity_check", [], |r| r.get(0)).unwrap();
        assert_eq!(ok, "ok");
        assert_eq!(b.stats().unwrap().calls[0].1 as usize, THREADS * EACH);
    }

    #[test]
    fn concurrent_supersede_of_same_memory_keeps_it_consistent() {
        let path = temp_db();
        let b = Brain::open(&path).unwrap();
        let old = b.save(&mem("app", "DECISION", "Original", "versao um")).unwrap();
        let handles: Vec<_> = (0..6)
            .map(|t| {
                let path = path.clone();
                std::thread::spawn(move || {
                    let b = Brain::open(&path).unwrap();
                    let title = format!("Reescrita {t}");
                    b.save(&NewMemory { supersedes: Some(old), ..mem("app", "DECISION", &title, "versao nova") }).unwrap()
                })
            })
            .collect();
        let news: Vec<i64> = handles.into_iter().map(|h| h.join().unwrap()).collect();
        let o = b.read(old).unwrap().unwrap();
        assert_eq!(o.status, STATUS_SUPERSEDED);
        assert!(news.contains(&o.superseded_by.unwrap()), "aponta para uma das novas");
        let total: i64 = b.conn.query_row("SELECT COUNT(*) FROM memories", [], |r| r.get(0)).unwrap();
        assert_eq!(total, 7);
    }

    #[test]
    fn two_processes_opening_a_legacy_database_migrate_once() {
        // Várias aberturas simultâneas de um banco na versão 0: nenhuma pode falhar.
        let path = temp_db();
        let handles: Vec<_> = (0..6)
            .map(|_| {
                let path = path.clone();
                std::thread::spawn(move || Brain::open(&path).map(|b| user_version(&b)))
            })
            .collect();
        for h in handles {
            assert_eq!(h.join().unwrap().unwrap(), MIGRATIONS.len() as i64);
        }
    }

    // -- Fase 1: prioridade, status, datas e contadores ------------------

    fn backdate(b: &Brain, id: i64) {
        b.conn
            .execute("UPDATE memories SET updated_at = '2000-01-01 00:00:00', created_at = '2000-01-01 00:00:00' WHERE id = ?1", [id])
            .unwrap();
    }

    #[test]
    fn new_memory_has_default_priority_and_empty_history() {
        let b = brain();
        let id = b.save(&mem("app", "DECISION", "Nova", "texto")).unwrap();
        let m = b.read(id).unwrap().unwrap();
        assert_eq!(m.priority, PRIORITY_DEFAULT);
        assert_eq!(m.confidence, None);
        assert_eq!((m.access_count, m.use_count, m.successful_use_count, m.rejected_count), (0, 0, 0, 0));
        assert!(m.last_accessed_at.is_none() && m.last_used_at.is_none() && m.last_verified_at.is_none());
    }

    #[test]
    fn priority_is_validated_on_save_and_edit() {
        let b = brain();
        assert!(b.save(&NewMemory { priority: Some(0), ..mem("app", "DECISION", "Ruim", "x") }).is_err());
        assert!(b.save(&NewMemory { priority: Some(6), ..mem("app", "DECISION", "Ruim", "x") }).is_err());
        let id = b.save(&NewMemory { priority: Some(5), ..mem("app", "DECISION", "Alta", "x") }).unwrap();
        assert_eq!(b.read(id).unwrap().unwrap().priority, 5);
        assert!(b.edit(id, &MemoryEdit { priority: Some(9), ..Default::default() }).is_err());
    }

    #[test]
    fn access_updates_metadata_but_not_updated_at_or_index() {
        let b = brain();
        let id = b.save(&mem("app", "DECISION", "Cache de sessão", "cache por cinco minutos")).unwrap();
        backdate(&b, id);
        b.touch_access(&[id]);
        b.touch_access(&[id]);

        let m = b.read(id).unwrap().unwrap();
        assert_eq!(m.access_count, 2);
        assert!(m.last_accessed_at.is_some());
        assert_eq!(m.updated_at, "2000-01-01 00:00:00", "acesso não é alteração semântica");
        assert!(m.last_verified_at.is_none(), "acesso não é prova de verificação");
        assert_eq!(b.search(&q("cache")).unwrap().len(), 1, "índice continua íntegro");
    }

    #[test]
    fn content_edit_moves_updated_at_and_reindexes_but_priority_edit_does_not() {
        let b = brain();
        let id = b.save(&mem("app", "DECISION", "Banco", "usamos postgres")).unwrap();
        backdate(&b, id);

        b.edit(id, &MemoryEdit { priority: Some(4), ..Default::default() }).unwrap();
        let m = b.read(id).unwrap().unwrap();
        assert_eq!((m.priority, m.updated_at.as_str()), (4, "2000-01-01 00:00:00"));

        b.edit(id, &MemoryEdit { content: Some("trocamos para sqlite"), ..Default::default() }).unwrap();
        let m = b.read(id).unwrap().unwrap();
        assert_ne!(m.updated_at, "2000-01-01 00:00:00");
        assert_eq!(m.content, "trocamos para sqlite");
        assert_eq!(m.title, "Banco", "o que não veio não muda");
        assert!(b.search(&q("postgres")).unwrap().is_empty());
        assert_eq!(b.search(&q("sqlite")).unwrap().len(), 1);
        assert!(b.edit(999, &MemoryEdit { priority: Some(2), ..Default::default() }).is_err());
    }

    #[test]
    fn status_controls_what_search_shows() {
        let b = brain();
        let id = b.save(&mem("app", "CONTRACT", "Paginação de produtos", "page e limit")).unwrap();
        let status = |b: &Brain| b.search(&q("paginação")).unwrap().into_iter().map(|r| r.status).collect::<Vec<_>>();

        assert_eq!(status(&b), vec!["ACTIVE"]);
        b.set_status(id, STATUS_NEEDS_VERIFICATION).unwrap();
        assert_eq!(status(&b), vec!["NEEDS_VERIFICATION"], "aparece, com aviso");
        b.set_status(id, STATUS_DISPUTED).unwrap();
        assert_eq!(status(&b), vec!["DISPUTED"]);
        b.set_status(id, STATUS_INVALIDATED).unwrap();
        assert!(status(&b).is_empty(), "invalidada não é conhecimento atual");
        assert_eq!(b.read(id).unwrap().unwrap().status, "INVALIDATED", "mas o histórico fica");
        b.set_status(id, STATUS_SUPERSEDED).unwrap();
        assert!(status(&b).is_empty());

        assert!(b.set_status(id, "ativa").is_err());
        assert!(b.set_status(404, STATUS_ACTIVE).is_err());
    }

    #[test]
    fn status_change_does_not_touch_updated_at() {
        let b = brain();
        let id = b.save(&mem("app", "BUG", "Falha", "quebra no login")).unwrap();
        backdate(&b, id);
        b.set_status(id, STATUS_NEEDS_VERIFICATION).unwrap();
        assert_eq!(b.read(id).unwrap().unwrap().updated_at, "2000-01-01 00:00:00");
    }

    #[test]
    fn superseding_keeps_the_old_text_timestamp() {
        let b = brain();
        let old = b.save(&mem("app", "DECISION", "Antiga", "v1")).unwrap();
        backdate(&b, old);
        b.save(&NewMemory { supersedes: Some(old), ..mem("app", "DECISION", "Nova versão", "v2") }).unwrap();
        assert_eq!(b.read(old).unwrap().unwrap().updated_at, "2000-01-01 00:00:00");
    }

    #[test]
    fn concurrent_accesses_are_all_counted() {
        let path = temp_db();
        let b = Brain::open(&path).unwrap();
        let id = b.save(&mem("app", "DECISION", "Muito lida", "conteudo")).unwrap();
        let handles: Vec<_> = (0..6)
            .map(|_| {
                let path = path.clone();
                std::thread::spawn(move || {
                    let b = Brain::open(&path).unwrap();
                    for _ in 0..20 {
                        b.touch_access(&[id]);
                    }
                })
            })
            .collect();
        for h in handles {
            h.join().unwrap();
        }
        assert_eq!(b.read(id).unwrap().unwrap().access_count, 120);
    }

    #[test]
    fn version_one_database_upgrades_to_version_two_keeping_data() {
        let path = temp_db();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        {
            // Banco criado só com a migração 1, como um app antigo deixaria.
            let c = Connection::open(&path).unwrap();
            let tx = Transaction::new_unchecked(&c, TransactionBehavior::Immediate).unwrap();
            migrate_v1(&tx).unwrap();
            tx.pragma_update(None, "user_version", 1).unwrap();
            tx.execute("INSERT INTO memories (project, type, title, summary, content) VALUES ('app', 'BUG', 'Velha', 'r', 'conteudo salvo')", []).unwrap();
            tx.commit().unwrap();
        }
        let b = Brain::open(&path).unwrap();
        assert_eq!(user_version(&b), MIGRATIONS.len() as i64);
        let m = b.read(1).unwrap().unwrap();
        assert_eq!((m.content.as_str(), m.priority, m.access_count), ("conteudo salvo", 3, 0));
        assert_eq!(b.search(&q("salvo")).unwrap().len(), 1);
    }

    // -- Fase 2: evidências e verificações ---------------------------------

    fn ver<'a>(project: &'a str, status: &'a str) -> NewVerification<'a> {
        NewVerification {
            project,
            commit_hash: Some("a81c2f"),
            kind: "UNIT",
            command: "cargo test",
            environment: "linux",
            status,
            total_tests: 18,
            passed_tests: if status == "PASS" { 18 } else { 15 },
            failed_tests: if status == "PASS" { 0 } else { 3 },
            ..Default::default()
        }
    }

    fn ev(memory_id: i64, kind: &'static str) -> NewEvidence<'static> {
        NewEvidence { memory_id, kind, source_path: Some("src/auth.rs"), description: "o login valida o JWT", ..Default::default() }
    }

    #[test]
    fn sources_and_commit_on_save_become_declared_evidence() {
        let b = brain();
        let id = b
            .save(&NewMemory { sources: "src/a.rs, src/b.rs", commit_ref: Some("abc123"), ..mem("app", "DECISION", "Com fontes", "x") })
            .unwrap();
        let m = b.read(id).unwrap().unwrap();
        let kinds: Vec<_> = m.evidence.iter().map(|e| e.kind.as_str()).collect();
        assert_eq!(kinds, vec!["SOURCE_CODE", "SOURCE_CODE", "GIT_COMMIT"]);
        assert!(m.evidence.iter().all(|e| e.verified_at.is_none()), "declarada não é verificada");
        assert!(m.evidence.iter().all(|e| e.verification_id.is_none()));
        let c = m.confidence.unwrap();
        assert!(c > 0.0 && c < 0.5, "só declaração: confiança baixa, foi {c}");
        // Sem fontes, sem evidências, sem confiança.
        let vazia = b.save(&mem("app", "DECISION", "Sem fontes", "y")).unwrap();
        let m = b.read(vazia).unwrap().unwrap();
        assert!(m.evidence.is_empty() && m.confidence.is_none());
    }

    #[test]
    fn passing_verification_raises_confidence_and_sets_last_verified() {
        let b = brain();
        let id = b.save(&mem("app", "IMPLEMENTATION", "Login JWT", "valida o token")).unwrap();
        let vid = b.add_verification(&ver("app", "PASS")).unwrap();
        b.add_evidence(&NewEvidence { verification_id: Some(vid), ..ev(id, "UNIT_TEST") }).unwrap();

        let m = b.read(id).unwrap().unwrap();
        assert_eq!(m.confidence, Some(0.8));
        assert!(m.last_verified_at.is_some());
        let e = &m.evidence[0];
        assert_eq!((e.result.as_str(), e.commit_hash.as_deref()), ("SUPPORTS", Some("a81c2f")), "commit testado herdado");
        assert!(e.verified_at.is_some());
    }

    #[test]
    fn one_verification_can_back_many_memories() {
        let b = brain();
        let a = b.save(&mem("app", "IMPLEMENTATION", "Login", "x")).unwrap();
        let c = b.save(&mem("app", "CONTRACT", "Sessão", "y")).unwrap();
        let vid = b.add_verification(&ver("app", "PASS")).unwrap();
        b.add_evidence(&NewEvidence { verification_id: Some(vid), ..ev(a, "UNIT_TEST") }).unwrap();
        b.add_evidence(&NewEvidence { verification_id: Some(vid), ..ev(c, "UNIT_TEST") }).unwrap();
        let n: i64 = b.conn.query_row("SELECT COUNT(*) FROM verifications", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 1, "uma execução só, referenciada duas vezes");
        assert_eq!(b.verification(vid).unwrap().unwrap().command, "cargo test");
    }

    #[test]
    fn failing_verification_makes_the_evidence_contradict() {
        let b = brain();
        let id = b.save(&mem("app", "IMPLEMENTATION", "Paginação", "page e limit")).unwrap();
        let ok = b.add_verification(&ver("app", "PASS")).unwrap();
        let ruim = b.add_verification(&ver("app", "FAIL")).unwrap();
        b.add_evidence(&NewEvidence { verification_id: Some(ok), ..ev(id, "UNIT_TEST") }).unwrap();
        let before = b.read(id).unwrap().unwrap().confidence.unwrap();
        b.add_evidence(&NewEvidence { verification_id: Some(ruim), source_path: Some("src/products.rs"), ..ev(id, "E2E_TEST") }).unwrap();

        let m = b.read(id).unwrap().unwrap();
        assert_eq!(m.evidence[1].result, "CONTRADICTS");
        assert!(m.confidence.unwrap() < before);
    }

    #[test]
    fn evidence_must_point_somewhere_and_say_what_it_shows() {
        let b = brain();
        let id = b.save(&mem("app", "DECISION", "Alvo", "x")).unwrap();
        let sem_alvo = NewEvidence { memory_id: id, kind: "UNIT_TEST", description: "prova", ..Default::default() };
        assert!(b.add_evidence(&sem_alvo).is_err(), "sem arquivo, commit nem verificação");
        assert!(b.add_evidence(&NewEvidence { description: "  ", ..ev(id, "UNIT_TEST") }).is_err());
        assert!(b.add_evidence(&ev(id, "QUALQUER")).is_err());
        assert!(b.add_evidence(&NewEvidence { result: Some("TALVEZ"), ..ev(id, "UNIT_TEST") }).is_err());
        assert!(b.add_evidence(&ev(999, "UNIT_TEST")).is_err(), "memória inexistente");
        // Revisão humana e relatório do agente podem não apontar para arquivo.
        let r = NewEvidence { memory_id: id, kind: "HUMAN_REVIEW", description: "Pedro revisou", ..Default::default() };
        b.add_evidence(&r).unwrap();
        assert_eq!(b.read(id).unwrap().unwrap().confidence, Some(0.7));
    }

    #[test]
    fn agent_report_never_counts_as_verified() {
        let b = brain();
        let id = b.save(&mem("app", "TASK", "Relato", "x")).unwrap();
        let r = NewEvidence { memory_id: id, kind: "AGENT_REPORT", description: "o agente diz que passou", ..Default::default() };
        b.add_evidence(&r).unwrap();
        let m = b.read(id).unwrap().unwrap();
        assert!(m.evidence[0].verified_at.is_none());
        assert!(m.last_verified_at.is_none());
        assert!(m.confidence.unwrap() < 0.1);
    }

    #[test]
    fn declared_result_cannot_contradict_the_verification() {
        let b = brain();
        let id = b.save(&mem("app", "DECISION", "Coerência", "x")).unwrap();
        let ruim = b.add_verification(&ver("app", "FAIL")).unwrap();
        let e = NewEvidence { verification_id: Some(ruim), result: Some("SUPPORTS"), ..ev(id, "UNIT_TEST") };
        assert!(b.add_evidence(&e).is_err(), "FAIL não pode ser registrado como apoio");
        assert!(b.read(id).unwrap().unwrap().evidence.is_empty());
    }

    #[test]
    fn verification_from_another_project_is_refused() {
        let b = brain();
        let id = b.save(&mem("app", "DECISION", "Isolamento", "x")).unwrap();
        let outra = b.add_verification(&ver("outro-projeto", "PASS")).unwrap();
        let err = b.add_evidence(&NewEvidence { verification_id: Some(outra), ..ev(id, "UNIT_TEST") }).unwrap_err();
        assert!(err.to_string().contains("outro-projeto"));
        assert!(b.add_evidence(&NewEvidence { verification_id: Some(404), ..ev(id, "UNIT_TEST") }).is_err());
    }

    #[test]
    fn verification_input_is_validated_and_logs_stay_out_of_the_database() {
        let b = brain();
        assert!(b.add_verification(&ver("", "PASS")).is_err());
        assert!(b.add_verification(&NewVerification { command: "", ..ver("app", "PASS") }).is_err());
        assert!(b.add_verification(&NewVerification { kind: "MANUAL", ..ver("app", "PASS") }).is_err());
        assert!(b.add_verification(&ver("app", "OK")).is_err());
        assert!(b.add_verification(&NewVerification { passed_tests: 19, ..ver("app", "PASS") }).is_err(), "passou mais que o total");
        assert!(b.add_verification(&NewVerification { failed_tests: 2, passed_tests: 16, ..ver("app", "PASS") }).is_err(), "PASS com falhas");
        let log = "x".repeat(TEXT_MAX + 1);
        assert!(b.add_verification(&NewVerification { command: &log, ..ver("app", "PASS") }).is_err());
        let com_ref = NewVerification { output_ref: Some("/tmp/logs/run-1.txt"), ..ver("app", "FAIL") };
        let id = b.add_verification(&com_ref).unwrap();
        let v = b.verification(id).unwrap().unwrap();
        assert_eq!((v.status.as_str(), v.failed_tests, v.output_ref.as_deref()), ("FAIL", 3, Some("/tmp/logs/run-1.txt")));
    }

    #[test]
    fn evidence_does_not_change_updated_at_or_the_search_index() {
        let b = brain();
        let id = b.save(&mem("app", "DECISION", "Índice firme", "texto buscável")).unwrap();
        backdate(&b, id);
        b.add_evidence(&ev(id, "SOURCE_CODE")).unwrap();
        assert_eq!(b.read(id).unwrap().unwrap().updated_at, "2000-01-01 00:00:00");
        assert_eq!(b.search(&q("buscável")).unwrap().len(), 1);
    }

    #[test]
    fn graph_takes_source_files_from_evidence() {
        let b = brain();
        let a = b.save(&mem("app", "DECISION", "A", "x")).unwrap();
        let c = b.save(&mem("app", "DECISION", "C", "y")).unwrap();
        b.add_evidence(&ev(a, "SOURCE_CODE")).unwrap();
        b.add_evidence(&ev(c, "UNIT_TEST")).unwrap();
        let g = b.graph().unwrap();
        let auth = g.nodes.iter().find(|n| n.id == "source:src/auth.rs").unwrap();
        assert_eq!(auth.degree, 2, "o mesmo arquivo liga as duas memórias");
    }

    #[test]
    fn version_two_database_moves_sources_into_evidence_and_drops_columns() {
        let path = temp_db();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        {
            let c = Connection::open(&path).unwrap();
            let tx = Transaction::new_unchecked(&c, TransactionBehavior::Immediate).unwrap();
            migrate_v1(&tx).unwrap();
            migrate_v2(&tx).unwrap();
            tx.pragma_update(None, "user_version", 2).unwrap();
            tx.execute(
                "INSERT INTO memories (project, type, title, summary, content, sources, commit_ref)
                 VALUES ('app', 'DECISION', 'Velha', 'r', 'texto', 'a.rs, b.rs;c.rs', 'abc123')",
                [],
            )
            .unwrap();
            tx.commit().unwrap();
        }
        let b = Brain::open(&path).unwrap();
        assert_eq!(user_version(&b), MIGRATIONS.len() as i64);
        let m = b.read(1).unwrap().unwrap();
        let paths: Vec<_> = m.evidence.iter().filter_map(|e| e.source_path.as_deref()).collect();
        assert_eq!(paths, vec!["a.rs", "b.rs", "c.rs"]);
        assert_eq!(m.evidence.last().unwrap().commit_hash.as_deref(), Some("abc123"));
        assert!(m.confidence.is_some());
        let cols: i64 = b
            .conn
            .query_row("SELECT COUNT(*) FROM pragma_table_info('memories') WHERE name IN ('sources', 'commit_ref')", [], |r| r.get(0))
            .unwrap();
        assert_eq!(cols, 0);
        assert_eq!(b.search(&q("texto")).unwrap().len(), 1, "busca continua");
    }

    #[test]
    fn foreign_keys_are_enforced() {
        let b = brain();
        let r = b.conn.execute("INSERT INTO evidences (memory_id, type, description) VALUES (999, 'GIT_COMMIT', 'x')", []);
        assert!(r.is_err(), "evidência sem memória não pode existir");
    }

    #[test]
    fn agents_adding_evidence_and_verifications_at_the_same_time_stay_consistent() {
        const THREADS: usize = 6;
        const EACH: usize = 10;
        let path = temp_db();
        let b = Brain::open(&path).unwrap();
        let id = b.save(&mem("app", "IMPLEMENTATION", "Alvo concorrente", "x")).unwrap();
        let handles: Vec<_> = (0..THREADS)
            .map(|t| {
                let path = path.clone();
                std::thread::spawn(move || {
                    let b = Brain::open(&path).unwrap();
                    for i in 0..EACH {
                        let vid = b.add_verification(&NewVerification { executed_by: Some("qa"), ..ver("app", "PASS") }).unwrap();
                        let file = format!("src/f{t}_{i}.rs");
                        b.add_evidence(&NewEvidence { verification_id: Some(vid), source_path: Some(&file), ..ev(id, "UNIT_TEST") }).unwrap();
                    }
                })
            })
            .collect();
        for h in handles {
            h.join().unwrap();
        }
        let m = b.read(id).unwrap().unwrap();
        assert_eq!(m.evidence.len(), THREADS * EACH);
        let nv: i64 = b.conn.query_row("SELECT COUNT(*) FROM verifications", [], |r| r.get(0)).unwrap();
        assert_eq!(nv as usize, THREADS * EACH);
        let c = m.confidence.unwrap();
        assert!(c > 0.99 && c <= 1.0, "muitas verificações aprovadas: confiança quase 1, foi {c}");
        let ok: String = b.conn.query_row("PRAGMA integrity_check", [], |r| r.get(0)).unwrap();
        assert_eq!(ok, "ok");
    }

    // -- Fase 3: tarefas -----------------------------------------------------

    #[test]
    fn task_records_start_and_end_commits() {
        let b = brain();
        let id = b.start_task("horlux", "orion", None, Some("aaa111")).unwrap();
        let t = b.task(id).unwrap().unwrap();
        assert_eq!((t.outcome.as_str(), t.start_commit.as_deref(), t.finished_at.is_none()), ("RUNNING", Some("aaa111"), true));

        b.finish_task(id, "DONE", Some("sess-1"), Some("bbb222")).unwrap();
        let t = b.task(id).unwrap().unwrap();
        assert_eq!((t.outcome.as_str(), t.session_id.as_deref(), t.end_commit.as_deref()), ("DONE", Some("sess-1"), Some("bbb222")));
        assert!(t.finished_at.is_some());
    }

    #[test]
    fn task_input_is_validated() {
        let b = brain();
        assert!(b.start_task("", "orion", None, None).is_err());
        assert!(b.start_task("horlux", " ", None, None).is_err());
        let id = b.start_task("horlux", "orion", None, None).unwrap();
        assert!(b.finish_task(id, "RUNNING", None, None).is_err());
        assert!(b.finish_task(id, "feito", None, None).is_err());
        assert!(b.finish_task(999, "DONE", None, None).is_err());
    }

    #[test]
    fn finish_keeps_an_existing_session_id() {
        let b = brain();
        let id = b.start_task("horlux", "orion", Some("original"), None).unwrap();
        b.finish_task(id, "DONE", Some("outra"), None).unwrap();
        assert_eq!(b.task(id).unwrap().unwrap().session_id.as_deref(), Some("original"));
    }

    #[test]
    fn a_new_task_closes_the_orphan_of_the_same_agent_only() {
        let b = brain();
        let morta = b.start_task("horlux", "orion", None, None).unwrap();
        let outra = b.start_task("horlux", "nova", None, None).unwrap();
        let viva = b.start_task("horlux", "orion", None, None).unwrap();
        assert_eq!(b.task(morta).unwrap().unwrap().outcome, "ERROR", "execução anterior que não terminou");
        assert_eq!(b.task(outra).unwrap().unwrap().outcome, "RUNNING", "outro agente não é afetado");
        assert_eq!(b.task(viva).unwrap().unwrap().outcome, "RUNNING");
    }

    #[test]
    fn verifications_are_linked_to_their_task() {
        let b = brain();
        let t1 = b.start_task("app", "orion", None, None).unwrap();
        let t2 = b.start_task("app", "nova", None, None).unwrap();
        let v1 = b.add_verification(&NewVerification { task_id: Some(t1), ..ver("app", "PASS") }).unwrap();
        b.add_verification(&NewVerification { task_id: Some(t2), ..ver("app", "FAIL") }).unwrap();
        b.add_verification(&ver("app", "PASS")).unwrap();

        let of_t1 = b.verifications_of_task(t1).unwrap();
        assert_eq!(of_t1.iter().map(|v| v.id).collect::<Vec<_>>(), vec![v1]);
        assert_eq!(b.verification(v1).unwrap().unwrap().task_id, Some(t1));
        assert!(b.add_verification(&NewVerification { task_id: Some(999), ..ver("app", "PASS") }).is_err(), "tarefa inexistente");
    }

    #[test]
    fn version_three_database_upgrades_to_tasks() {
        let path = temp_db();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        {
            let c = Connection::open(&path).unwrap();
            let tx = Transaction::new_unchecked(&c, TransactionBehavior::Immediate).unwrap();
            migrate_v1(&tx).unwrap();
            migrate_v2(&tx).unwrap();
            migrate_v3(&tx).unwrap();
            tx.pragma_update(None, "user_version", 3).unwrap();
            tx.execute(
                "INSERT INTO verifications (project, type, command, status) VALUES ('app', 'UNIT', 'cargo test', 'PASS')",
                [],
            )
            .unwrap();
            tx.commit().unwrap();
        }
        let b = Brain::open(&path).unwrap();
        assert_eq!(user_version(&b), MIGRATIONS.len() as i64);
        let v = b.verification(1).unwrap().unwrap();
        assert_eq!((v.command.as_str(), v.task_id), ("cargo test", None), "dado antigo intacto, sem tarefa");
        let id = b.start_task("app", "orion", None, None).unwrap();
        assert_eq!(id, 1);
    }

    #[test]
    fn agents_start_and_finish_tasks_at_the_same_time() {
        let path = temp_db();
        let b = Brain::open(&path).unwrap();
        let handles: Vec<_> = (0..6)
            .map(|t| {
                let path = path.clone();
                std::thread::spawn(move || {
                    let b = Brain::open(&path).unwrap();
                    let agent = format!("agente-{t}");
                    for _ in 0..8 {
                        let id = b.start_task("app", &agent, None, Some("abc")).unwrap();
                        b.add_verification(&NewVerification { task_id: Some(id), ..ver("app", "PASS") }).unwrap();
                        b.finish_task(id, "DONE", None, Some("def")).unwrap();
                    }
                })
            })
            .collect();
        for h in handles {
            h.join().unwrap();
        }
        let tasks: i64 = b.conn.query_row("SELECT COUNT(*) FROM tasks WHERE outcome = 'DONE'", [], |r| r.get(0)).unwrap();
        let running: i64 = b.conn.query_row("SELECT COUNT(*) FROM tasks WHERE outcome = 'RUNNING'", [], |r| r.get(0)).unwrap();
        let linked: i64 = b.conn.query_row("SELECT COUNT(*) FROM verifications WHERE task_id IS NOT NULL", [], |r| r.get(0)).unwrap();
        assert_eq!((tasks, running, linked), (48, 0, 48));
    }
}
