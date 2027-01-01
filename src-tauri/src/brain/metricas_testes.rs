use super::*;
use crate::brain::db::NewAgent;
use crate::brain::time::Consumo;
use crate::brain::trabalho::NewWork;
use std::sync::atomic::{AtomicU32, Ordering};

fn brain() -> Brain {
    static N: AtomicU32 = AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!("horlux-metricas-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    let _ = std::fs::remove_dir_all(&dir);
    Brain::open(&dir.join("brain.db")).unwrap()
}

/// Uma execução de sonnet 5.5 que custa `centavos`.
fn roda(b: &Brain, agente: &str, centavos: u64, fim: &str) -> i64 {
    let id = b.start_task("app", agente, None, None).unwrap();
    b.finish_task(id, fim, None, None).unwrap();
    b.set_task_usage(id, &Consumo { saida: centavos * 1000, ..Default::default() }, Some("claude-sonnet-5-5")).unwrap();
    id
}

/// Uma tarefa que `agente` assumiu e que terminou em `status`.
fn tarefa(b: &Brain, agente: &str, centavos: u64, status: &str, motivo: &str) -> i64 {
    let id = b.create_work(&NewWork { project: "app", title: "t", acceptance: vec!["ok"], ..Default::default() }).unwrap();
    b.claim_work(id, agente, None).unwrap();
    roda(b, agente, centavos, "DONE");
    b.conn.execute("UPDATE work_items SET status = ?2, blocked_reason = ?3, finished_at = datetime('now') WHERE id = ?1", params![id, status, motivo]).unwrap();
    id
}

fn da<'a>(p: &'a Painel, id: i64) -> &'a Tarefa {
    p.tarefas.iter().find(|t| t.id == id).unwrap()
}

fn tem(p: &Painel, trecho: &str) -> bool {
    p.avisos.iter().any(|a| a.titulo.contains(trecho))
}

fn perto(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

#[test]
fn custo_segue_a_tabela_e_modelo_desconhecido_nao_vira_zero() {
    let m = 1_000_000;
    assert!(perto(custo("claude-opus-5-6", [m, m, m, m, 0]).unwrap(), 4.0 + 8.0 + 0.2 + 20.0));
    assert!(perto(custo("claude-opus-5-20260101", [m, 0, m, 0, 0]).unwrap(), 5.5));
    assert!(perto(custo("claude-opus-4-1-20250805", [m, 0, 0, 0, 0]).unwrap(), 15.0));
    assert!(perto(custo("claude-haiku-4-5-20251001", [0, 0, 0, m, 0]).unwrap(), 5.0));
    assert!(perto(custo("claude-sonnet-5-6", [0, m, 0, 0, m]).unwrap(), 2.5), "cache de 5 minutos");
    assert_eq!(custo("modelo-novo", [m, m, m, m, 0]), None);
}

#[test]
fn banco_vazio_nao_acusa_ninguem() {
    let p = brain().metricas(Some(30), None).unwrap();
    assert!(p.avisos.is_empty() && p.agentes.is_empty() && p.tarefas.is_empty());
    assert!(p.total.gasto.is_sign_positive() && p.total.perdido.is_sign_positive(), "-0 apareceria na tela");
}

#[test]
fn execucao_sem_medicao_e_contada_a_parte() {
    let b = brain();
    let id = b.start_task("app", "orion", None, None).unwrap();
    b.finish_task(id, "DONE", None, None).unwrap();
    roda(&b, "orion", 50, "DONE");
    let p = b.metricas(Some(7), None).unwrap();
    assert_eq!((p.total.execucoes, p.total.sem_medicao), (2, 1));
    assert!(perto(p.total.gasto, 0.5), "{}", p.total.gasto);
    assert_eq!(p.modelos.len(), 1);
}

#[test]
fn nota_da_tarefa_vem_com_o_motivo() {
    let b = brain();
    let boa = tarefa(&b, "a", 10, "DONE", "");
    let parada = tarefa(&b, "a", 10, "BLOCKED", "falta a chave");
    let desfeita = tarefa(&b, "a", 10, "CANCELLED", "Desfeita: os arquivos voltaram");
    let devolvida = tarefa(&b, "a", 10, "DONE", "");
    let pausada = tarefa(&b, "a", 10, "BLOCKED", "Pausada: ficou de um pedido anterior");
    let cara = tarefa(&b, "a", 100, "DONE", "");
    b.conn.execute("UPDATE work_items SET reproved = 1 WHERE id = ?1", [devolvida]).unwrap();
    let p = b.metricas(Some(7), None).unwrap();
    assert_eq!((da(&p, boa).nota, da(&p, parada).nota, da(&p, desfeita).nota), (Nota::Boa, Nota::Ruim, Nota::Ruim));
    assert_eq!(da(&p, parada).motivos, ["Parou: falta a chave"]);
    assert_eq!((da(&p, devolvida).nota, da(&p, devolvida).motivos[0].as_str()), (Nota::Atencao, "O QA devolveu 1 vez"));
    assert_eq!(da(&p, cara).nota, Nota::Atencao);
    assert!(da(&p, cara).motivos[0].starts_with("Custou 10,0 vezes"), "{:?}", da(&p, cara).motivos);
    assert!(!p.tarefas.iter().any(|t| t.id == pausada), "pausada por um pedido novo não conta contra o agente");
    assert!(perto(p.total.perdido, 0.2), "a parada e a desfeita: {}", p.total.perdido);

    b.avaliar_tarefa(boa, Some(-1)).unwrap();
    b.avaliar_tarefa(cara, Some(1)).unwrap();
    let p = b.metricas(Some(7), None).unwrap();
    assert_eq!((da(&p, boa).nota, da(&p, cara).nota), (Nota::Ruim, Nota::Boa), "a pessoa tem a palavra final");
    assert!(b.avaliar_tarefa(boa, Some(5)).is_err() && b.avaliar_tarefa(999, None).is_err());
}

#[test]
fn avisa_quem_nao_entrega_e_quem_vai_bem_so_com_amostra() {
    let b = brain();
    for _ in 0..2 {
        tarefa(&b, "ruim", 40, "BLOCKED", "x");
        tarefa(&b, "bom", 10, "DONE", "");
    }
    assert!(b.metricas(Some(7), None).unwrap().agentes.len() == 2);
    assert!(!tem(&b.metricas(Some(7), None).unwrap(), "não está entregando"), "duas ainda pode ser azar");
    tarefa(&b, "ruim", 40, "BLOCKED", "x");
    tarefa(&b, "bom", 10, "DONE", "");
    let p = b.metricas(Some(7), None).unwrap();
    assert!(tem(&p, "ruim não está entregando nada") && tem(&p, "bom está indo bem"), "{:?}", p.avisos);
    assert!(tem(&p, "80% do gasto não virou entrega"), "{:?}", p.avisos);
    assert_eq!(p.avisos.last().unwrap().nivel, "bom", "o problema vem primeiro");
}

#[test]
fn avisa_falha_com_o_erro_e_concentracao_de_gasto() {
    let b = brain();
    for i in 0..5 {
        let id = roda(&b, "a", 100, if i < 2 { "ERROR" } else { "DONE" });
        if i < 2 {
            b.set_task_error(id, "overloaded").unwrap();
        }
    }
    roda(&b, "b", 10, "DONE");
    roda(&b, "c", 10, "DONE");
    let p = b.metricas(None, None).unwrap();
    let falha = p.avisos.iter().find(|a| a.titulo == "a falha demais").unwrap();
    assert!(falha.texto.contains("2 de 5") && falha.texto.contains("overloaded"));
    assert!(tem(&p, "a leva 96% do gasto"), "{:?}", p.avisos);
    assert!(p.antes.is_none());
}

#[test]
fn periodo_e_projeto_separam_os_numeros() {
    let b = brain();
    let velha = roda(&b, "a", 30, "DONE");
    b.conn.execute("UPDATE tasks SET started_at = datetime('now', '-10 days'), finished_at = datetime('now', '-10 days') WHERE id = ?1", [velha]).unwrap();
    let antiga = roda(&b, "a", 70, "DONE");
    b.conn.execute("UPDATE tasks SET started_at = datetime('now', '-40 days'), finished_at = datetime('now', '-40 days') WHERE id = ?1", [antiga]).unwrap();
    roda(&b, "a", 20, "DONE");
    let p = b.metricas(Some(7), None).unwrap();
    assert!(perto(p.total.gasto, 0.2) && perto(p.antes.unwrap().gasto, 0.3));
    assert!(perto(b.metricas(None, None).unwrap().total.gasto, 1.2));
    let outro = b.metricas(None, Some("outro")).unwrap();
    assert_eq!((outro.total.execucoes, outro.projetos), (0, vec!["app".to_string()]));
    assert!(outro.memoria.buscas.is_none());
}

#[test]
fn membro_do_time_aparece_pelo_nome() {
    let b = brain();
    let a = b.create_agent(&NewAgent { name: "Loja".into(), project: "app".into(), engine: "claude-code".into(), team: Some(crate::brain::time::padrao()), ..Default::default() }).unwrap();
    roda(&b, &id_do_membro(&a.id, "back"), 10, "DONE");
    let p = b.metricas(Some(7), None).unwrap();
    assert_eq!(p.agentes[0].nome, "Back (Loja)");
    assert_eq!(p.agentes[0].cor.as_deref(), Some("#30d158"));
}

#[test]
fn pedido_junta_o_time_e_mostra_para_onde_foi_o_gasto() {
    let b = brain();
    let vai = |agente: &str, pedido: Option<&str>, de: i64, c: Consumo| {
        let id = b.start_task("app", agente, None, None).unwrap();
        b.finish_task(id, "DONE", None, None).unwrap();
        b.set_task_usage(id, &c, Some("claude-sonnet-5-6")).unwrap();
        if let Some(p) = pedido {
            b.set_task_request(id, p).unwrap();
        }
        b.conn.execute("UPDATE tasks SET started_at = datetime('now', ?2), finished_at = datetime('now', ?3) WHERE id = ?1", params![id, format!("-{de} seconds"), format!("-{} seconds", de - 60)]).unwrap();
        id
    };
    let c = Consumo { cache_gravado: 100_000, cache_5m: 100_000, cache_lido: 1_000_000, saida: 10_000, chamadas: 4, resumos: 1, pico: 90_000, ..Default::default() };
    vai("t--orquestrador", Some("p1"), 300, c);
    vai("t--front", Some("p1"), 200, Consumo { pico: 120_000, ..c });
    vai("t--front", Some("p2"), 100, c);
    let p = b.metricas(Some(7), None).unwrap().pedidos;
    assert_eq!(p.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["p2", "p1"], "o mais novo primeiro");
    let p1 = &p[1];
    assert_eq!((p1.execucoes, p1.agentes.len(), p1.segundos), (2, 2, 160));
    assert_eq!((p1.chamadas, p1.resumos, p1.pico), (Some(8), Some(2), Some(120_000)));
    assert_eq!((p1.tokens, p1.cache_5m), ([0, 200_000, 2_000_000, 20_000], 200_000));
    assert!(perto(p1.partes[1], 0.5) && perto(p1.partes[2], 0.2) && perto(p1.partes[3], 0.2) && perto(p1.gasto, 0.9), "{p1:?}");
}

#[test]
fn execucao_antiga_entra_no_pedido_pela_hora() {
    let b = brain();
    for (agente, de, ate) in [("t--orquestrador", 900, 880), ("t--front", 880, 700), ("t--po", 699, 600), ("t--front", 300, 200), ("outro--front", 690, 650)] {
        let id = roda(&b, agente, 10, "DONE");
        b.conn
            .execute(
                "UPDATE tasks SET started_at = datetime('now', ?2), finished_at = datetime('now', ?3), calls = NULL, compactions = NULL, context_peak = NULL WHERE id = ?1",
                params![id, format!("-{de} seconds"), format!("-{ate} seconds")],
            )
            .unwrap();
    }
    let p = b.metricas(Some(7), None).unwrap().pedidos;
    let mut n: Vec<usize> = p.iter().map(|p| p.execucoes).collect();
    n.sort();
    assert_eq!(n, [1, 1, 3], "o time colado é um pedido; outro agente e outra hora não");
    assert!(p.iter().all(|p| p.chamadas.is_none() && p.resumos.is_none()), "o que não foi medido não vira zero");
}

#[test]
fn pedido_conta_a_exploracao_e_a_qualidade() {
    let b = brain();
    let arq = |nome: &str, leituras: i64, repetidas: i64, no_resultado: bool, editado: bool| Arquivo { nome: nome.into(), leituras, repetidas, no_resultado, editado };
    let roda = |agente: &str, arquivos: Vec<Arquivo>| {
        let id = roda(&b, agente, 10, "DONE");
        b.set_task_request(id, "p").unwrap();
        b.set_task_activity(id, &Atividade { ferramentas: [("Read".to_string(), 3)].into(), buscas_repetidas: 1, arquivos, ..Default::default() }).unwrap();
        id
    };
    roda("t--a", vec![arq("x.ts", 2, 1, false, false), arq("y.ts", 1, 0, false, true)]);
    let id = roda("t--b", vec![arq("x.ts", 1, 0, true, false), arq("y.ts", 1, 0, false, false), arq("z.ts", 0, 0, true, true)]);
    for (n, s) in [("cargo test", "FAIL"), ("cargo test", "PASS"), ("cargo build", "FAIL")] {
        b.conn.execute("INSERT INTO verifications (project, type, command, status, task_id) VALUES ('app', 'UNIT', ?1, ?2, ?3)", params![n, s, id]).unwrap();
    }
    b.avaliar_pedido("p", Some(-1)).unwrap();
    assert!(b.avaliar_pedido("outro", Some(1)).is_err() && b.avaliar_pedido("p", Some(3)).is_err());
    let p = b.metricas(Some(7), None).unwrap().pedidos.remove(0);
    let x = p.exploracao.unwrap();
    assert_eq!((x.ferramentas["Read"], x.lidos, x.no_resultado, x.buscas_repetidas), (6, 2, 1, 2), "z.ts foi criado, não lido");
    assert_eq!(x.repetidos, [("x.ts".to_string(), 2)], "y.ts mudou antes de ser lido de novo");
    assert_eq!(x.sem_uso, ["y.ts"]);
    assert_eq!((p.qualidade.avaliacao, p.qualidade.testes, p.qualidade.falhando), (Some(-1), 2, 1), "vale a última vez de cada comando");
}
