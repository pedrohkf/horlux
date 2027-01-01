//! Relatório de conclusão de tarefa (`finish_task` no MCP). O agente entrega,
//! uma vez, o que o ambiente não mostra: decisões, limitações e as afirmações
//! que valem virar memória. O harness confere o relatório contra o que ele
//! mesmo observou (testes, arquivos) e nunca aceita a palavra do agente como
//! resultado de teste: sem execução observada, vira `AGENT_REPORT` inconclusivo.

use serde::{Deserialize, Serialize};

use super::db::{Brain, BrainError, NewEvidence, NewMemory, Task, TYPES};

const MAX_ITEMS: usize = 50;
const MAX_CLAIMS: usize = 10;
const MAX_TEXT: usize = 4000;

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Report {
    /// O que foi implementado, em poucas linhas.
    pub summary: String,
    pub files: Vec<String>,
    pub decisions: Vec<String>,
    pub contracts: Vec<String>,
    pub tests: Vec<DeclaredTest>,
    pub limitations: Vec<String>,
    /// Afirmações que valem virar memória.
    pub claims: Vec<Claim>,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct DeclaredTest {
    pub command: String,
    /// "passed" ou "failed", como o agente declara.
    pub result: String,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Claim {
    pub title: String,
    pub content: String,
    /// Um dos tipos de memória; padrão `GENERAL`.
    #[serde(rename = "type")]
    pub kind: String,
    pub scope: String,
    pub sources: Vec<String>,
    /// Comando de teste que sustenta esta afirmação. Só conta se o harness o observou.
    pub verified_by: String,
}

#[derive(Debug, Default)]
pub struct Outcome {
    pub memories: Vec<i64>,
    /// Divergências e avisos da conferência, uma frase cada.
    pub notes: Vec<String>,
}

fn norm(cmd: &str) -> String {
    cmd.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn evidence_kind(verification_kind: &str) -> Option<&'static str> {
    match verification_kind {
        "UNIT" => Some("UNIT_TEST"),
        "INTEGRATION" => Some("INTEGRATION_TEST"),
        "E2E" => Some("E2E_TEST"),
        // Build e lint dizem que compila ou segue o estilo, não que o comportamento é o afirmado.
        _ => None,
    }
}

fn validate(r: &Report) -> Result<(), BrainError> {
    if r.summary.trim().is_empty() {
        return Err(BrainError::msg("O relatório precisa de 'summary'"));
    }
    let too_long = |s: &str| s.chars().count() > MAX_TEXT;
    let lists = [&r.files, &r.decisions, &r.contracts, &r.limitations];
    if lists.iter().any(|l| l.len() > MAX_ITEMS || l.iter().any(|s| too_long(s))) || r.tests.len() > MAX_ITEMS {
        return Err(BrainError::msg(format!("Listas passam de {MAX_ITEMS} itens ou itens passam de {MAX_TEXT} caracteres")));
    }
    if too_long(&r.summary) || r.claims.len() > MAX_CLAIMS {
        return Err(BrainError::msg(format!("No máximo {MAX_CLAIMS} afirmações, e textos de até {MAX_TEXT} caracteres")));
    }
    for c in &r.claims {
        if c.title.trim().is_empty() || c.content.trim().is_empty() {
            return Err(BrainError::msg("Cada afirmação precisa de 'title' e 'content'"));
        }
        if !c.kind.is_empty() && !TYPES.contains(&c.kind.as_str()) {
            return Err(BrainError::msg(format!("Tipo '{}' inválido. Use: {}", c.kind, TYPES.join(", "))));
        }
    }
    Ok(())
}

/// Confere o relatório com o observado e registra memórias e evidências.
/// `observed_files`: o que o Git mostrou mudado desde o começo da tarefa.
/// `None` quando não deu para observar (fora de um repositório).
pub fn process(brain: &Brain, task: &Task, agent: &str, report: &Report, observed_files: Option<&[String]>) -> Result<Outcome, BrainError> {
    validate(report)?;
    let mut out = Outcome::default();

    // Arquivos: o que o agente diz ter mexido precisa ter aparecido no Git.
    match observed_files {
        Some(seen) => {
            for f in &report.files {
                let f = f.trim();
                if !f.is_empty() && !seen.iter().any(|s| s == f || s.ends_with(&format!("/{f}"))) {
                    out.notes.push(format!("Arquivo '{f}' declarado, mas nenhuma alteração dele foi observada."));
                }
            }
        }
        None if !report.files.is_empty() => out.notes.push("Arquivos não conferidos: o Git não está disponível nesta pasta.".into()),
        None => {}
    }

    // Testes: só vale o que o harness viu rodar.
    let observed = brain.verifications_of_task(task.id)?;
    for t in &report.tests {
        let cmd = norm(&t.command);
        match observed.iter().rev().find(|v| norm(&v.command) == cmd) {
            None => out.notes.push(format!("Teste `{cmd}` declarado '{}', mas o harness não o viu rodar: não conta como resultado.", t.result)),
            Some(v) => {
                let declared_ok = t.result.eq_ignore_ascii_case("passed");
                if declared_ok != (v.status == "PASS") {
                    out.notes.push(format!("Teste `{cmd}`: declarado '{}', observado {}. Vale o observado.", t.result, v.status));
                }
            }
        }
    }

    // Afirmações viram memórias; a evidência vem do que foi observado.
    for c in &report.claims {
        let sources = c.sources.iter().map(|s| s.trim()).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(",");
        let id = brain.save(&NewMemory {
            project: &task.project,
            scope: if c.scope.trim().is_empty() { "general" } else { c.scope.trim() },
            kind: if c.kind.is_empty() { "GENERAL" } else { &c.kind },
            title: &c.title,
            summary: None,
            content: &c.content,
            sources: &sources,
            commit_ref: task.end_commit.as_deref(),
            supersedes: None,
            agent: Some(agent),
            priority: None,
        })?;
        out.memories.push(id);

        let by = norm(&c.verified_by);
        if by.is_empty() {
            continue;
        }
        match observed.iter().rev().find(|v| norm(&v.command) == by) {
            Some(v) => match evidence_kind(&v.kind) {
                Some(kind) => {
                    brain.add_evidence(&NewEvidence {
                        memory_id: id,
                        kind,
                        source_path: None,
                        source_ref: None,
                        commit_hash: None,
                        verification_id: Some(v.id),
                        description: &format!("Execução observada pelo harness: `{by}`"),
                        result: None,
                    })?;
                }
                None => out.notes.push(format!("#{id}: `{by}` é {} e não sustenta uma afirmação sobre comportamento.", v.kind.to_lowercase())),
            },
            None => {
                brain.add_evidence(&NewEvidence {
                    memory_id: id,
                    kind: "AGENT_REPORT",
                    source_path: None,
                    source_ref: None,
                    commit_hash: None,
                    verification_id: None,
                    description: &format!("O agente diz que `{by}` sustenta isto, mas o harness não viu essa execução"),
                    result: Some("INCONCLUSIVE"),
                })?;
                out.notes.push(format!("#{id}: `{by}` não foi observado; a memória ficou sem verificação."));
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brain::db::NewVerification;

    fn db() -> (Brain, Task) {
        let dir = std::env::temp_dir().join(format!("horlux-rel-{}-{}", std::process::id(), std::thread::current().name().unwrap_or("t").replace("::", "_")));
        let _ = std::fs::remove_dir_all(&dir);
        let b = Brain::open(&dir.join("brain.db")).unwrap();
        let id = b.start_task("app", "orion", None, Some("aaaaaaa")).unwrap();
        let t = b.task(id).unwrap().unwrap();
        (b, t)
    }

    fn obs(b: &Brain, t: &Task, cmd: &str, kind: &str, status: &str) -> i64 {
        let ok = status == "PASS";
        b.add_verification(&NewVerification {
            project: "app",
            kind,
            command: cmd,
            status,
            total_tests: 2,
            passed_tests: if ok { 2 } else { 1 },
            failed_tests: if ok { 0 } else { 1 },
            task_id: Some(t.id),
            ..Default::default()
        })
        .unwrap()
    }

    fn report() -> Report {
        Report { summary: "Fez X".into(), ..Default::default() }
    }

    #[test]
    fn invalid_reports_are_refused() {
        let (b, t) = db();
        assert!(process(&b, &t, "orion", &Report::default(), None).is_err());
        let r = Report { claims: vec![Claim { title: "t".into(), content: "c".into(), kind: "COISA".into(), ..Default::default() }], ..report() };
        assert!(process(&b, &t, "orion", &r, None).is_err());
        let r = Report { claims: vec![Claim::default()], ..report() };
        assert!(process(&b, &t, "orion", &r, None).is_err());
    }

    #[test]
    fn declared_test_without_observation_does_not_count() {
        let (b, t) = db();
        let r = Report { tests: vec![DeclaredTest { command: "cargo test".into(), result: "passed".into() }], ..report() };
        let o = process(&b, &t, "orion", &r, Some(&[])).unwrap();
        assert!(o.notes.iter().any(|n| n.contains("não o viu rodar")));
    }

    #[test]
    fn observed_result_beats_the_declared_one() {
        let (b, t) = db();
        obs(&b, &t, "cargo test", "UNIT", "FAIL");
        let r = Report { tests: vec![DeclaredTest { command: "cargo   test".into(), result: "passed".into() }], ..report() };
        let o = process(&b, &t, "orion", &r, Some(&[])).unwrap();
        assert!(o.notes.iter().any(|n| n.contains("observado FAIL")), "{:?}", o.notes);
    }

    #[test]
    fn files_are_checked_against_git() {
        let (b, t) = db();
        let r = Report { files: vec!["src/a.rs".into(), "src/fantasma.rs".into()], ..report() };
        let seen = vec!["src/a.rs".to_string()];
        let o = process(&b, &t, "orion", &r, Some(&seen)).unwrap();
        assert_eq!(o.notes.len(), 1);
        assert!(o.notes[0].contains("fantasma"));
        let o = process(&b, &t, "orion", &r, None).unwrap();
        assert!(o.notes[0].contains("Git não está disponível"));
    }

    #[test]
    fn claim_becomes_a_memory_linked_to_the_observed_run() {
        let (b, t) = db();
        let v = obs(&b, &t, "cargo test", "UNIT", "PASS");
        let r = Report {
            claims: vec![Claim { title: "Cache de 30s".into(), content: "O catálogo usa cache de 30 segundos".into(), kind: "DECISION".into(), sources: vec!["lib/api.ts".into()], verified_by: "cargo test".into(), ..Default::default() }],
            ..report()
        };
        let o = process(&b, &t, "orion", &r, None).unwrap();
        assert_eq!(o.memories.len(), 1);
        let m = b.read(o.memories[0]).unwrap().unwrap();
        assert_eq!((m.kind.as_str(), m.agent.as_deref(), m.project.as_str()), ("DECISION", Some("orion"), "app"));
        let ev = m.evidence.iter().find(|e| e.verification_id == Some(v)).expect("evidência ligada à execução");
        assert!(ev.verified_at.is_some(), "evidência verificada pelo harness");
        assert!(m.confidence.unwrap() > 0.5);
    }

    #[test]
    fn claim_citing_an_unseen_test_gets_only_an_inconclusive_report() {
        let (b, t) = db();
        let r = Report { claims: vec![Claim { title: "T".into(), content: "C".into(), verified_by: "pytest".into(), ..Default::default() }], ..report() };
        let o = process(&b, &t, "orion", &r, None).unwrap();
        let m = b.read(o.memories[0]).unwrap().unwrap();
        assert!(m.evidence.iter().all(|e| e.verified_at.is_none()));
        assert!(m.evidence.iter().any(|e| e.kind == "AGENT_REPORT" && e.result == "INCONCLUSIVE"));
        assert!(o.notes.iter().any(|n| n.contains("não foi observado")));
    }

    #[test]
    fn build_does_not_back_a_behavior_claim() {
        let (b, t) = db();
        obs(&b, &t, "cargo check", "BUILD", "PASS");
        let r = Report { claims: vec![Claim { title: "T".into(), content: "C".into(), verified_by: "cargo check".into(), ..Default::default() }], ..report() };
        let o = process(&b, &t, "orion", &r, None).unwrap();
        assert!(o.notes.iter().any(|n| n.contains("não sustenta")));
        assert!(b.read(o.memories[0]).unwrap().unwrap().evidence.is_empty());
    }
}
