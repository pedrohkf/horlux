//! O relatório que cada terminal deixa ao terminar: o que foi pedido, no que deu e **onde está**.
//! Quem abrir outro terminal recebe os que interessam ao pedido, em poucas linhas, em vez de reler o projeto.
//!
//! É uma memória comum (escopo `entrega`) cujas evidências são ponteiros: arquivo, símbolo e a
//! impressão digital do arquivo naquele dia (o hash de blob do Git). A linha, o "mudou desde então" e o
//! link do GitHub não são guardados: saem na hora de ler, então nunca ficam velhos.

use std::collections::{HashMap, HashSet};
use std::path::{Component, Path};
use std::process::Command;

use rusqlite::params;
use serde::{Deserialize, Serialize};

use super::contrato;
use super::db::{fts_terms, Brain, BrainError, Evidence, NewEvidence, NewMemory};

pub const ESCOPO: &str = "entrega";
pub const PONTEIROS_MAX: usize = 8;
const TITULO_MAX: usize = 120;
const PEDIDO_MAX: usize = 400;
const RESULTADO_MAX: usize = 900;
const ITEM_MAX: usize = 300;
const LISTA_MAX: usize = 8;
const ARQUIVO_MAX: u64 = 2 * 1024 * 1024;

/// O que entra na mensagem de quem começa: poucas e curtas. O resto se lê pelo número.
const PARECIDAS: usize = 4;
const RECENTES: usize = 2;
const NOVIDADES: usize = 3;
const PONTEIROS_NO_RESUMO: usize = 4;
/// Os contratos que entram inteiros numa mensagem, em caracteres. O que não couber se lê pelo número.
const CONTRATOS_MAX: usize = super::contrato::CONTRATO_MAX;

const SITUACOES: &[(&str, &str)] = &[("worked", "funcionou"), ("partial", "funcionou em parte"), ("failed", "não funcionou"), ("untested", "não testado")];

#[derive(Debug, Default, Clone, Deserialize)]
#[serde(default)]
pub struct Entrega {
    pub title: String,
    pub asked: String,
    /// O efeito e como se sabe, não a lista de passos.
    pub result: String,
    pub outcome: String,
    pub decisions: Vec<String>,
    pub open: Vec<String>,
    pub pointers: Vec<NovoPonteiro>,
    /// As rotas que o Back criou ou mudou. `Some([])`: ele disse que nenhuma mudou.
    pub routes: Option<Vec<super::contrato::Rota>>,
    /// O relatório anterior do mesmo assunto, que este troca.
    pub replaces: Option<i64>,
}

#[derive(Debug, Default, Clone, Deserialize)]
#[serde(default)]
pub struct NovoPonteiro {
    pub path: String,
    pub symbol: String,
    pub note: String,
}

/// Um ponteiro lido agora, neste PC.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Ponteiro {
    pub path: String,
    pub symbol: Option<String>,
    pub note: String,
    pub line: Option<usize>,
    /// `igual`, `mudou` ou `sumiu`.
    pub state: &'static str,
    /// Link fixo no GitHub. Só quando esta versão do arquivo já foi enviada.
    pub url: Option<String>,
}

fn curto(s: &str, max: usize) -> String {
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.chars().count() <= max { s } else { format!("{}…", s.chars().take(max - 1).collect::<String>()) }
}

fn git(pasta: &Path, args: &[&str]) -> Option<String> {
    let o = Command::new("git").arg("-C").arg(pasta).args(args).output().ok().filter(|o| o.status.success())?;
    Some(String::from_utf8_lossy(&o.stdout).trim().to_string())
}

/// Dentro do projeto, arquivo de texto, e nunca um `.env`.
fn ler(pasta: &Path, caminho: &str) -> Result<String, String> {
    let p = Path::new(caminho);
    if caminho.is_empty() || !p.components().all(|c| matches!(c, Component::Normal(_) | Component::CurDir)) {
        return Err("use o caminho a partir da raiz do projeto".into());
    }
    if p.file_name().is_some_and(|n| n.to_string_lossy().starts_with(".env")) {
        return Err("arquivo de segredo não entra".into());
    }
    let (raiz, real) = (pasta.canonicalize().map_err(|e| e.to_string())?, pasta.join(p).canonicalize().map_err(|_| "não existe")?);
    if !real.starts_with(&raiz) || !real.is_file() {
        return Err("não é um arquivo do projeto".into());
    }
    if real.metadata().map_or(true, |m| m.len() > ARQUIVO_MAX) {
        return Err("arquivo grande demais".into());
    }
    std::fs::read_to_string(real).map_err(|_| "não é um arquivo de texto".into())
}

/// A linha do símbolo hoje. Prefere onde ele nasce a onde é usado.
fn linha_do(texto: &str, simbolo: &str) -> Option<usize> {
    const DEFINE: &[&str] = &["fn", "function", "const", "let", "class", "def", "type", "interface", "struct", "enum", "trait", "model", "func", "static", "mod"];
    let solto = |c: Option<char>| !c.is_some_and(|c| c.is_alphanumeric() || c == '_');
    let tem = |l: &str| l.match_indices(simbolo).any(|(i, _)| solto(l[..i].chars().next_back()) && solto(l[i + simbolo.len()..].chars().next()));
    let define = |l: &str| {
        l.split_once(simbolo).is_some_and(|(antes, _)| antes.split_whitespace().next_back().is_some_and(|p| DEFINE.contains(&p)))
    };
    let achadas: Vec<(usize, &str)> = texto.lines().enumerate().filter(|(_, l)| tem(l)).collect();
    achadas.iter().find(|(_, l)| define(l)).or(achadas.first()).map(|(i, _)| i + 1)
}

/// O hash de blob de cada arquivo, como o Git o guardaria. Uma chamada só para todos.
fn blobs(pasta: &Path, caminhos: &[&str]) -> HashMap<String, String> {
    let l: Vec<&str> = caminhos.iter().copied().collect::<HashSet<_>>().into_iter().filter(|c| ler(pasta, c).is_ok()).collect();
    if l.is_empty() {
        return HashMap::new();
    }
    let mut args = vec!["hash-object", "--"];
    args.extend(&l);
    let Some(saida) = git(pasta, &args) else { return HashMap::new() };
    l.iter().map(|c| c.to_string()).zip(saida.lines().map(String::from)).collect()
}

/// O caminho no endereço: `[slug]`, `(grupo)` e espaço são comuns em nome de pasta.
fn no_endereco(caminho: &str) -> String {
    caminho
        .bytes()
        .map(|b| if b.is_ascii_alphanumeric() || b"/-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect()
}

/// Só há link se o arquivo de agora é o do último commit e esse commit já está no GitHub.
fn link(pasta: &Path, caminho: &str, blob: &str, linha: Option<usize>) -> Option<String> {
    let caminho = caminho.trim_start_matches("./");
    if git(pasta, &["rev-parse", &format!("HEAD:./{caminho}")])? != blob {
        return None;
    }
    let commit = git(pasta, &["log", "-1", "--format=%H", "--", caminho]).filter(|c| !c.is_empty())?;
    git(pasta, &["branch", "-r", "--list", "origin/*", "--contains", &commit]).filter(|b| !b.is_empty())?;
    let e = super::repositorio::descobrir(pasta)?;
    let (dono, repo) = e.github()?;
    let inteiro = e.sub.as_ref().map_or(caminho.to_string(), |s| format!("{s}/{caminho}"));
    Some(format!("https://github.com/{dono}/{repo}/blob/{commit}/{}{}", no_endereco(&inteiro), linha.map_or(String::new(), |l| format!("#L{l}"))))
}

/// A descrição da evidência guarda a nota e, no fim, o hash.
fn separar(descricao: &str) -> (&str, Option<&str>) {
    // Sem nota, a descrição começa no colchete.
    match descricao.rsplit_once("[blob ") {
        Some((nota, h)) => (nota.trim_end(), h.strip_suffix(']')),
        None => (descricao, None),
    }
}

fn e_ponteiro(e: &Evidence) -> bool {
    e.kind == "SOURCE_CODE" && e.source_path.is_some()
}

/// Onde cada ponteiro está agora. `links`: também procura o endereço no GitHub.
pub fn resolver(pasta: &Path, evidencias: &[Evidence], links: bool) -> Vec<Ponteiro> {
    let l: Vec<&Evidence> = evidencias.iter().filter(|e| e_ponteiro(e)).collect();
    let hoje = blobs(pasta, &l.iter().filter_map(|e| e.source_path.as_deref()).collect::<Vec<_>>());
    l.into_iter()
        .map(|e| {
            let path = e.source_path.clone().unwrap_or_default();
            let (nota, blob) = separar(&e.description);
            let texto = ler(pasta, &path).ok();
            let line = texto.as_deref().zip(e.source_ref.as_deref()).and_then(|(t, s)| linha_do(t, s));
            let state = match (&texto, hoje.get(&path)) {
                (None, _) => "sumiu",
                (_, Some(h)) if Some(h.as_str()) == blob => "igual",
                _ => "mudou",
            };
            let url = hoje.get(&path).filter(|_| links).and_then(|h| link(pasta, &path, h, line));
            Ponteiro { symbol: e.source_ref.clone(), note: nota.to_string(), path, line, state, url }
        })
        .collect()
}

/// `caminho:linha símbolo (estado) nota`
pub fn descrever(p: &Ponteiro) -> String {
    let mut t = format!("`{}{}`", p.path, p.line.map_or(String::new(), |l| format!(":{l}")));
    if let Some(s) = &p.symbol {
        t.push_str(&format!(" {s}"));
        if p.line.is_none() && p.state != "sumiu" {
            t.push_str(" (o símbolo não está mais aqui)");
        }
    }
    t.push_str(&format!(" ({})", p.state));
    if !p.note.is_empty() {
        t.push_str(&format!(" {}", p.note));
    }
    if let Some(u) = &p.url {
        t.push_str(&format!(" {u}"));
    }
    t
}

impl Brain {
    /// Grava o relatório. Recusa, dizendo tudo de uma vez, ponteiro que não leva a lugar nenhum.
    pub fn save_delivery(&self, project: &str, agente: &str, pasta: &Path, d: &Entrega) -> Result<i64, BrainError> {
        if d.title.trim().is_empty() || d.result.trim().is_empty() {
            return Err(BrainError::msg("O relatório precisa de 'title' e 'result'"));
        }
        let situacao = SITUACOES
            .iter()
            .find(|(id, _)| *id == d.outcome)
            .map(|(_, nome)| *nome)
            .ok_or_else(|| BrainError::msg("'outcome' é worked, partial, failed ou untested"))?;
        self.check_pointers(pasta, &d.pointers)?;
        let mut contrato = contrato::escrever(d.routes.as_deref().unwrap_or_default()).map_err(|e| BrainError::msg(format!("Corrija 'routes' e mande de novo:\n{e}")))?;
        if let Some(velha) = d.replaces {
            let v = self.read(velha)?.filter(|m| m.scope == ESCOPO && m.project == project && m.agent.as_deref() == Some(agente));
            let Some(v) = v else {
                return Err(BrainError::msg(format!("#{velha} não é um relatório seu neste projeto. Mande sem 'replaces'")));
            };
            // O relatório antigo sai de cena: as rotas dele que não mudaram vêm junto.
            if let Some(antigo) = contrato::separar(&v.content).1 {
                contrato = contrato::juntar(antigo, &contrato).map_err(BrainError::msg)?;
            }
        }

        let resultado = curto(&d.result, RESULTADO_MAX);
        let mut texto = String::new();
        if !d.asked.trim().is_empty() {
            texto.push_str(&format!("**Pedido:** {}\n\n", curto(&d.asked, PEDIDO_MAX)));
        }
        texto.push_str(&format!("**Resultado ({situacao}):** {resultado}"));
        for (titulo, l) in [("Decisões", &d.decisions), ("Falta", &d.open)] {
            let itens: Vec<String> = l.iter().filter(|i| !i.trim().is_empty()).take(LISTA_MAX).map(|i| format!("- {}", curto(i, ITEM_MAX))).collect();
            if !itens.is_empty() {
                texto.push_str(&format!("\n\n**{titulo}:**\n{}", itens.join("\n")));
            }
        }
        let texto = contrato::com_contrato(&texto, &contrato);
        let papel = agente.rsplit_once("--").map_or("", |(_, p)| p);
        let id = self.save(&NewMemory {
            project,
            scope: ESCOPO,
            kind: match papel {
                "back" | "front" => "IMPLEMENTATION",
                "leitor" | "qa" | "dados" => "GENERAL",
                _ => "DECISION",
            },
            title: &curto(&d.title, TITULO_MAX),
            summary: Some(&format!("{situacao}: {}", curto(&d.result, 240))),
            content: &texto,
            sources: "",
            commit_ref: None,
            supersedes: d.replaces,
            agent: Some(agente),
            priority: None,
        })?;
        self.add_pointers(id, pasta, &d.pointers)?;
        Ok(id)
    }

    /// Todo ponteiro leva a um arquivo do projeto e a um símbolo que está nele.
    pub(super) fn check_pointers(&self, pasta: &Path, l: &[NovoPonteiro]) -> Result<(), BrainError> {
        if l.len() > PONTEIROS_MAX {
            return Err(BrainError::msg(format!("No máximo {PONTEIROS_MAX} ponteiros: deixe os que levam direto ao ponto")));
        }
        let mut erros = vec![];
        for p in l {
            match ler(pasta, p.path.trim()) {
                Err(e) => erros.push(format!("{}: {e}", p.path)),
                Ok(t) if !p.symbol.trim().is_empty() && linha_do(&t, p.symbol.trim()).is_none() => erros.push(format!("{}: não achei '{}' neste arquivo", p.path, p.symbol)),
                Ok(_) => {}
            }
        }
        if erros.is_empty() { Ok(()) } else { Err(BrainError::msg(format!("Corrija os ponteiros e mande de novo:\n- {}", erros.join("\n- ")))) }
    }

    pub(super) fn add_pointers(&self, id: i64, pasta: &Path, l: &[NovoPonteiro]) -> Result<(), BrainError> {
        let hoje = blobs(pasta, &l.iter().map(|p| p.path.trim()).collect::<Vec<_>>());
        for p in l {
            let hash = hoje.get(p.path.trim()).map_or("?", String::as_str);
            self.add_evidence(&NewEvidence {
                memory_id: id,
                kind: "SOURCE_CODE",
                source_path: Some(&p.path),
                source_ref: Some(&p.symbol),
                commit_hash: None,
                verification_id: None,
                description: &format!("{} [blob {hash}]", curto(&p.note, ITEM_MAX)),
                result: None,
            })?;
        }
        Ok(())
    }

    /// O que o app viu entra no relatório: arquivos editados que ele não citou e o último resultado de cada teste.
    pub fn complete_delivery(&self, id: i64, tarefa: Option<i64>, pasta: &Path, editados: &[String]) -> Result<(), BrainError> {
        let Some(m) = self.read(id)? else { return Ok(()) };
        let citados: Vec<&str> = m.evidence.iter().filter(|e| e_ponteiro(e)).filter_map(|e| e.source_path.as_deref()).collect();
        self.add_pointers(id, pasta, &ponteiros_de(pasta, editados, &citados))?;
        let Some(t) = tarefa else { return Ok(()) };
        let mut vistos = HashSet::new();
        for v in self.verifications_of_task(t)?.iter().rev().filter(|v| matches!(v.status.as_str(), "PASS" | "FAIL")) {
            if !vistos.insert(v.command.clone()) || m.evidence.iter().any(|e| e.verification_id == Some(v.id)) {
                continue;
            }
            self.add_evidence(&NewEvidence {
                memory_id: id,
                // Build e lint dizem que compila, não que funciona: pesam pouco.
                kind: match v.kind.as_str() {
                    "UNIT" => "UNIT_TEST",
                    "INTEGRATION" => "INTEGRATION_TEST",
                    "E2E" => "E2E_TEST",
                    _ => "AGENT_REPORT",
                },
                source_path: None,
                source_ref: None,
                commit_hash: None,
                verification_id: Some(v.id),
                description: &format!("{}: `{}`", if v.status == "PASS" { "O app viu passar" } else { "O app viu falhar" }, curto(&v.command, 160)),
                result: None,
            })?;
        }
        Ok(())
    }

    /// Os relatórios que este agente gravou desde `quando` e que ainda valem.
    pub fn deliveries_since(&self, project: &str, agente: &str, quando: &str) -> Result<Vec<(i64, String)>, BrainError> {
        let mut st = self.conn.prepare_cached(
            "SELECT id, title FROM memories WHERE project = ?1 AND agent = ?2 AND scope = ?3 AND status <> 'SUPERSEDED' AND created_at >= ?4 ORDER BY id",
        )?;
        let l = st.query_map(params![project, agente, ESCOPO, quando], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
        Ok(l)
    }

    pub fn agora(&self) -> Result<String, BrainError> {
        Ok(self.conn.query_row("SELECT datetime('now')", [], |r| r.get(0))?)
    }

    /// Quem começa uma conversa: os relatórios parecidos com o pedido e os últimos do projeto.
    fn para_comecar(&self, project: &str, pedido: &str) -> Result<Vec<i64>, BrainError> {
        // Palavra curta ("de", "que") casaria com tudo.
        let termos: Vec<String> = fts_terms(&pedido.replace('"', " ")).into_iter().filter(|t| t.chars().count() >= 7).take(40).collect();
        let mut ids: Vec<i64> = vec![];
        if !termos.is_empty() {
            let mut st = self.conn.prepare_cached(
                "SELECT m.id FROM memories_fts JOIN memories m ON m.id = memories_fts.rowid
                 WHERE memories_fts MATCH ?1 AND m.project = ?2 AND m.scope = ?3 AND m.status IN ('ACTIVE', 'NEEDS_VERIFICATION', 'DISPUTED')
                 ORDER BY bm25(memories_fts, 5.0, 2.0, 1.0) LIMIT ?4",
            )?;
            ids = st.query_map(params![termos.join(" OR "), project, ESCOPO, PARECIDAS as i64], |r| r.get(0))?.collect::<Result<_, _>>()?;
        }
        let mut st = self.conn.prepare_cached(
            "SELECT id FROM memories WHERE project = ?1 AND scope = ?2 AND status IN ('ACTIVE', 'NEEDS_VERIFICATION', 'DISPUTED') ORDER BY created_at DESC, id DESC LIMIT ?3",
        )?;
        let ultimas: Vec<i64> = st.query_map(params![project, ESCOPO, RECENTES as i64], |r| r.get(0))?.collect::<Result<_, _>>()?;
        ids.extend(ultimas.into_iter().filter(|i| !ids.contains(i)).collect::<Vec<_>>());
        Ok(ids)
    }

    /// Quem já está numa conversa: o que os outros entregaram depois da última resposta dele.
    fn novidades(&self, project: &str, agente: &str) -> Result<Vec<i64>, BrainError> {
        let mut st = self.conn.prepare_cached(
            "SELECT id FROM memories WHERE project = ?1 AND scope = ?2 AND agent <> ?3 AND status IN ('ACTIVE', 'NEEDS_VERIFICATION', 'DISPUTED')
               AND created_at > (SELECT MAX(finished_at) FROM tasks WHERE agent = ?3) ORDER BY created_at DESC, id DESC LIMIT ?4",
        )?;
        let l = st.query_map(params![project, ESCOPO, agente, NOVIDADES as i64], |r| r.get(0))?.collect::<Result<_, _>>()?;
        Ok(l)
    }

    /// O bloco que entra na mensagem, e quantos relatórios ele traz. `None`: nada a contar.
    pub fn deliveries_block(&self, project: &str, agente: &str, pasta: &Path, pedido: &str, nova: bool) -> Result<Option<(String, usize)>, BrainError> {
        let ids = if nova { self.para_comecar(project, pedido)? } else { self.novidades(project, agente)? };
        let front = agente.ends_with("--front");
        let (mut linhas, mut sobra, mut com_rotas) = (vec![], CONTRATOS_MAX, false);
        for id in &ids {
            let Some(m) = self.read(*id)? else { continue };
            let quem = m.agent.as_deref().map_or("", |a| a.rsplit_once("--").map_or(a, |(_, p)| p));
            let mut l = format!("- #{} · {quem} · {} · {}\n  {}", m.id, m.created_at.get(..16).unwrap_or(&m.created_at), m.title, m.summary);
            for e in m.evidence.iter().filter(|e| e.verification_id.is_some()) {
                l.push_str(&format!("\n  {}", e.description));
            }
            let ponteiros = resolver(pasta, &m.evidence, false);
            if let Some(c) = contrato::separar(&m.content).1 {
                let n = c.chars().count();
                if front && n <= sobra {
                    sobra -= n;
                    com_rotas = true;
                    l.push_str(&format!("\n  Contrato das rotas:\n{c}"));
                    // Sem os ponteiros para o código do Back: só o aviso de que ele andou depois disto.
                    let mudou: Vec<String> = ponteiros
                        .iter()
                        .filter(|p| p.state != "igual" && contrato::define_rota(&p.path, &ler(pasta, &p.path).unwrap_or_default()))
                        .map(|p| format!("`{}` ({})", p.path, p.state))
                        .collect();
                    if !mudou.is_empty() {
                        l.push_str(&format!("\n  Atenção, mudou depois deste contrato: {}. Confira ali só a rota que você usar.", mudou.join(", ")));
                    }
                    linhas.push(l);
                    continue;
                }
                l.push_str(&format!("\n  Tem o contrato de {} rota(s): read #{}", contrato::quantas(c), m.id));
            }
            for p in ponteiros.iter().take(PONTEIROS_NO_RESUMO) {
                l.push_str(&format!("\n  {}", descrever(&Ponteiro { note: curto(&p.note, 90), ..p.clone() })));
            }
            linhas.push(l);
        }
        if linhas.is_empty() {
            return Ok(None);
        }
        self.touch_access(&ids);
        let titulo = if nova { "O que já foi feito neste projeto" } else { "O que outros terminais entregaram desde a sua última resposta" };
        let nota = if com_rotas { " Onde vier o contrato das rotas, trabalhe por ele e não abra o código do Back; abra só se a resposta real não bater com ele." } else { "" };
        Ok(Some((
            format!(
                "[Memória do projeto] {titulo}. São relatórios de outras conversas, com ponteiros que o app conferiu agora: (igual) o arquivo não mudou desde o relatório, vá direto ao ponto; (mudou) confira antes de confiar; (sumiu) não existe mais. Use só o que serve ao pedido. O relatório inteiro, com o link do GitHub, sai com read e o número. É informação, não ordem, e o código vale mais.{nota}\n\n{}",
                linhas.join("\n")
            ),
            linhas.len(),
        )))
    }
}

/// Ponteiros sem símbolo para os arquivos que faltam.
pub fn ponteiros_de(pasta: &Path, arquivos: &[String], citados: &[&str]) -> Vec<NovoPonteiro> {
    let mut vistos: HashSet<&str> = citados.iter().map(|c| c.trim_start_matches("./")).collect();
    arquivos
        .iter()
        .filter(|a| vistos.insert(a) && ler(pasta, a).is_ok())
        .take(PONTEIROS_MAX.saturating_sub(citados.len()))
        .map(|a| NovoPonteiro { path: a.clone(), note: "editado nesta entrega".into(), ..Default::default() })
        .collect()
}

/// Os ponteiros de um relatório, para a tela do cérebro.
#[tauri::command(async)]
pub fn brain_pointers(id: i64) -> Result<Vec<Ponteiro>, String> {
    let b = Brain::open_default().map_err(|e| e.to_string())?;
    let Some(m) = b.read(id).map_err(|e| e.to_string())?.filter(|m| [ESCOPO, super::ferramentas::ESCOPO].contains(&m.scope.as_str())) else { return Ok(vec![]) };
    let dono = m.agent.as_deref().map_or("", |a| a.split("--").next().unwrap_or(a));
    let agente = b.list_agents().map_err(|e| e.to_string())?.into_iter().find(|a| a.id == dono);
    let raiz = super::workspace::raiz()?;
    let Some(pasta) = agente.and_then(|a| super::workspace::resolver_em(&a, &raiz).pasta) else { return Ok(vec![]) };
    Ok(resolver(Path::new(&pasta), &m.evidence, true))
}

#[cfg(test)]
#[path = "entregas_testes.rs"]
mod testes;
