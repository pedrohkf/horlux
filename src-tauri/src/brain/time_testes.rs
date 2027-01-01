use super::*;
use crate::brain::db::{NewAgent, NewVerification};
use crate::brain::trabalho::{Decision, Progress};
use std::sync::atomic::{AtomicU32, Ordering};

const ORQ: &str = "time--orquestrador";

fn brain() -> Brain {
    static N: AtomicU32 = AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!("horlux-time-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    let _ = std::fs::remove_dir_all(&dir);
    Brain::open(&dir.join("brain.db")).unwrap()
}

fn t(title: &str, area: &str, after: &[usize]) -> TarefaDoPlano {
    TarefaDoPlano { title: title.into(), area: area.into(), acceptance: vec!["ok".into()], after: after.to_vec(), ..Default::default() }
}

fn proxima(b: &Brain) -> Option<i64> {
    b.next_team_work("app", ORQ, &["time--back".into(), "time--front".into()]).unwrap().map(|w| w.id)
}

fn plano(tasks: Vec<TarefaDoPlano>) -> Plano {
    Plano { tasks, ..Default::default() }
}

#[test]
fn front_espera_o_back_e_recebe_o_recado_dele() {
    let b = brain();
    let ids = b.plan_team("app", ORQ, &Plano { goal: "Login".into(), ..plano(vec![t("rota", "back", &[]), t("tela", "front", &[1])]) }).unwrap();
    assert_eq!(proxima(&b), Some(ids[0]));
    b.claim_work(ids[0], "time--back", None).unwrap();
    assert_eq!(proxima(&b), Some(ids[0]), "a que está pela metade vem antes");
    b.submit_work(ids[0], "time--back", &Progress { progress: Some("POST /login pronto"), ..Default::default() }).unwrap();
    assert_eq!(proxima(&b), None, "em revisão ainda segura a próxima");
    b.decide_work(ids[0], Decision::Approve, None).unwrap();
    assert_eq!(proxima(&b), Some(ids[1]));
    let r = b.handoffs(ids[1]).unwrap();
    assert_eq!((r.len(), r[0].progress.as_str()), (1, "POST /login pronto"));
    assert!(b.work_item(ids[0]).unwrap().goal_id.is_some());
}

#[test]
fn plano_errado_nao_deixa_nada_gravado() {
    let b = brain();
    let erro = |p: Plano| b.plan_team("app", ORQ, &p).unwrap_err().to_string();
    assert!(erro(plano(vec![t("a", "back", &[]), t("b", "banco", &[])])).contains("area"));
    assert!(erro(plano(vec![t("a", "back", &[1])])).contains("after"));
    assert!(erro(plano(vec![TarefaDoPlano { verify_command: Some("npm test | tail".into()), ..t("a", "back", &[]) }])).contains("observar"));
    // Só falha na segunda tarefa: a primeira também não pode ficar.
    assert!(erro(plano(vec![t("a", "back", &[]), TarefaDoPlano { acceptance: vec![], ..t("b", "front", &[]) }])).contains("acceptance"));
    assert!(b.open_work("app").unwrap().is_empty());
}

#[test]
fn time_so_pega_as_proprias_tarefas() {
    let b = brain();
    b.create_work(&NewWork { project: "app", title: "de outro agente", acceptance: vec!["ok"], by: Some("orion"), ..Default::default() }).unwrap();
    b.plan_team("app", "outro--orquestrador", &plano(vec![t("de outro time", "back", &[])])).unwrap();
    assert_eq!(proxima(&b), None);
}

#[test]
fn parada_volta_depois_da_tarefa_nova_que_a_destrava() {
    let b = brain();
    let a = b.plan_team("app", ORQ, &plano(vec![t("tela", "front", &[])])).unwrap()[0];
    b.claim_work(a, "time--front", None).unwrap();
    b.block_work(a, "time--front", "falta a rota").unwrap();
    assert_eq!(proxima(&b), None);
    let volta = |note: &str| vec![Retomar { id: a, note: note.into() }];
    assert!(b.plan_team("app", "outro--orquestrador", &Plano { retry: volta("x"), ..Default::default() }).is_err(), "não é deste time");
    let nova = b.plan_team("app", ORQ, &Plano { retry: volta("a rota existe"), ..plano(vec![t("rota", "back", &[])]) }).unwrap()[0];
    assert_eq!(proxima(&b), Some(nova));
    b.decide_work(nova, Decision::Cancel, None).unwrap();
    assert_eq!(proxima(&b), Some(a));
    assert_eq!(b.work_item(a).unwrap().next_step, "a rota existe");
}

#[test]
fn prova_sessao_e_tokens_ficam_na_tentativa() {
    let b = brain();
    let id = b.plan_team("app", ORQ, &plano(vec![TarefaDoPlano { verify_command: Some("cargo test".into()), ..t("x", "back", &[]) }])).unwrap()[0];
    b.claim_work(id, "time--back", None).unwrap();
    let tentativa = b.start_task("app", "time--back", None, None).unwrap();
    assert_eq!(b.work_proof(id).unwrap().0, Prova::Falta);
    let rodou = |status: &str, total: i64| {
        let ok = if status == "PASS" { total } else { 0 };
        b.add_verification(&NewVerification {
            project: "app", kind: "UNIT", command: "cargo test", status, total_tests: total, passed_tests: ok, failed_tests: total - ok,
            task_id: Some(tentativa), ..Default::default()
        })
        .unwrap();
    };
    rodou("PASS", 0);
    assert_eq!(b.work_proof(id).unwrap().0, Prova::SemContagem);
    rodou("PASS", 1);
    assert_eq!(b.work_proof(id).unwrap().0, Prova::Passou);
    rodou("FAIL", 1);
    assert_eq!(b.work_proof(id).unwrap().0, Prova::Falta, "vale a última vez que rodou");
    b.finish_task(tentativa, "DONE", Some("s-1"), None).unwrap();
    b.set_task_usage(tentativa, &Consumo { cache_lido: 9, ..Default::default() }, None).unwrap();
    assert_eq!(b.work_session(id, "time--back").unwrap().as_deref(), Some("s-1"));
    assert_eq!(b.work_session(id, "time--front").unwrap(), None);
}

#[test]
fn modelo_time_cria_um_agente_com_tres_membros() {
    let b = brain();
    let base = || NewAgent { name: "Time".into(), project: "app".into(), engine: "claude-code".into(), ..Default::default() };
    let a = b.create_agent(&crate::brain::modelos::aplicar("time", base()).unwrap()).unwrap();
    assert_eq!(a.team.as_deref(), Some(padrao().as_slice()));
    assert_eq!(b.list_agents().unwrap()[0].team, a.team);
    assert!(b.create_agent(&NewAgent { team: Some(padrao()[..2].to_vec()), ..base() }).is_err());
    let mut opcao = padrao();
    opcao[1].model = Some("--dangerously-skip-permissions".into());
    assert!(b.create_agent(&NewAgent { team: Some(opcao), ..base() }).is_err());
}

#[test]
fn qa_reprova_o_dev_volta_e_depois_ele_confere_de_novo() {
    let b = brain();
    let ids = b.plan_team("app", ORQ, &plano(vec![t("rota", "back", &[]), t("tela", "front", &[1]), t("conferir", "qa", &[1, 2])])).unwrap();
    let todos: Vec<String> = AREAS.iter().map(|a| id_do_membro("time", a)).collect();
    let prox = || b.next_team_work("app", ORQ, &todos).unwrap().map(|w| w.id);
    let (back, front, qa) = ("time--back", "time--front", "time--qa");
    for (id, m) in [(ids[0], back), (ids[1], front)] {
        assert!(b.awaits_qa(id).unwrap());
        b.claim_work(id, m, None).unwrap();
        b.close_team_work(id, m, "feito").unwrap();
    }
    assert_eq!(prox(), Some(ids[2]));
    b.claim_work(ids[2], qa, None).unwrap();
    assert!(b.close_team_work(ids[2], back, "x").is_err(), "só o dono fecha");
    assert_eq!(b.reprove_work(ids[2], qa, &[ids[0]], "aceita vazio", false).unwrap(), [ids[0]]);
    let w = b.work_item(ids[0]).unwrap();
    assert!(w.status == "TODO" && w.next_step.contains("aceita vazio"));
    assert_eq!(b.work_item(ids[1]).unwrap().status, "DONE", "a que não foi citada fica pronta");
    assert_eq!(prox(), Some(ids[0]), "o QA espera a correção");
    b.claim_work(ids[0], back, None).unwrap();
    b.close_team_work(ids[0], back, "corrigido").unwrap();
    assert_eq!(prox(), Some(ids[2]));
    b.claim_work(ids[2], qa, None).unwrap();
    assert_eq!(b.reprove_work(ids[2], qa, &[], "de novo", true).unwrap(), ids[..2], "sem citar, voltam todas");
    assert_eq!(b.work_item(ids[0]).unwrap().status, "BLOCKED");
    assert_eq!(prox(), None, "desistiu: espera alguém decidir");
}

#[test]
fn time_antigo_de_tres_ganha_os_papeis_novos() {
    let antigo = padrao()[..3].to_vec();
    assert!(validar(&antigo).is_ok() && validar(&padrao()).is_ok());
    let papeis: Vec<String> = completar(antigo).into_iter().map(|m| m.role).collect();
    assert_eq!(papeis[0], ORQUESTRADOR);
    assert!(AREAS.iter().all(|a| papeis.iter().any(|p| p == a)));
    // Time gravado até a 0.1.18, ou por um PC que ainda está nela.
    let mut com_pesquisador = padrao();
    com_pesquisador.push(Membro { role: CONTEXTO.into(), name: "Pesquisador".into(), ..padrao()[1].clone() });
    assert!(validar(&com_pesquisador).is_ok());
    assert_eq!(completar(com_pesquisador), padrao(), "o Pesquisador virou o Leitor");
    assert_eq!([CONTEXTO, LEITURA, LEITOR, "tl"].map(quem_faz), [LEITOR, LEITOR, LEITOR, "tl"]);
    let mut repetido = padrao();
    repetido.push(repetido[1].clone());
    assert!(validar(&repetido).is_err());
}

#[test]
fn qa_confere_tarefa_pronta_de_um_plano_anterior() {
    let b = brain();
    let dev = b.plan_team("app", ORQ, &plano(vec![t("rota", "back", &[])])).unwrap()[0];
    let qa = |area: &str, orq: &str| b.plan_team("app", orq, &plano(vec![TarefaDoPlano { reviews: vec![dev], ..t("conferir", area, &[]) }]));
    assert!(qa("qa", ORQ).is_err(), "ainda não está pronta");
    b.claim_work(dev, "time--back", None).unwrap();
    b.close_team_work(dev, "time--back", "feito").unwrap();
    assert!(qa("front", ORQ).is_err() && qa("qa", "outro--orquestrador").is_err());
    let q = qa("qa", ORQ).unwrap()[0];
    b.claim_work(q, "time--qa", None).unwrap();
    assert_eq!(b.reprove_work(q, "time--qa", &[], "aceita vazio", false).unwrap(), [dev]);
    assert_eq!(b.work_item(dev).unwrap().status, "TODO");
}

#[test]
fn so_compilar_ou_prova_sem_confianca_nao_fecha_a_tarefa() {
    let b = brain();
    let entrega = |cmd: &str, tipo: &str, total: i64, confia: bool| {
        let id = b.plan_team("app", ORQ, &plano(vec![TarefaDoPlano { verify_command: Some(cmd.into()), ..t("x", "back", &[]) }])).unwrap()[0];
        b.claim_work(id, "time--back", None).unwrap();
        let tentativa = b.start_task("app", "time--back", None, None).unwrap();
        let comando = format!("cd web && {cmd}");
        b.add_verification(&NewVerification {
            project: "app", kind: tipo, command: &comando, status: "PASS", total_tests: total, passed_tests: total, task_id: Some(tentativa), ..Default::default()
        })
        .unwrap();
        assert_eq!(b.work_proof(id).unwrap().1, Some(comando));
        let w = b.deliver_work(id, "time--back", &Progress::default(), confia).unwrap();
        (w.status, w.closed_by)
    };
    assert_eq!(entrega("npm run build", "BUILD", 0, true), ("REVIEW".into(), None));
    assert_eq!(entrega("npm test", "UNIT", 3, false), ("REVIEW".into(), None));
    assert_eq!(entrega("npm test", "UNIT", 3, true), ("DONE".into(), Some("harness".into())));
}

#[test]
fn plano_novo_pausa_o_que_sobrou_do_pedido_anterior() {
    let b = brain();
    let v = b.plan_team("app", ORQ, &plano(vec![t("ideia antiga", "back", &[]), t("tela antiga", "front", &[1])])).unwrap();
    let (n, pausadas) = b.replan_team("app", ORQ, &plano(vec![t("pedido novo", "front", &[])])).unwrap();
    assert_eq!(pausadas, v);
    assert_eq!(proxima(&b), Some(n[0]));
    assert!(b.work_item(v[0]).unwrap().blocked_reason.unwrap().contains("pedido anterior"));
    // Plano vazio só retoma, e o `retry` traz de volta o que a pessoa ainda quer.
    let (_, p) = b.replan_team("app", ORQ, &Plano::default()).unwrap();
    assert!(p.is_empty() && proxima(&b) == Some(n[0]));
    let retry = v.iter().map(|id| Retomar { id: *id, note: "ela ainda quer".into() }).collect();
    let (_, p) = b.replan_team("app", ORQ, &Plano { retry, ..Default::default() }).unwrap();
    assert_eq!(p, n);
    assert_eq!(proxima(&b), Some(v[0]));
    assert!(!b.was_claimed(v[0]).unwrap(), "pausada antes de começar: se for crítica, ainda pede autorização");
}

#[test]
fn qa_que_espera_a_tarefa_retomada_nao_e_pausado() {
    let b = brain();
    let v = b.plan_team("app", ORQ, &plano(vec![t("rota", "back", &[]), t("conferir", "qa", &[1])])).unwrap();
    b.claim_work(v[0], "time--back", None).unwrap();
    b.block_work(v[0], "time--back", "falta a chave").unwrap();
    let volta = Plano { retry: vec![Retomar { id: v[0], note: "a chave existe".into() }], ..plano(vec![t("chave", "back", &[])]) };
    let (_, pausadas) = b.replan_team("app", ORQ, &volta).unwrap();
    assert!(pausadas.is_empty(), "{pausadas:?}");
    assert_eq!(b.work_item(v[1]).unwrap().status, "TODO");
}

#[test]
fn maestro_fica_sabendo_do_que_andou_sem_ele() {
    let b = brain();
    let fala = b.start_task("app", ORQ, None, None).unwrap();
    let ids = b.plan_team("app", ORQ, &plano(vec![t("a", "back", &[]), t("b", "front", &[])])).unwrap();
    b.finish_task(fala, "DONE", None, None).unwrap();
    b.conn.execute("UPDATE tasks SET finished_at = datetime('now', '-60 seconds')", []).unwrap();
    assert!(b.unseen_work("app", ORQ).unwrap().is_empty(), "ninguém começou");
    b.claim_work(ids[0], "time--back", None).unwrap();
    b.close_team_work(ids[0], "time--back", "feito").unwrap();
    let vistas: Vec<i64> = b.unseen_work("app", ORQ).unwrap().iter().map(|w| w.id).collect();
    assert_eq!(vistas, [ids[0]]);
    let fala = b.start_task("app", ORQ, None, None).unwrap();
    b.finish_task(fala, "DONE", None, None).unwrap();
    assert!(b.unseen_work("app", ORQ).unwrap().is_empty(), "ele já respondeu depois disso");
}

#[test]
fn so_desfaz_tarefa_de_codigo_do_proprio_time() {
    let b = brain();
    let ids = b.plan_team("app", ORQ, &plano(vec![t("a", "back", &[]), t("b", "po", &[])])).unwrap();
    assert!(b.undoable_work(ids[1], ORQ).is_err() && b.undoable_work(ids[0], "outro--orquestrador").is_err());
    b.claim_work(ids[0], "time--back", None).unwrap();
    assert!(b.undoable_work(ids[0], ORQ).is_err(), "em andamento");
    b.close_team_work(ids[0], "time--back", "feito").unwrap();
    b.undoable_work(ids[0], ORQ).unwrap();
    b.mark_undone(ids[0]).unwrap();
    assert!(b.undoable_work(ids[0], ORQ).is_err(), "já desfeita");
}

#[test]
fn a_sessao_diz_de_que_modo_e_e_o_plano_e_do_agente_unico() {
    let b = brain();
    let id = b.start_task("app", "time--solo", None, None).unwrap();
    b.finish_task(id, "DONE", Some("s1"), None).unwrap();
    b.start_task("app", ORQ, Some("s2"), None).unwrap();
    assert_eq!(b.session_agent("s1").unwrap().as_deref(), Some("time--solo"));
    assert_eq!(b.session_agent("s2").unwrap().as_deref(), Some(ORQ));
    assert_eq!(b.session_agent("outra").unwrap(), None);

    assert_eq!(b.write_doc("app", SOLO, "time--solo", "1. rota\n2. tela").unwrap(), ("plano".into(), 1));
    assert!(b.read_doc("app", ORQUESTRADOR, "plano", "").unwrap().contains("2. tela"));
    assert!(b.read_doc("app", "back", "plano", "").is_err());
}

#[test]
fn conversa_do_terminal_nao_vira_a_sessao_da_tarefa() {
    let b = brain();
    let id = b.start_task("app", "time--back", Some("terminal"), None).unwrap();
    b.conn.execute("INSERT INTO goals (id, project, title) VALUES (1, 'app', 'M')", []).unwrap();
    b.conn.execute("INSERT INTO work_items (id, goal_id, project, title, acceptance) VALUES (1, 1, 'app', 'T', 'x')", []).unwrap();
    b.conn.execute("UPDATE tasks SET work_item_id = 1 WHERE id = ?1", [id]).unwrap();
    assert_eq!(b.work_session(1, "time--back").unwrap().as_deref(), Some("terminal"));
    b.detach_task(id).unwrap();
    assert_eq!(b.work_session(1, "time--back").unwrap(), None);
}
