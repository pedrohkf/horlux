use super::*;
use crate::brain::time::{Plano, TarefaDoPlano};
use std::sync::atomic::{AtomicU32, Ordering};

const REUNIAO: &str = "Só o gerente pode cancelar pedido.\nDesconto a gente dá, mas até uns 10%.\nO sistema tem que abrir no celular da loja. A Marta faz o café.";

fn brain() -> Brain {
    static N: AtomicU32 = AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!("horlux-docs-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    let _ = std::fs::remove_dir_all(&dir);
    Brain::open(&dir.join("brain.db")).unwrap()
}

fn regra(kind: &str, text: &str, quotes: &[&str]) -> NovaRegra {
    NovaRegra { kind: kind.into(), text: text.into(), quotes: quotes.iter().map(|q| q.to_string()).collect(), ..Default::default() }
}

/// Um projeto com RN-01 (aprovada) e RN-02 (rascunho, suposta).
fn com_regras() -> (Brain, i64) {
    let b = brain();
    let c = b.add_raw("loja", "", REUNIAO).unwrap();
    let l = Levantamento {
        raw: Some(c),
        rules: vec![regra("RN", "Só o gerente cancela pedido", &["só o gerente pode cancelar pedido"]), regra("RN", "Desconto acima de 10% precisa do gerente", &[])],
        questions: vec!["Quem aprova desconto maior que 10%?".into()],
    };
    let (cods, perg) = b.save_rules("loja", "t--analista", &l).unwrap();
    assert_eq!(cods, ["RN-01", "RN-02"]);
    assert_eq!(perg.len(), 1);
    b.approve_rule(b.rules("loja").unwrap()[0].id, None).unwrap();
    (b, c)
}

#[test]
fn fato_com_trecho_inventado_e_recusado_e_o_pulado_aparece() {
    let b = brain();
    let c = b.add_raw("loja", "Reunião", REUNIAO).unwrap();
    let f = |text: &str, quote: &str| NovoFato { topic: "Pedidos".into(), text: text.into(), quote: quote.into() };
    let (n, fora) = b
        .save_facts("loja", c, &[f("Cancelar é do gerente", "“Só o gerente  pode cancelar PEDIDO”"), f("Entrega grátis", "a entrega é grátis"), f("Curto", "até")])
        .unwrap();
    assert_eq!((n, fora.len()), (1, 2));
    let d = b.raw_digest("loja", c).unwrap().unwrap();
    assert!(d.contains("F1 Cancelar é do gerente"));
    let sobra = d.split("não usou").nth(1).unwrap();
    assert!(sobra.contains("até uns 10%") && sobra.contains("celular da loja") && !sobra.contains("cancelar"));
    assert!(b.raw_page("outro", c, 0).is_err(), "só no projeto dele");
}

#[test]
fn regra_aprovada_so_muda_com_novo_sim() {
    let (b, _) = com_regras();
    let l = b.rules("loja").unwrap();
    assert_eq!((l[0].status.as_str(), l[0].quotes.len(), l[0].assumed), ("APPROVED", 1, false));
    assert_eq!((l[1].status.as_str(), l[1].assumed), ("DRAFT", true));

    let muda = |t: &str| Levantamento { rules: vec![NovaRegra { code: Some("RN-01".into()), text: t.into(), ..Default::default() }], ..Default::default() };
    b.save_rules("loja", "t--analista", &muda("Gerente ou dono cancela")).unwrap();
    let r = b.rules("loja").unwrap().remove(0);
    assert_eq!((r.version, r.status.as_str(), r.before.as_deref()), (2, "DRAFT", Some("Só o gerente cancela pedido")));
    assert_eq!(b.rules_waiting("loja", "RN-01").unwrap(), ["RN-01"]);
    b.remove_rule(r.id).unwrap();
    let r = b.rules("loja").unwrap().remove(0);
    assert_eq!((r.version, r.text.as_str()), (1, "Só o gerente cancela pedido"), "descartar volta à aprovada");

    b.save_rules("loja", "t--analista", &muda("Gerente ou dono cancela")).unwrap();
    assert_eq!(b.approve_rules("loja").unwrap(), 2);
    let r = b.rules("loja").unwrap().remove(0);
    assert_eq!((r.status.as_str(), r.before, r.text.as_str()), ("APPROVED", None, "Gerente ou dono cancela"));
    assert!(b.save_rules("loja", "a", &Levantamento { rules: vec![regra("RN", "x", &["nunca disse isso aqui"])], raw: Some(1), ..Default::default() }).is_err());
}

#[test]
fn cada_papel_le_so_o_que_e_dele() {
    let (b, _) = com_regras();
    b.write_doc("loja", "tl", "t--tl", "# A\n## Contratos\nPOST /pedidos/:id/cancelar\n## Back\ntabela x\n## Front\ntela y").unwrap();
    let d = b.read_doc("loja", "front", "arquitetura", "").unwrap();
    assert!(d.contains("cancelar") && d.contains("tela y") && !d.contains("tabela x"));
    assert!(b.readable_docs("loja", "back", "RN-01").unwrap().contains("tabela x"));
    assert!(b.write_doc("loja", "back", "t--back", "x").is_err(), "back não é dono de documento");
    assert_eq!(b.read_doc("loja", "back", "regras", "RN-01").unwrap(), "RN-01: Só o gerente cancela pedido");
    assert!(b.read_doc("loja", "back", "RN-02", "RN-01").is_err());
    assert!(b.read_doc("loja", "back", "arquitetura", "").is_ok());
    assert!(b.read_doc("loja", "po", "arquitetura", "").is_err());
    assert_eq!(b.read_doc("loja", "po", "regras", "").unwrap().lines().count(), 2);
    for p in ["back", "front", "po", "tl", "qa", "mercado", "dados", "orquestrador"] {
        assert!(!pode_ler(p, "cru") && b.read_doc("loja", p, "cru", "").is_err(), "{p}");
    }
}

#[test]
fn nao_se_constroi_sobre_regra_sem_aprovacao() {
    let (b, _) = com_regras();
    let t = |area: &str, rules: &[&str], after: &[usize]| TarefaDoPlano {
        title: area.into(),
        area: area.into(),
        acceptance: vec!["ok".into()],
        rules: rules.iter().map(|r| r.to_string()).collect(),
        after: after.to_vec(),
        ..Default::default()
    };
    let plano = |tasks| Plano { tasks, ..Default::default() };
    let erro = |tasks| b.plan_team("loja", "t--orquestrador", &plano(tasks)).unwrap_err().to_string();
    assert!(erro(vec![t("back", &["RN-02"], &[])]).contains("aprovação"));
    assert!(erro(vec![t("back", &["RN-99"], &[])]).contains("não existe"));
    let ids = b.plan_team("loja", "t--orquestrador", &plano(vec![t("back", &["RN-01"], &[]), t("qa", &[], &[1])])).unwrap();
    let qa = b.work_item(ids[1]).unwrap();
    assert_eq!(qa.rules, "RN-01", "o QA herda as regras do que confere");
    assert!(b.desk("qa", &qa).unwrap().contains("RN-01: Só o gerente"));
    let po = WorkItem { area: Some("po".into()), rules: String::new(), ..qa.clone() };
    assert!(b.desk("po", &po).unwrap().contains("P1: Quem aprova") && !b.desk("qa", &qa).unwrap().contains("Quem aprova"));
    let mesa = b.desk("back", &b.work_item(ids[0]).unwrap()).unwrap();
    assert!(mesa.contains("RN-01") && !mesa.contains("RN-02"));
    assert_eq!(b.rules("loja").unwrap()[0].tasks.iter().map(|t| t.id).collect::<Vec<_>>(), [ids[0]]);
}

#[test]
fn resposta_do_cliente_vira_texto_cru_e_nao_fica_na_tabela_que_viaja() {
    let (b, _) = com_regras();
    let q = b.questions("loja").unwrap().remove(0);
    let c = b.answer_from_client(q.id, "O dono, seu Antônio").unwrap();
    let q = b.questions("loja").unwrap().remove(0);
    assert_eq!((q.status.as_str(), q.answer.as_str()), ("ANSWERED", ""));
    assert!(b.raw_page("loja", c, 0).unwrap().0.contains("seu Antônio"));
    assert_eq!(b.pending_raw("loja").unwrap().len(), 1);
    // Nada do que o cliente disse está nas tabelas sincronizadas.
    let nomes: Vec<&str> = crate::sincronia::CEREBRO.tabelas.iter().map(|t| t.nome).collect();
    assert!(["rules", "questions", "docs"].iter().all(|t| nomes.contains(t)));
    assert!(["raw_notes", "raw_facts", "rule_sources"].iter().all(|t| !nomes.contains(t)));
}

#[test]
fn exporta_so_o_aprovado() {
    let (b, _) = com_regras();
    let t = b.requirements_markdown("loja").unwrap();
    assert!(t.contains("**RN-01:** Só o gerente") && !t.contains("RN-02") && t.contains("Quem aprova desconto"));
    assert!(b.requirements_markdown("vazio").is_err());
}
