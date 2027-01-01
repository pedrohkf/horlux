//! A papelada do time: o que o cliente disse, as regras tiradas disso, as
//! dúvidas e os documentos de cada etapa. Cada coisa tem um dono e uma lista de
//! quem lê, como numa empresa: o desenvolvedor recebe a regra, não a reunião.
//!
//! `raw_notes`, `raw_facts` e `rule_sources` guardam as palavras do cliente e
//! **ficam só neste PC**: não estão em `sincronia::CEREBRO`. O resto sincroniza,
//! então nada aqui copia texto do cliente para as tabelas que viajam.

use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde::{Deserialize, Serialize};

use super::db::{begin_write, Brain, BrainError};
use super::trabalho::WorkItem;

const CRU_MAX: usize = 400_000;
/// Uma página do texto cru, em caracteres: cerca de 5 mil tokens.
pub const PAGINA: usize = 20_000;
/// Até aqui o Analista lê direto: abrir o Leitor custa mais do que o texto (medido com 10 mil).
/// Acima, perto de uma hora de conversa transcrita, o Leitor separa os fatos antes.
pub const CRU_CURTO: usize = 40_000;
const REGRA_MAX: usize = 600;
const DOC_MAX: usize = 12_000;
/// O que o app põe na mesa junto com a tarefa. Passou disso, o agente consulta.
const MESA_MAX: usize = 8_000;
const TRECHO_MIN: usize = 8;

/// RN: regra de negócio. RF: o que o sistema faz. RNF: desempenho, segurança, volume. FORA: o que não entra.
pub const TIPOS_DE_REGRA: &[&str] = &["RN", "RF", "RNF", "FORA"];

/// Documento e quem o escreve.
const DOCUMENTOS: &[(&str, &str)] = &[("escopo", "po"), ("arquitetura", "tl"), ("mercado", "mercado"), ("plano", "solo"), ("plano", "entrevista"), ("visual", "designer")];

/// Valem assim que são gravados: a pessoa já decidiu na conversa.
pub const SEM_APROVACAO: &[&str] = &["plano", "visual"];

pub fn documento_de(papel: &str) -> Option<&'static str> {
    DOCUMENTOS.iter().find(|(_, dono)| *dono == papel).map(|(d, _)| *d)
}

/// Quem lê o quê. `entrevista` é o Analista no terminal dele, que não vê o texto cru do cliente. `regras` aqui é a lista inteira; back e front só recebem as da tarefa deles.
pub fn pode_ler(papel: &str, doc: &str) -> bool {
    match doc {
        "regras" => matches!(papel, "orquestrador" | "analista" | "leitor" | "contexto" | "po" | "tl" | "qa" | "solo" | "entrevista"),
        "escopo" => matches!(papel, "orquestrador" | "analista" | "leitor" | "contexto" | "po" | "tl" | "qa" | "mercado" | "designer" | "solo" | "entrevista"),
        "arquitetura" => matches!(papel, "orquestrador" | "leitor" | "contexto" | "tl" | "qa" | "back" | "front" | "solo" | "entrevista"),
        "mercado" => matches!(papel, "orquestrador" | "leitor" | "po" | "mercado" | "solo" | "entrevista"),
        "plano" => matches!(papel, "orquestrador" | "contexto" | "designer" | "solo" | "entrevista"),
        "visual" => matches!(papel, "orquestrador" | "leitor" | "contexto" | "designer" | "front" | "qa" | "solo" | "entrevista"),
        "cru" => matches!(papel, "analista" | "leitor"),
        _ => false,
    }
}

pub fn migrar_v15(tx: &Transaction) -> rusqlite::Result<()> {
    tx.execute_batch(
        "CREATE TABLE raw_notes (
             id         INTEGER PRIMARY KEY,
             project    TEXT NOT NULL,
             title      TEXT NOT NULL,
             body       TEXT NOT NULL,
             created_at TEXT NOT NULL DEFAULT (datetime('now')),
             read_at    TEXT
         );
         CREATE TABLE raw_facts (
             id     INTEGER PRIMARY KEY,
             raw_id INTEGER NOT NULL REFERENCES raw_notes(id) ON DELETE CASCADE,
             topic  TEXT NOT NULL DEFAULT '',
             text   TEXT NOT NULL,
             quote  TEXT NOT NULL
         );
         CREATE INDEX raw_facts_raw ON raw_facts(raw_id);
         CREATE TABLE rules (
             id          INTEGER PRIMARY KEY,
             project     TEXT NOT NULL,
             code        TEXT NOT NULL,
             kind        TEXT NOT NULL CHECK (kind IN ('RN', 'RF', 'RNF', 'FORA')),
             text        TEXT NOT NULL,
             version     INTEGER NOT NULL DEFAULT 1,
             status      TEXT NOT NULL DEFAULT 'DRAFT' CHECK (status IN ('DRAFT', 'APPROVED', 'SUPERSEDED', 'REMOVED')),
             assumed     INTEGER NOT NULL DEFAULT 0,
             author      TEXT,
             created_at  TEXT NOT NULL DEFAULT (datetime('now')),
             updated_at  TEXT NOT NULL DEFAULT (datetime('now')),
             approved_at TEXT
         );
         CREATE INDEX rules_project ON rules(project, code, version);
         CREATE TABLE rule_sources (
             rule_id INTEGER NOT NULL REFERENCES rules(id) ON DELETE CASCADE,
             fact_id INTEGER NOT NULL REFERENCES raw_facts(id) ON DELETE CASCADE,
             PRIMARY KEY (rule_id, fact_id)
         );
         CREATE TABLE questions (
             id           INTEGER PRIMARY KEY,
             project      TEXT NOT NULL,
             work_item_id INTEGER REFERENCES work_items(id),
             asker        TEXT NOT NULL,
             text         TEXT NOT NULL,
             status       TEXT NOT NULL DEFAULT 'OPEN' CHECK (status IN ('OPEN', 'CLIENT', 'ANSWERED', 'DISMISSED')),
             answer       TEXT NOT NULL DEFAULT '',
             answered_by  TEXT,
             created_at   TEXT NOT NULL DEFAULT (datetime('now')),
             updated_at   TEXT NOT NULL DEFAULT (datetime('now'))
         );
         CREATE INDEX questions_project ON questions(project, status);
         CREATE TABLE docs (
             id          INTEGER PRIMARY KEY,
             project     TEXT NOT NULL,
             kind        TEXT NOT NULL,
             body        TEXT NOT NULL,
             version     INTEGER NOT NULL DEFAULT 1,
             status      TEXT NOT NULL DEFAULT 'DRAFT' CHECK (status IN ('DRAFT', 'APPROVED', 'SUPERSEDED', 'REMOVED')),
             author      TEXT,
             created_at  TEXT NOT NULL DEFAULT (datetime('now')),
             updated_at  TEXT NOT NULL DEFAULT (datetime('now')),
             approved_at TEXT
         );
         CREATE INDEX docs_project ON docs(project, kind, version);
         ALTER TABLE work_items ADD COLUMN rules TEXT;",
    )
}

// ---------------------------------------------------------------- tipos

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Cru {
    pub id: i64,
    pub title: String,
    pub chars: i64,
    pub created_at: String,
    pub read_at: Option<String>,
    pub facts: i64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Regra {
    pub id: i64,
    pub code: String,
    pub kind: String,
    pub text: String,
    pub version: i64,
    pub status: String,
    /// Suposição: não há trecho do cliente que a sustente.
    pub assumed: bool,
    pub approved_at: Option<String>,
    /// O texto aprovado que este rascunho quer trocar.
    pub before: Option<String>,
    /// Trechos do cliente. Só existem no PC em que o texto foi colado.
    pub quotes: Vec<String>,
    pub tasks: Vec<TarefaDaRegra>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TarefaDaRegra {
    pub id: i64,
    pub title: String,
    pub status: String,
    /// Terminou antes da última mudança da regra.
    pub outdated: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Pergunta {
    pub id: i64,
    pub work_item_id: Option<i64>,
    pub asker: String,
    pub text: String,
    pub status: String,
    pub answer: String,
    pub answered_by: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Documento {
    pub id: i64,
    pub kind: String,
    pub body: String,
    pub version: i64,
    pub status: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Painel {
    pub raw: Vec<Cru>,
    pub rules: Vec<Regra>,
    pub questions: Vec<Pergunta>,
    pub docs: Vec<Documento>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct NovoFato {
    pub topic: String,
    pub text: String,
    pub quote: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct NovaRegra {
    /// Preenchido: muda uma regra que já existe.
    pub code: Option<String>,
    pub kind: String,
    pub text: String,
    pub facts: Vec<i64>,
    /// Trechos literais, quando não passou pelo Leitor.
    pub quotes: Vec<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Levantamento {
    /// O texto do cliente de onde saiu. Marca como lido.
    pub raw: Option<i64>,
    pub rules: Vec<NovaRegra>,
    /// Perguntas para levar ao cliente.
    pub questions: Vec<String>,
}

// ---------------------------------------------------------------- texto

/// Uma linha, para o que entra em lista.
fn linha(t: &str) -> String {
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Para comparar trecho com original: sem diferença de caixa, espaço, aspas ou travessão.
pub(super) fn normal(t: &str) -> String {
    let s: String = t
        .chars()
        .filter(|c| !matches!(c, '"' | '“' | '”' | '\'' | '‘' | '’' | '*' | '`'))
        .map(|c| if matches!(c, '–' | '—') { '-' } else { c })
        .collect();
    linha(&s).to_lowercase()
}

fn contem(original_normal: &str, trecho: &str) -> bool {
    let t = normal(trecho);
    t.chars().count() >= TRECHO_MIN && original_normal.contains(&t)
}

/// Os pedaços do original que nenhum trecho cobre: o que pode ter sido pulado.
fn sem_uso(original: &str, trechos: &[String]) -> Vec<String> {
    let trechos: Vec<String> = trechos.iter().map(|t| normal(t)).collect();
    // Uma transcrição pode vir numa linha só: corta também nas frases.
    original
        .lines()
        .flat_map(|l| l.split_inclusive(['.', '?', '!']))
        .map(str::trim)
        .filter(|f| f.chars().count() >= 15)
        .filter(|f| {
            let f = normal(f);
            let f = f.trim_end_matches(['.', '?', '!']);
            !trechos.iter().any(|t| t.contains(f) || f.contains(t.trim_end_matches(['.', '?', '!'])))
        })
        .map(String::from)
        .collect()
}

fn limite(campo: &str, t: &str, max: usize) -> Result<String, BrainError> {
    let t = t.trim();
    let n = t.chars().count();
    if n == 0 || n > max {
        return Err(BrainError::msg(format!("{campo} precisa ter de 1 a {max} caracteres (tem {n})")));
    }
    Ok(t.to_string())
}

pub fn codigos(rules: &str) -> Vec<String> {
    rules.split(',').map(|c| c.trim().to_string()).filter(|c| !c.is_empty()).collect()
}

/// A versão que vale para leitura: a mais nova que não foi trocada nem descartada.
const VIGENTE: &str = "r.status IN ('DRAFT', 'APPROVED') AND r.version = (SELECT MAX(x.version) FROM rules x
    WHERE x.project = r.project AND x.code = r.code AND x.status IN ('DRAFT', 'APPROVED'))";

fn cru(c: &Connection, projeto: &str, id: i64) -> Result<(String, String), BrainError> {
    c.query_row("SELECT title, body FROM raw_notes WHERE id = ?1 AND project = ?2", params![id, projeto], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()?
        .ok_or_else(|| BrainError::msg(format!("O texto C{id} não existe neste projeto (ou está em outro PC)")))
}

fn inserir_pergunta(tx: &Transaction, projeto: &str, tarefa: Option<i64>, quem: &str, texto: &str, status: &str) -> Result<i64, BrainError> {
    let texto = limite("A pergunta", texto, 2000)?;
    tx.execute(
        "INSERT INTO questions (id, project, work_item_id, asker, text, status) VALUES ((SELECT id FROM novo_id_questions), ?1, ?2, ?3, ?4, ?5)",
        params![projeto, tarefa, quem, texto, status],
    )?;
    Ok(tx.last_insert_rowid())
}

/// Os códigos citados existem? Com `aprovadas`, também precisam do sim da pessoa.
pub(super) fn conferir_codigos(c: &Connection, projeto: &str, codigos: &[String], aprovadas: bool) -> Result<(), BrainError> {
    for cod in codigos {
        let status: Option<String> = c
            .query_row(&format!("SELECT r.status FROM rules r WHERE r.project = ?1 AND r.code = ?2 AND {VIGENTE}"), params![projeto, cod], |r| r.get(0))
            .optional()?;
        match status.as_deref() {
            None => return Err(BrainError::msg(format!("A regra {cod} não existe. Use os códigos de doc_read"))),
            Some("DRAFT") if aprovadas => return Err(BrainError::msg(format!("A {cod} ainda espera a aprovação da pessoa: não mande construir antes"))),
            _ => {}
        }
    }
    Ok(())
}

impl Brain {
    // ------------------------------------------------------------ texto do cliente

    pub fn add_raw(&self, project: &str, title: &str, body: &str) -> Result<i64, BrainError> {
        let (project, body) = (limite("O projeto", project, 200)?, limite("O texto", body, CRU_MAX)?);
        let title = match linha(title) {
            t if t.is_empty() => "Respostas do cliente".to_string(),
            t => limite("O título", &t, 200)?,
        };
        self.conn.execute("INSERT INTO raw_notes (project, title, body) VALUES (?1, ?2, ?3)", params![project, title, body])?;
        Ok(self.conn.last_insert_rowid())
    }

    /// Apaga o texto e os trechos tirados dele. As regras ficam, sem o trecho.
    pub fn remove_raw(&self, id: i64) -> Result<(), BrainError> {
        self.conn.execute("DELETE FROM raw_notes WHERE id = ?1", [id])?;
        Ok(())
    }

    /// Uma página do original. Devolve também quantos caracteres ele tem.
    pub fn raw_page(&self, project: &str, id: i64, desde: usize) -> Result<(String, usize), BrainError> {
        let (_, body) = cru(&self.conn, project, id)?;
        Ok((body.chars().skip(desde).take(PAGINA).collect(), body.chars().count()))
    }

    /// Fatos separados pelo Leitor e, junto, o que ele não usou.
    pub fn raw_digest(&self, project: &str, id: i64) -> Result<Option<String>, BrainError> {
        let (titulo, body) = cru(&self.conn, project, id)?;
        let mut st = self.conn.prepare("SELECT id, topic, text, quote FROM raw_facts WHERE raw_id = ?1 ORDER BY topic, id")?;
        let fatos: Vec<(i64, String, String, String)> =
            st.query_map([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect::<Result<_, _>>()?;
        if fatos.is_empty() {
            return Ok(None);
        }
        let mut t = format!("C{id} {titulo}: fatos separados pelo Leitor");
        let mut assunto = None;
        for (f, topico, texto, trecho) in &fatos {
            if assunto != Some(topico) {
                t.push_str(&format!("\n\n[{topico}]"));
                assunto = Some(topico);
            }
            t.push_str(&format!("\nF{f} {texto} — \"{}\"", linha(trecho)));
        }
        let trechos: Vec<String> = fatos.into_iter().map(|f| f.3).collect();
        let sobra = sem_uso(&body, &trechos);
        if !sobra.is_empty() {
            t.push_str("\n\nO Leitor não usou estes pedaços. Confira se algum importa:");
            for s in sobra {
                if t.chars().count() > PAGINA {
                    t.push_str("\n… (há mais: leia o original com raw_read e full)");
                    break;
                }
                t.push_str(&format!("\n- {}", linha(&s)));
            }
        }
        Ok(Some(t))
    }

    /// Grava os fatos cujo trecho existe mesmo no original. Devolve quantos entraram e os recusados.
    pub fn save_facts(&self, project: &str, raw: i64, fatos: &[NovoFato]) -> Result<(usize, Vec<String>), BrainError> {
        let tx = begin_write(&self.conn)?;
        let original = normal(&cru(&tx, project, raw)?.1);
        let (mut n, mut fora) = (0, vec![]);
        for f in fatos {
            if f.text.trim().is_empty() || !contem(&original, &f.quote) {
                fora.push(linha(&f.quote).chars().take(120).collect());
                continue;
            }
            tx.execute(
                "INSERT INTO raw_facts (raw_id, topic, text, quote) VALUES (?1, ?2, ?3, ?4)",
                params![raw, linha(&f.topic), limite("O fato", &linha(&f.text), REGRA_MAX)?, f.quote.trim()],
            )?;
            n += 1;
        }
        tx.commit()?;
        Ok((n, fora))
    }

    /// Textos ainda não levantados: (id, título, caracteres, já tem fatos).
    pub fn pending_raw(&self, project: &str) -> Result<Vec<(i64, String, usize, bool)>, BrainError> {
        let mut st = self.conn.prepare(
            "SELECT id, title, length(body), EXISTS (SELECT 1 FROM raw_facts f WHERE f.raw_id = n.id)
             FROM raw_notes n WHERE project = ?1 AND read_at IS NULL ORDER BY id",
        )?;
        let l = st.query_map([project], |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, i64>(2)? as usize, r.get(3)?)))?.collect::<Result<_, _>>()?;
        Ok(l)
    }

    /// Uma leitura que falhou no meio não deixa fatos pela metade.
    pub fn clear_facts(&self, raw: i64) -> Result<(), BrainError> {
        self.conn.execute("DELETE FROM raw_facts WHERE raw_id = ?1", [raw])?;
        Ok(())
    }

    // ------------------------------------------------------------ regras

    /// O levantamento do Analista, tudo ou nada. Mudar uma regra aprovada cria um rascunho: a
    /// aprovada segue valendo como registro até a pessoa decidir. Devolve os códigos e as perguntas.
    pub fn save_rules(&self, project: &str, autor: &str, l: &Levantamento) -> Result<(Vec<String>, Vec<i64>), BrainError> {
        let tx = begin_write(&self.conn)?;
        let original = l.raw.map(|id| cru(&tx, project, id)).transpose()?.map(|(_, b)| normal(&b));
        let mut codigos = vec![];
        for (i, r) in l.rules.iter().enumerate() {
            let n = i + 1;
            let texto = limite(&format!("Regra {n}: o texto"), &linha(&r.text), REGRA_MAX)?;
            let mut fatos = vec![];
            for f in &r.facts {
                let existe: bool = tx.query_row(
                    "SELECT EXISTS (SELECT 1 FROM raw_facts f JOIN raw_notes n ON n.id = f.raw_id WHERE f.id = ?1 AND n.project = ?2)",
                    params![f, project],
                    |r| r.get(0),
                )?;
                if !existe {
                    return Err(BrainError::msg(format!("Regra {n}: o fato F{f} não existe")));
                }
                fatos.push(*f);
            }
            for q in &r.quotes {
                let (Some(o), Some(raw)) = (&original, l.raw) else {
                    return Err(BrainError::msg("Diga em 'raw' de que texto saíram os trechos"));
                };
                if !contem(o, q) {
                    let q: String = linha(q).chars().take(120).collect();
                    return Err(BrainError::msg(format!("Regra {n}: o trecho \"{q}\" não está no C{raw}. Copie igual ao original")));
                }
                tx.execute("INSERT INTO raw_facts (raw_id, topic, text, quote) VALUES (?1, '', ?2, ?3)", params![raw, texto, q.trim()])?;
                fatos.push(tx.last_insert_rowid());
            }
            let suposta = fatos.is_empty();
            let id = match r.code.as_deref().map(str::trim).filter(|c| !c.is_empty()) {
                Some(code) => {
                    let atual: Option<(i64, String, i64, String, String)> = tx
                        .query_row(
                            &format!("SELECT r.id, r.kind, r.version, r.status, r.text FROM rules r WHERE r.project = ?1 AND r.code = ?2 AND {VIGENTE}"),
                            params![project, code],
                            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
                        )
                        .optional()?;
                    let Some((id, tipo, versao, status, antes)) = atual else {
                        return Err(BrainError::msg(format!("Regra {n}: {code} não existe. Para criar, deixe 'code' vazio")));
                    };
                    codigos.push(code.to_string());
                    if antes == texto {
                        id
                    } else if status == "DRAFT" {
                        tx.execute(
                            "UPDATE rules SET text = ?2, assumed = ?3, updated_at = datetime('now') WHERE id = ?1",
                            params![id, texto, suposta],
                        )?;
                        id
                    } else {
                        inserir_regra(&tx, project, code, &tipo, &texto, versao + 1, suposta, autor)?
                    }
                }
                None => {
                    if !TIPOS_DE_REGRA.contains(&r.kind.as_str()) {
                        return Err(BrainError::msg(format!("Regra {n}: 'kind' precisa ser {}", TIPOS_DE_REGRA.join(", "))));
                    }
                    // O número não volta, nem de regra removida: tarefas antigas ainda a citam.
                    let ultimo: i64 = tx.query_row(
                        "SELECT COALESCE(MAX(CAST(substr(code, length(kind) + 2) AS INTEGER)), 0) FROM rules WHERE project = ?1 AND kind = ?2",
                        params![project, r.kind],
                        |r| r.get(0),
                    )?;
                    let code = format!("{}-{:02}", r.kind, ultimo + 1);
                    let id = inserir_regra(&tx, project, &code, &r.kind, &texto, 1, suposta, autor)?;
                    codigos.push(code);
                    id
                }
            };
            for f in fatos {
                tx.execute("INSERT OR IGNORE INTO rule_sources (rule_id, fact_id) VALUES (?1, ?2)", [id, f])?;
            }
        }
        let mut perguntas = vec![];
        for q in &l.questions {
            perguntas.push(inserir_pergunta(&tx, project, None, autor, q, "CLIENT")?);
        }
        if let Some(raw) = l.raw {
            tx.execute("UPDATE raw_notes SET read_at = datetime('now') WHERE id = ?1", [raw])?;
        }
        tx.commit()?;
        Ok((codigos, perguntas))
    }

    /// Aprova, com o texto corrigido se a pessoa mexeu nele.
    pub fn approve_rule(&self, id: i64, texto: Option<&str>) -> Result<(), BrainError> {
        let tx = begin_write(&self.conn)?;
        let texto = texto.map(|t| limite("A regra", &linha(t), REGRA_MAX)).transpose()?;
        aprovar_regra(&tx, id, texto.as_deref())?;
        tx.commit()?;
        Ok(())
    }

    /// Aprova todos os rascunhos do projeto. Devolve quantos.
    pub fn approve_rules(&self, project: &str) -> Result<usize, BrainError> {
        let tx = begin_write(&self.conn)?;
        let ids: Vec<i64> = {
            let mut st = tx.prepare("SELECT id FROM rules WHERE project = ?1 AND status = 'DRAFT'")?;
            let l = st.query_map([project], |r| r.get(0))?.collect::<Result<_, _>>()?;
            l
        };
        for id in &ids {
            aprovar_regra(&tx, *id, None)?;
        }
        tx.commit()?;
        Ok(ids.len())
    }

    /// Descarta um rascunho (a versão aprovada antes dele volta a valer) ou aposenta uma regra.
    pub fn remove_rule(&self, id: i64) -> Result<(), BrainError> {
        self.conn.execute(
            "UPDATE rules SET status = 'REMOVED', updated_at = datetime('now') WHERE id = ?1 AND status IN ('DRAFT', 'APPROVED')",
            [id],
        )?;
        Ok(())
    }

    pub fn rules(&self, project: &str) -> Result<Vec<Regra>, BrainError> {
        let mut st = self.conn.prepare(&format!(
            "SELECT r.id, r.code, r.kind, r.text, r.version, r.status, r.assumed, r.approved_at,
                    (SELECT x.text FROM rules x WHERE x.project = r.project AND x.code = r.code AND x.status = 'APPROVED' AND x.id <> r.id)
             FROM rules r WHERE r.project = ?1 AND {VIGENTE}
             ORDER BY CASE r.kind WHEN 'RN' THEN 0 WHEN 'RF' THEN 1 WHEN 'RNF' THEN 2 ELSE 3 END, length(r.code), r.code"
        ))?;
        let mut l: Vec<Regra> = st
            .query_map([project], |r| {
                Ok(Regra {
                    id: r.get(0)?,
                    code: r.get(1)?,
                    kind: r.get(2)?,
                    text: r.get(3)?,
                    version: r.get(4)?,
                    status: r.get(5)?,
                    assumed: r.get(6)?,
                    approved_at: r.get(7)?,
                    before: r.get(8)?,
                    quotes: vec![],
                    tasks: vec![],
                })
            })?
            .collect::<Result<_, _>>()?;
        let mut trechos = self.conn.prepare("SELECT f.quote FROM rule_sources s JOIN raw_facts f ON f.id = s.fact_id WHERE s.rule_id = ?1 ORDER BY f.id")?;
        let mut tarefas = self.conn.prepare(
            "SELECT id, title, status, COALESCE(status = 'DONE' AND finished_at < ?3, 0) FROM work_items
             WHERE project = ?1 AND status <> 'CANCELLED' AND area IN ('back', 'front') AND ',' || rules || ',' LIKE '%,' || ?2 || ',%' ORDER BY id",
        )?;
        for r in &mut l {
            r.quotes = trechos.query_map([r.id], |x| x.get(0))?.collect::<Result<_, _>>()?;
            // Só conta como mudança depois da primeira aprovação.
            let mudou = (r.version > 1).then(|| r.approved_at.clone()).flatten();
            r.tasks = tarefas
                .query_map(params![project, r.code, mudou], |x| Ok(TarefaDaRegra { id: x.get(0)?, title: x.get(1)?, status: x.get(2)?, outdated: x.get(3)? }))?
                .collect::<Result<_, _>>()?;
        }
        Ok(l)
    }

    pub fn rule_status(&self, id: i64) -> Result<String, BrainError> {
        Ok(self.conn.query_row("SELECT status FROM rules WHERE id = ?1", [id], |r| r.get(0))?)
    }

    /// Regras da tarefa em que o agente está.
    pub fn rules_of(&self, agente: &str) -> Result<String, BrainError> {
        let l: Option<String> = self
            .conn
            .query_row("SELECT rules FROM work_items WHERE assignee = ?1 AND status = 'DOING' ORDER BY id DESC LIMIT 1", [agente], |r| r.get(0))
            .optional()?
            .flatten();
        Ok(l.unwrap_or_default())
    }

    /// Tudo o que um papel pode ler, junto: é onde o Leitor procura a resposta antes de chamar o Analista.
    pub fn readable_docs(&self, project: &str, papel: &str, da_tarefa: &str) -> Result<String, BrainError> {
        let mut t = String::new();
        for nome in ["regras", "escopo", "arquitetura", "mercado", "visual"] {
            if let Ok(d) = self.read_doc(project, papel, nome, da_tarefa) {
                t.push_str(&d);
                t.push_str("\n\n");
            }
        }
        Ok(t.trim().chars().take(PAGINA).collect())
    }

    /// Alguma regra desta tarefa espera a aprovação da pessoa?
    pub fn rules_waiting(&self, project: &str, rules: &str) -> Result<Vec<String>, BrainError> {
        let citadas = codigos(rules);
        Ok(self.rules(project)?.into_iter().filter(|r| r.status == "DRAFT" && citadas.contains(&r.code)).map(|r| r.code).collect())
    }

    // ------------------------------------------------------------ dúvidas

    pub fn ask(&self, project: &str, tarefa: i64, quem: &str, texto: &str) -> Result<i64, BrainError> {
        let tx = begin_write(&self.conn)?;
        let id = inserir_pergunta(&tx, project, Some(tarefa), quem, texto, "OPEN")?;
        tx.commit()?;
        Ok(id)
    }

    /// Resposta de dentro do time.
    pub fn answer(&self, id: i64, quem: &str, resposta: &str) -> Result<(), BrainError> {
        self.conn.execute(
            "UPDATE questions SET status = 'ANSWERED', answer = ?2, answered_by = ?3, updated_at = datetime('now') WHERE id = ?1",
            params![id, resposta.trim(), quem],
        )?;
        Ok(())
    }

    /// O que o Analista respondeu à última dúvida desta tarefa. Serve a quem volta a ela depois de parar.
    pub fn last_answer(&self, tarefa: i64) -> Result<Option<String>, BrainError> {
        let r: Option<String> =
            self.conn.query_row("SELECT answer FROM questions WHERE work_item_id = ?1 ORDER BY id DESC LIMIT 1", [tarefa], |r| r.get(0)).optional()?;
        Ok(r.filter(|t| !t.is_empty()))
    }

    /// Ninguém do time sabe: vira pergunta para o cliente. `parcial`: o que já dá para dizer a quem perguntou.
    pub fn ask_client(&self, id: i64, texto: &str, parcial: &str) -> Result<(), BrainError> {
        let texto = limite("A pergunta", texto, 2000)?;
        self.conn.execute("UPDATE questions SET status = 'CLIENT', text = ?2, answer = ?3, updated_at = datetime('now') WHERE id = ?1", params![id, texto, parcial.trim()])?;
        Ok(())
    }

    /// O que o cliente respondeu vira texto cru (só neste PC), para o Analista levantar.
    pub fn answer_from_client(&self, id: i64, resposta: &str) -> Result<i64, BrainError> {
        let resposta = limite("A resposta", resposta, CRU_MAX)?;
        let tx = begin_write(&self.conn)?;
        let (projeto, pergunta): (String, String) = tx
            .query_row("SELECT project, text FROM questions WHERE id = ?1 AND status IN ('OPEN', 'CLIENT')", [id], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?
            .ok_or_else(|| BrainError::msg("Esta pergunta já foi respondida"))?;
        tx.execute(
            "INSERT INTO raw_notes (project, title, body) VALUES (?1, ?2, ?3)",
            params![projeto, format!("Resposta à P{id}"), format!("Pergunta: {pergunta}\n\nResposta do cliente: {resposta}")],
        )?;
        let cru = tx.last_insert_rowid();
        // A resposta em si não entra aqui: esta tabela vai para a nuvem.
        tx.execute("UPDATE questions SET status = 'ANSWERED', answered_by = 'cliente', updated_at = datetime('now') WHERE id = ?1", [id])?;
        tx.commit()?;
        Ok(cru)
    }

    pub fn dismiss_question(&self, id: i64) -> Result<(), BrainError> {
        self.conn.execute("UPDATE questions SET status = 'DISMISSED', updated_at = datetime('now') WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn questions(&self, project: &str) -> Result<Vec<Pergunta>, BrainError> {
        let mut st = self.conn.prepare(
            "SELECT id, work_item_id, asker, text, status, answer, answered_by FROM questions
             WHERE project = ?1 AND status <> 'DISMISSED' ORDER BY status = 'ANSWERED', id DESC LIMIT 100",
        )?;
        let l = st
            .query_map([project], |r| {
                Ok(Pergunta { id: r.get(0)?, work_item_id: r.get(1)?, asker: r.get(2)?, text: r.get(3)?, status: r.get(4)?, answer: r.get(5)?, answered_by: r.get(6)? })
            })?
            .collect::<Result<_, _>>()?;
        Ok(l)
    }

    // ------------------------------------------------------------ documentos

    /// O dono grava; cada papel só o seu. Mudar um aprovado cria uma versão nova.
    pub fn write_doc(&self, project: &str, papel: &str, autor: &str, body: &str) -> Result<(String, i64), BrainError> {
        let kind = documento_de(papel).ok_or_else(|| BrainError::msg("Você não é dono de nenhum documento"))?;
        let body = limite("O documento", body, DOC_MAX)?;
        let body = if kind == "mercado" { self.check_research(project, &body)? } else { body };
        let tx = begin_write(&self.conn)?;
        let atual: Option<(i64, i64, String)> = tx
            .query_row(
                "SELECT id, version, status FROM docs WHERE project = ?1 AND kind = ?2 AND status IN ('DRAFT', 'APPROVED') ORDER BY version DESC LIMIT 1",
                params![project, kind],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        let versao = match atual {
            Some((id, v, s)) if s == "DRAFT" => {
                tx.execute("UPDATE docs SET body = ?2, author = ?3, updated_at = datetime('now') WHERE id = ?1", params![id, body, autor])?;
                v
            }
            outro => {
                let v = outro.map_or(1, |(_, v, _)| v + 1);
                tx.execute(
                    "INSERT INTO docs (id, project, kind, body, version, author) VALUES ((SELECT id FROM novo_id_docs), ?1, ?2, ?3, ?4, ?5)",
                    params![project, kind, body, v, autor],
                )?;
                v
            }
        };
        tx.commit()?;
        Ok((kind.into(), versao))
    }

    pub fn approve_doc(&self, id: i64) -> Result<(), BrainError> {
        let tx = begin_write(&self.conn)?;
        tx.execute(
            "UPDATE docs SET status = 'SUPERSEDED', updated_at = datetime('now') WHERE status = 'APPROVED' AND id <> ?1
               AND (project, kind) = (SELECT project, kind FROM docs WHERE id = ?1)",
            [id],
        )?;
        tx.execute("UPDATE docs SET status = 'APPROVED', approved_at = datetime('now'), updated_at = datetime('now') WHERE id = ?1 AND status = 'DRAFT'", [id])?;
        tx.commit()?;
        Ok(())
    }

    pub fn docs(&self, project: &str) -> Result<Vec<Documento>, BrainError> {
        let mut st = self.conn.prepare(
            "SELECT d.id, d.kind, d.body, d.version, d.status, d.updated_at FROM docs d
             WHERE d.project = ?1 AND d.status IN ('DRAFT', 'APPROVED') AND d.version = (SELECT MAX(x.version) FROM docs x
                 WHERE x.project = d.project AND x.kind = d.kind AND x.status IN ('DRAFT', 'APPROVED')) ORDER BY d.kind",
        )?;
        let l = st
            .query_map([project], |r| {
                Ok(Documento { id: r.get(0)?, kind: r.get(1)?, body: r.get(2)?, version: r.get(3)?, status: r.get(4)?, updated_at: r.get(5)? })
            })?
            .collect::<Result<_, _>>()?;
        Ok(l)
    }

    /// Muda sempre que o documento é gravado.
    pub fn doc_stamp(&self, project: &str, kind: &str) -> Result<Option<(i64, String, String)>, BrainError> {
        Ok(self.docs(project)?.into_iter().find(|d| d.kind == kind).map(|d| (d.version, d.updated_at, d.body)))
    }

    /// O que um papel recebe ao pedir um documento ou uma regra. Recusa o que não é dele.
    /// `da_tarefa`: os códigos da tarefa em que ele está.
    pub fn read_doc(&self, project: &str, papel: &str, nome: &str, da_tarefa: &str) -> Result<String, BrainError> {
        let nome = nome.trim();
        if nome == "regras" || TIPOS_DE_REGRA.iter().any(|t| nome.starts_with(&format!("{t}-"))) {
            let minhas = codigos(da_tarefa);
            let tudo = pode_ler(papel, "regras");
            let l: Vec<Regra> = self
                .rules(project)?
                .into_iter()
                .filter(|r| (nome == "regras" || r.code == nome) && (tudo || minhas.contains(&r.code)))
                .collect();
            if l.is_empty() {
                return Err(BrainError::msg(if tudo { "Nada encontrado" } else { "Você só recebe as regras da sua tarefa. Se falta alguma, responda com DÚVIDA:" }));
            }
            return Ok(l.iter().map(linha_da_regra).collect::<Vec<_>>().join("\n"));
        }
        if !pode_ler(papel, nome) || nome == "cru" {
            return Err(BrainError::msg(format!("O documento '{nome}' não é para o seu papel. Se precisa de algo dele, responda com DÚVIDA:")));
        }
        match self.docs(project)?.into_iter().find(|d| d.kind == nome) {
            Some(d) => Ok(format!("{nome} (versão {}, {})\n\n{}", d.version, if d.status == "APPROVED" { "aprovado" } else { "rascunho" }, parte_de(papel, &d.body))),
            None => Err(BrainError::msg(format!("Ainda não há documento '{nome}'"))),
        }
    }

    /// Os papéis que chegam à mesa junto com a tarefa.
    pub fn desk(&self, papel: &str, w: &WorkItem) -> Result<String, BrainError> {
        if papel == "analista" {
            return self.analyst_desk(&w.project);
        }
        if papel == "mercado" {
            return self.research_desk(&w.project);
        }
        let citadas = codigos(&w.rules);
        let todas = self.rules(&w.project)?;
        let (rotulo, minhas): (_, Vec<&Regra>) = match papel {
            "po" | "tl" => ("Regras e requisitos", todas.iter().collect()),
            "qa" => ("Regras para conferir, uma por uma", todas.iter().filter(|r| citadas.contains(&r.code)).collect()),
            "back" | "front" => ("Regras desta tarefa", todas.iter().filter(|r| citadas.contains(&r.code)).collect()),
            _ => return Ok(String::new()),
        };
        let mut t = String::new();
        if !minhas.is_empty() {
            let lista = minhas.iter().map(|r| linha_da_regra(r)).collect::<Vec<_>>().join("\n");
            t = if lista.chars().count() > MESA_MAX {
                format!("{rotulo}: são muitas, leia com doc_read (regras).")
            } else {
                format!("{rotulo}:\n{lista}")
            };
        }
        if matches!(papel, "po" | "tl") {
            t.push_str(&self.com_o_cliente(&w.project)?);
        }
        let outros: Vec<String> = self.docs(&w.project)?.into_iter().map(|d| d.kind).filter(|k| pode_ler(papel, k)).collect();
        if !outros.is_empty() {
            t.push_str(&format!("\n\nDocumentos que você pode ler com doc_read, se precisar: {}.", outros.join(", ")));
        }
        Ok(t.trim().to_string())
    }

    pub fn analyst_desk(&self, project: &str) -> Result<String, BrainError> {
        let mut t = String::from("Textos do cliente por levantar (leia com raw_read):");
        let crus = self.pending_raw(project)?;
        if crus.is_empty() {
            t.push_str(" nenhum.");
        }
        for (id, titulo, n, fatos) in crus {
            t.push_str(&format!("\n- C{id} {titulo} ({n} caracteres{})", if fatos { ", já separado em fatos" } else { "" }));
        }
        let regras = self.rules(project)?;
        if !regras.is_empty() {
            let lista = regras.iter().map(linha_da_regra).collect::<Vec<_>>().join("\n");
            t.push_str("\n\nRegras que já existem:\n");
            t.push_str(&if lista.chars().count() > MESA_MAX { "são muitas, leia com doc_read (regras).".to_string() } else { lista });
        }
        t.push_str(&self.com_o_cliente(project)?);
        Ok(t)
    }

    /// Para ninguém perguntar de novo o que já foi perguntado.
    fn com_o_cliente(&self, project: &str) -> Result<String, BrainError> {
        let l: Vec<String> = self.questions(project)?.into_iter().filter(|q| q.status == "CLIENT").map(|q| format!("- P{}: {}", q.id, linha(&q.text))).collect();
        Ok(if l.is_empty() { String::new() } else { format!("\n\nPerguntas que já estão com o cliente (não repita; trate como em aberto):\n{}", l.join("\n")) })
    }

    pub fn doc_panel(&self, project: &str) -> Result<Painel, BrainError> {
        let mut st = self.conn.prepare(
            "SELECT id, title, length(body), created_at, read_at, (SELECT COUNT(*) FROM raw_facts f WHERE f.raw_id = n.id)
             FROM raw_notes n WHERE project = ?1 ORDER BY id DESC",
        )?;
        let raw = st
            .query_map([project], |r| Ok(Cru { id: r.get(0)?, title: r.get(1)?, chars: r.get(2)?, created_at: r.get(3)?, read_at: r.get(4)?, facts: r.get(5)? }))?
            .collect::<Result<_, _>>()?;
        Ok(Painel { raw, rules: self.rules(project)?, questions: self.questions(project)?, docs: self.docs(project)? })
    }

    /// O documento de requisitos para mostrar ao cliente: só o aprovado, sem código interno de tarefa.
    pub fn requirements_markdown(&self, project: &str) -> Result<String, BrainError> {
        let regras: Vec<Regra> = self.rules(project)?.into_iter().filter(|r| r.status == "APPROVED").collect();
        if regras.is_empty() {
            return Err(BrainError::msg("Aprove ao menos uma regra antes de exportar"));
        }
        let mut t = format!("# Requisitos: {project}\n");
        for (tipo, titulo) in [("RN", "Regras de negócio"), ("RF", "O que o sistema faz"), ("RNF", "Desempenho, segurança e volume"), ("FORA", "Fora do escopo")] {
            let do_tipo: Vec<&Regra> = regras.iter().filter(|r| r.kind == tipo).collect();
            if do_tipo.is_empty() {
                continue;
            }
            t.push_str(&format!("\n## {titulo}\n\n"));
            for r in do_tipo {
                t.push_str(&format!("- **{}:** {}{}\n", r.code, r.text, if r.assumed { " _(suposição, a confirmar)_" } else { "" }));
            }
        }
        let duvidas: Vec<Pergunta> = self.questions(project)?.into_iter().filter(|q| q.status == "CLIENT").collect();
        if !duvidas.is_empty() {
            t.push_str("\n## Perguntas em aberto\n\n");
            for q in duvidas.iter().rev() {
                t.push_str(&format!("- {}\n", linha(&q.text)));
            }
        }
        Ok(t)
    }
}

/// Back não recebe a seção do Front, nem o contrário.
fn parte_de(papel: &str, body: &str) -> String {
    let fora = match papel {
        "back" => "## front",
        "front" => "## back",
        _ => return body.to_string(),
    };
    let mut pular = false;
    let mut l = vec![];
    for linha in body.lines() {
        if linha.starts_with("## ") {
            pular = linha.trim().to_lowercase() == fora;
        }
        if !pular {
            l.push(linha);
        }
    }
    l.join("\n")
}

fn linha_da_regra(r: &Regra) -> String {
    let mut marcas = vec![];
    if r.status == "DRAFT" {
        marcas.push("rascunho");
    }
    if r.assumed {
        marcas.push("suposição");
    }
    let marcas = if marcas.is_empty() { String::new() } else { format!(" ({})", marcas.join(", ")) };
    format!("{}{marcas}: {}", r.code, r.text)
}

#[allow(clippy::too_many_arguments)]
fn inserir_regra(tx: &Transaction, project: &str, code: &str, kind: &str, text: &str, version: i64, assumed: bool, author: &str) -> Result<i64, BrainError> {
    tx.execute(
        "INSERT INTO rules (id, project, code, kind, text, version, assumed, author) VALUES ((SELECT id FROM novo_id_rules), ?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![project, code, kind, text, version, assumed, author],
    )?;
    Ok(tx.last_insert_rowid())
}

fn aprovar_regra(tx: &Transaction, id: i64, texto: Option<&str>) -> Result<(), BrainError> {
    let n = tx.execute(
        "UPDATE rules SET status = 'APPROVED', text = COALESCE(?2, text), approved_at = datetime('now'), updated_at = datetime('now')
         WHERE id = ?1 AND status = 'DRAFT'",
        params![id, texto],
    )?;
    if n == 0 {
        return Err(BrainError::msg("Só um rascunho pode ser aprovado"));
    }
    tx.execute(
        "UPDATE rules SET status = 'SUPERSEDED', updated_at = datetime('now') WHERE status = 'APPROVED' AND id <> ?1
           AND (project, code) = (SELECT project, code FROM rules WHERE id = ?1)",
        [id],
    )?;
    Ok(())
}

// ---------------------------------------------------------------- comandos da tela

fn com<T>(f: impl FnOnce(&Brain) -> Result<T, BrainError>) -> Result<T, String> {
    Brain::open_default().and_then(|b| f(&b)).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn docs_painel(project: String) -> Result<Painel, String> {
    com(|b| b.doc_panel(&project))
}

#[tauri::command(async)]
pub fn docs_guardar_texto(project: String, title: String, body: String) -> Result<i64, String> {
    com(|b| b.add_raw(&project, &title, &body))
}

#[tauri::command(async)]
pub fn docs_apagar_texto(id: i64) -> Result<(), String> {
    com(|b| b.remove_raw(id))
}

#[tauri::command(async)]
pub fn docs_aprovar_regra(id: i64, text: Option<String>) -> Result<(), String> {
    com(|b| b.approve_rule(id, text.as_deref()))
}

#[tauri::command(async)]
pub fn docs_aprovar_regras(project: String) -> Result<usize, String> {
    com(|b| b.approve_rules(&project))
}

#[tauri::command(async)]
pub fn docs_remover_regra(id: i64) -> Result<(), String> {
    com(|b| b.remove_rule(id))
}

#[tauri::command(async)]
pub fn docs_responder(id: i64, answer: String) -> Result<i64, String> {
    com(|b| b.answer_from_client(id, &answer))
}

#[tauri::command(async)]
pub fn docs_dispensar_pergunta(id: i64) -> Result<(), String> {
    com(|b| b.dismiss_question(id))
}

#[tauri::command(async)]
pub fn docs_aprovar(id: i64) -> Result<(), String> {
    com(|b| b.approve_doc(id))
}

/// Grava os requisitos aprovados na pasta Downloads, sem sobrescrever nada. Devolve o caminho.
#[tauri::command(async)]
pub fn docs_exportar(project: String) -> Result<String, String> {
    use std::io::Write;
    let texto = com(|b| b.requirements_markdown(&project))?;
    let dirs = directories::UserDirs::new().ok_or("Não achei a sua pasta de usuário")?;
    let pasta = dirs.download_dir().unwrap_or(dirs.home_dir()).to_path_buf();
    let base = format!("requisitos-{}", super::db::slug(&project));
    for i in 1..1000 {
        let nome = if i == 1 { format!("{base}.md") } else { format!("{base}-{i}.md") };
        let caminho = pasta.join(nome);
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&caminho) {
            Ok(mut f) => {
                f.write_all(texto.as_bytes()).map_err(|e| e.to_string())?;
                return Ok(caminho.to_string_lossy().into_owned());
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(format!("Não consegui gravar em {}: {e}", pasta.display())),
        }
    }
    Err("Já há requisitos demais na pasta Downloads".into())
}

#[cfg(test)]
#[path = "documentos_testes.rs"]
mod testes;
