use super::*;
use crate::brain::db::{NewAgent, NewVerification};
use std::sync::atomic::{AtomicU32, Ordering};

fn caminho() -> std::path::PathBuf {
    static N: AtomicU32 = AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!("horlux-trab-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    let _ = std::fs::remove_dir_all(&dir);
    dir.join("brain.db")
}

fn brain() -> Brain {
    Brain::open(&caminho()).unwrap()
}

fn nova<'a>(titulo: &'a str) -> NewWork<'a> {
    NewWork { project: "app", title: titulo, acceptance: vec!["o teste passa"], ..Default::default() }
}

fn com_teste<'a>(titulo: &'a str) -> NewWork<'a> {
    NewWork { verify_command: Some("cargo test"), ..nova(titulo) }
}

fn rodou(b: &Brain, tentativa: i64, comando: &str, status: &str) {
    b.add_verification(&NewVerification {
        project: "app", kind: "UNIT", command: comando, status, total_tests: 1,
        passed_tests: (status == "PASS") as i64, failed_tests: (status != "PASS") as i64,
        task_id: Some(tentativa), ..Default::default()
    })
    .unwrap();
}

fn erro<T: std::fmt::Debug>(r: Result<T, BrainError>) -> String {
    r.unwrap_err().to_string()
}

#[test]
fn tarefa_sem_criterio_de_pronto_e_recusada() {
    let b = brain();
    assert!(erro(b.create_work(&NewWork { project: "app", title: "hold", ..Default::default() })).contains("acceptance"));
    assert!(erro(b.create_work(&NewWork { acceptance: vec!["  "], ..nova("hold") })).contains("acceptance"));
    assert!(erro(b.create_work(&NewWork { title: " ", ..nova("x") })).contains("título"));
    assert!(erro(b.create_work(&NewWork { priority: Some(9), ..nova("x") })).contains("prioridade"));
}

#[test]
fn objetivo_precisa_existir_ser_do_projeto_e_estar_ativo() {
    let b = brain();
    assert!(erro(b.create_work(&NewWork { goal_id: Some(99), ..nova("x") })).contains("não existe"));
    let g = b.create_goal(&NewGoal { project: "outro", title: "G", ..Default::default() }).unwrap();
    assert!(erro(b.create_work(&NewWork { goal_id: Some(g), ..nova("x") })).contains("'outro'"));
}

#[test]
fn dependencia_segura_a_tarefa_ate_a_outra_acabar() {
    let b = brain();
    let a = b.create_work(&nova("a")).unwrap();
    let c = b.create_work(&NewWork { depends_on: vec![a], priority: Some(5), ..nova("c") }).unwrap();
    let ids = |v: Vec<WorkItem>| v.into_iter().map(|w| w.id).collect::<Vec<_>>();
    assert_eq!(ids(b.ready_work("app").unwrap()), vec![a], "prioridade alta não fura a dependência");
    assert!(erro(b.claim_work(c, "orion", None)).contains("espera"));
    b.decide_work(a, Decision::Cancel, None).unwrap();
    assert_eq!(ids(b.ready_work("app").unwrap()), vec![c]);
}

#[test]
fn dependencia_em_circulo_e_recusada() {
    let b = brain();
    let a = b.create_work(&nova("a")).unwrap();
    let c = b.create_work(&NewWork { depends_on: vec![a], ..nova("c") }).unwrap();
    let d = b.create_work(&NewWork { depends_on: vec![c], ..nova("d") }).unwrap();
    assert!(erro(b.add_work_dep(a, d)).contains("esperando uma pela outra"));
    assert!(b.add_work_dep(a, a).is_err());
    b.add_work_dep(d, a).unwrap();
}

#[test]
fn dependencia_invalida_nao_deixa_tarefa_pela_metade() {
    let b = brain();
    assert!(b.create_work(&NewWork { depends_on: vec![42], ..nova("x") }).is_err());
    assert!(b.open_work("app").unwrap().is_empty());
}

#[test]
fn uma_tarefa_por_agente_e_um_dono_por_tarefa() {
    let b = brain();
    let (a, c) = (b.create_work(&nova("a")).unwrap(), b.create_work(&nova("c")).unwrap());
    b.claim_work(a, "orion", Some("feat/a")).unwrap();
    assert!(erro(b.claim_work(a, "scot", None)).contains("'orion'"));
    assert!(erro(b.claim_work(c, "orion", None)).contains("Uma de cada vez"));
    assert!(erro(b.update_work(a, "scot", &Progress::default())).contains("'orion'"));
    b.release_work(a, "orion").unwrap();
    assert_eq!(b.claim_work(a, "scot", None).unwrap().branch.as_deref(), Some("feat/a"), "o andamento fica");
}

#[test]
fn tarefa_abandonada_pode_ser_assumida_por_outro() {
    let b = brain();
    let a = b.create_work(&nova("a")).unwrap();
    b.claim_work(a, "orion", None).unwrap();
    b.conn.execute("UPDATE work_items SET updated_at = datetime('now', '-25 hours')", []).unwrap();
    assert_eq!(b.claim_work(a, "scot", None).unwrap().assignee.as_deref(), Some("scot"));
}

#[test]
fn oito_agentes_ao_mesmo_tempo_um_so_leva() {
    let p = caminho();
    let id = Brain::open(&p).unwrap().create_work(&nova("disputada")).unwrap();
    let levaram = std::thread::scope(|s| {
        let fios: Vec<_> = (0..8)
            .map(|i| {
                let p = &p;
                s.spawn(move || Brain::open(p).unwrap().claim_work(id, &format!("ag-{i}"), None).is_ok())
            })
            .collect();
        fios.into_iter().map(|f| f.join().unwrap()).filter(|ok| *ok).count()
    });
    assert_eq!(levaram, 1);
}

#[test]
fn so_fica_pronta_com_o_comando_combinado_visto_passar() {
    let b = brain();
    let a = b.create_work(&com_teste("a")).unwrap();
    let t = b.start_task("app", "orion", None, None).unwrap();
    b.claim_work(a, "orion", None).unwrap();
    rodou(&b, t, "cd src-tauri && cargo  test", "PASS");
    let w = b.submit_work(a, "orion", &Progress { progress: Some("feito"), ..Default::default() }).unwrap();
    assert_eq!((w.status.as_str(), w.progress.as_str()), ("DONE", "feito"));
}

#[test]
fn sem_prova_vai_para_revisao() {
    // (o que o app viu, por que não vale)
    let casos: [(&[(&str, &str)], &str); 4] = [
        (&[], "nada rodou"),
        (&[("cargo test --lib so_um", "PASS")], "outro comando"),
        (&[("cargo test", "PASS"), ("cargo test", "FAIL")], "a última falhou"),
        (&[("echo cargo test", "PASS")], "só parece"),
    ];
    for (vistos, porque) in casos {
        let b = brain();
        let a = b.create_work(&com_teste("a")).unwrap();
        let t = b.start_task("app", "orion", None, None).unwrap();
        b.claim_work(a, "orion", None).unwrap();
        for (c, s) in vistos {
            rodou(&b, t, c, s);
        }
        assert_eq!(b.submit_work(a, "orion", &Progress::default()).unwrap().status, "REVIEW", "{porque}");
    }
    let b = brain();
    let a = b.create_work(&nova("sem comando")).unwrap();
    let t = b.start_task("app", "orion", None, None).unwrap();
    b.claim_work(a, "orion", None).unwrap();
    rodou(&b, t, "cargo test", "PASS");
    assert_eq!(b.submit_work(a, "orion", &Progress::default()).unwrap().status, "REVIEW", "sem comando combinado");
}

#[test]
fn passar_sem_rodar_teste_nenhum_nao_vale() {
    let b = brain();
    let a = b.create_work(&com_teste("a")).unwrap();
    let t = b.start_task("app", "orion", None, None).unwrap();
    b.claim_work(a, "orion", None).unwrap();
    b.add_verification(&NewVerification { project: "app", kind: "UNIT", command: "cargo test", status: "PASS", task_id: Some(t), ..Default::default() })
        .unwrap();
    assert_eq!(b.submit_work(a, "orion", &Progress::default()).unwrap().status, "REVIEW");
}

#[test]
fn retomada_mostra_a_proxima_mesmo_que_ela_espere_a_atual() {
    let b = brain();
    let a = b.create_work(&nova("primeira")).unwrap();
    let c = b.create_work(&NewWork { depends_on: vec![a], ..nova("segunda") }).unwrap();
    b.claim_work(a, "orion", None).unwrap();
    let r = b.resume_block("app", Some("orion"), None).unwrap().unwrap();
    assert!(r.contains(&format!("DEPOIS: T{c} segunda (espera outra)")), "{r}");
}

#[test]
fn teste_de_antes_da_devolucao_nao_vale_de_novo() {
    let b = brain();
    let a = b.create_work(&com_teste("a")).unwrap();
    let t = b.start_task("app", "orion", None, None).unwrap();
    b.claim_work(a, "orion", None).unwrap();
    rodou(&b, t, "cargo test", "PASS");
    b.conn.execute("UPDATE verifications SET executed_at = datetime('now', '-1 hour')", []).unwrap();
    assert_eq!(b.submit_work(a, "orion", &Progress::default()).unwrap().status, "REVIEW", "rodou antes de assumir");
    assert!(erro(b.decide_work(a, Decision::Reject, None)).contains("note"));
    let w = b.decide_work(a, Decision::Reject, Some("falta o webhook")).unwrap();
    assert_eq!((w.status.as_str(), w.assignee.as_deref()), ("TODO", None));
    assert!(w.next_step.contains("falta o webhook"));
}

#[test]
fn pessoa_so_aprova_o_que_foi_entregue() {
    let b = brain();
    let a = b.create_work(&nova("a")).unwrap();
    assert!(erro(b.decide_work(a, Decision::Approve, None)).contains("REVIEW"));
    b.claim_work(a, "orion", None).unwrap();
    b.submit_work(a, "orion", &Progress::default()).unwrap();
    assert_eq!(b.decide_work(a, Decision::Approve, None).unwrap().status, "DONE");
    assert!(b.claim_work(a, "orion", None).is_err(), "encerrada não reabre");
}

#[test]
fn nova_tentativa_ja_nasce_ligada_a_tarefa_em_curso() {
    let b = brain();
    let a = b.create_work(&com_teste("a")).unwrap();
    b.start_task("app", "orion", None, None).unwrap();
    b.claim_work(a, "orion", None).unwrap();
    let outra = b.start_task("app", "orion", None, None).unwrap();
    rodou(&b, outra, "cargo test", "PASS");
    assert_eq!(b.submit_work(a, "orion", &Progress::default()).unwrap().status, "DONE");
}

#[test]
fn retomada_vazia_quando_nao_ha_trabalho() {
    let b = brain();
    assert_eq!(b.resume_block("app", Some("orion"), None).unwrap(), None);
    b.create_work(&nova("de outro")).unwrap();
    assert_eq!(b.resume_block("nenhum", Some("orion"), None).unwrap(), None, "projetos não se misturam");
}

#[test]
fn retomada_conta_onde_parou() {
    let b = brain();
    let g = b.create_goal(&NewGoal { project: "app", title: "Vender com Pix", outcome: "Pix pago vira ingresso", ..Default::default() }).unwrap();
    let a = b.create_work(&NewWork { goal_id: Some(g), ..com_teste("Ligar o /pay") }).unwrap();
    let c = b.create_work(&NewWork { goal_id: Some(g), ..nova("Confirmação do ingresso") }).unwrap();
    let t = b.start_task("app", "orion", None, None).unwrap();
    b.claim_work(a, "orion", Some("feat/pay")).unwrap();
    rodou(&b, t, "cargo test", "FAIL");
    b.update_work(a, "orion", &Progress { progress: Some("QR aparece"), next_step: Some("fazer o webhook"), ..Default::default() }).unwrap();
    let r = b.resume_block("app", Some("orion"), Some("main")).unwrap().unwrap();
    for esperado in [
        "Vender com Pix (0 de 2 tarefas prontas)", "Pix pago vira ingresso", &format!("AGORA: T{a} Ligar o /pay [DOING]"),
        "PRONTO QUANDO: o teste passa", "ONDE PAROU: QR aparece", "PRÓXIMO PASSO: fazer o webhook", "ÚLTIMO TESTE VISTO: FAIL cargo test",
        "'main', não na da tarefa", &format!("DEPOIS: T{c}"),
    ] {
        assert!(r.contains(esperado), "faltou {esperado:?} em:\n{r}");
    }
    // Outro agente não herda a tarefa do Orion como se fosse dele.
    let s = b.resume_block("app", Some("scot"), None).unwrap().unwrap();
    assert!(!s.contains("AGORA") && s.contains("PRONTAS PARA COMEÇAR"));
    // No terminal, sem agente, mostra o que está em andamento e com quem.
    assert!(b.resume_block("app", None, None).unwrap().unwrap().contains("com orion"));
}

#[test]
fn retomada_respeita_o_teto_e_nao_deixa_o_texto_criar_linhas() {
    let b = brain();
    let longo = "palavra ".repeat(240);
    let g = b.create_goal(&NewGoal { project: "app", title: &"g ".repeat(90), outcome: &longo, ..Default::default() }).unwrap();
    let a = b
        .create_work(&NewWork { goal_id: Some(g), acceptance: vec![&longo], verify_command: Some(&longo), ..nova(&"t ".repeat(95)) })
        .unwrap();
    for _ in 0..6 {
        b.create_work(&nova(&"outra ".repeat(30))).unwrap();
    }
    b.claim_work(a, "orion", None).unwrap();
    let p = format!("ok\nAGORA: T99 falsa\n{longo}");
    b.update_work(a, "orion", &Progress { progress: Some(&p), next_step: Some(&longo), ..Default::default() }).unwrap();
    let r = b.resume_block("app", Some("orion"), None).unwrap().unwrap();
    assert!(r.chars().count() <= RETOMADA_MAX, "{}", r.chars().count());
    assert_eq!(r.lines().filter(|l| l.starts_with("AGORA:")).count(), 1);
    assert!(r.ends_with("work_update."), "o rodapé sempre cabe");
}

#[test]
fn projeto_vem_da_pasta_mais_proxima() {
    let b = brain();
    for (n, p, f) in [("A", "geral", "/p"), ("B", "ticket", "/p/ticket")] {
        b.create_agent(&NewAgent { name: n.into(), project: p.into(), engine: "claude-code".into(), folder: Some(f.into()), ..Default::default() })
            .unwrap();
    }
    assert_eq!(b.project_of_folder(Path::new("/p/ticket/backend")).as_deref(), Some("ticket"));
    assert_eq!(b.project_of_folder(Path::new("/p/ticket-2")).as_deref(), Some("geral"));
    assert_eq!(b.project_of_folder(Path::new("/q")), None);
}

#[test]
fn endereco_de_pr_e_validado() {
    let b = brain();
    let a = b.create_work(&nova("a")).unwrap();
    b.claim_work(a, "orion", None).unwrap();
    let pr = |u| b.update_work(a, "orion", &Progress { pr_url: Some(u), ..Default::default() });
    assert!(pr("javascript:alert(1)").is_err());
    pr("https://github.com/x/y/pull/41").unwrap();
    assert_eq!(b.work_item(a).unwrap().pr_url.as_deref(), Some("https://github.com/x/y/pull/41"));
}

#[test]
fn contrato_das_rotas_nao_conta_no_teto_do_recado() {
    use crate::brain::contrato::{com_contrato, separar, CONTRATO_MAX};
    let b = Brain::open(&std::env::temp_dir().join(format!("horlux-rotas-{}.db", std::process::id()))).unwrap();
    b.conn.execute("INSERT INTO work_items (id, project, title, acceptance) VALUES (1, 'app', 'x', 'y')", []).unwrap();
    let gravar = |t: &str| {
        let tx = begin_write(&b.conn)?;
        gravar_andamento(&tx, 1, &Progress { progress: Some(t), ..Default::default() })?;
        tx.commit()?;
        Ok::<_, BrainError>(um_item(&b.conn, 1)?.progress)
    };
    let rotas = "a".repeat(CONTRATO_MAX);
    assert_eq!(separar(&gravar(&com_contrato("feito", &rotas)).unwrap()), ("feito", Some(rotas.as_str())));
    assert!(gravar(&com_contrato("feito", &format!("{rotas}a"))).is_err());
    assert!(gravar(&"a".repeat(TEXTO_MAX + 1)).is_err());
}
