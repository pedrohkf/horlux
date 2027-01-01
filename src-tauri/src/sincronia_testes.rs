//! Dois (ou mais) PCs simulados, com bancos de verdade, e a nuvem num SQLite.

use super::*;
use crate::agentes::historico::{self, MensagemSalva};
use crate::brain::db::{MemoryEdit, NewAgent, NewEvidence, NewMemory, NewVerification, Search};
use crate::brain::Brain;
use std::cell::Cell;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

struct Falsa {
    c: Connection,
    /// Sem rede.
    fora: Cell<bool>,
    /// Executa, mas a resposta se perde.
    perde_resposta: Cell<bool>,
}

impl Falsa {
    fn nova() -> Falsa {
        let f = Falsa { c: Connection::open_in_memory().unwrap(), fora: Cell::new(false), perde_resposta: Cell::new(false) };
        preparar_nuvem(&f).unwrap();
        f
    }
    fn eventos(&self) -> i64 {
        self.c.query_row("SELECT COUNT(*) FROM sync_eventos", [], |r| r.get(0)).unwrap()
    }
}

impl Deposito for Falsa {
    fn executar(&self, cmds: Vec<(&str, Vec<Value>)>) -> Result<Vec<Vec<Vec<Value>>>, String> {
        if self.fora.get() {
            return Err("sem conexão".into());
        }
        let mut saida = Vec::new();
        for (sql, args) in cmds {
            let mut st = self.c.prepare(sql).map_err(|e| e.to_string())?;
            let n = st.column_count();
            let mut linhas = st.query(params_from_iter(args)).map_err(|e| e.to_string())?;
            let mut res = Vec::new();
            while let Some(l) = linhas.next().map_err(|e| e.to_string())? {
                res.push((0..n).map(|i| l.get::<_, Value>(i).unwrap()).collect());
            }
            saida.push(res);
        }
        if self.perde_resposta.take() {
            return Err("resposta perdida".into());
        }
        Ok(saida)
    }
}

struct Pc {
    nome: String,
    dir: PathBuf,
}

impl Pc {
    fn novo(nome: &str) -> Pc {
        static N: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!("horlux-sync-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Pc { nome: nome.into(), dir }
    }
    fn brain(&self) -> Brain {
        Brain::open(&self.dir.join("brain.db")).unwrap()
    }
    fn conn(&self) -> Connection {
        self.brain().into_conn()
    }
    fn conversas(&self) -> Connection {
        historico::abrir(&self.dir.join("conversas.db")).unwrap()
    }
    fn tentar(&self, d: &Falsa, legado: &dyn Fn() -> Result<Option<Legado>, String>) -> Result<Resumo, String> {
        let eu = Eu { maquina: &self.nome, nome: &self.nome, nuvem: "n" };
        sincronizar(&self.conn(), &CEREBRO, d, &eu, &Entrada { legado, backup: &|_| Ok(()) })
    }
    fn sync(&self, d: &Falsa) -> Resumo {
        self.tentar(d, &|| Ok(None)).unwrap()
    }
    fn sync_conversas(&self, d: &Falsa) -> Resumo {
        let eu = Eu { maquina: &self.nome, nome: &self.nome, nuvem: "n" };
        sincronizar(&self.conversas(), &CONVERSAS, d, &eu, &Entrada { legado: &|| Ok(None), backup: &|_| Ok(()) }).unwrap()
    }
    fn salvar(&self, titulo: &str) -> i64 {
        self.brain().save(&mem(titulo)).unwrap()
    }
    /// Tudo o que tem que ser igual entre os PCs, incluindo a confiança calculada.
    fn retrato(&self) -> BTreeMap<String, Vec<Linha>> {
        let c = self.conn();
        CEREBRO
            .tabelas
            .iter()
            .map(|t| {
                let mut ls = ler_tabela(&c, t).unwrap();
                ls.iter_mut().for_each(|l| drop(l.remove("folder")));
                ls.sort_by_key(|l| texto(&l[t.chave]));
                (t.nome.to_string(), ls)
            })
            .collect()
    }
}

impl Drop for Pc {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn mem(titulo: &str) -> NewMemory<'_> {
    NewMemory {
        project: "app", scope: "general", kind: "DECISION", title: titulo, summary: None, content: "conteudo da memoria",
        sources: "src/a.rs", commit_ref: None, supersedes: None, agent: Some("orion"), priority: None,
    }
}

fn editar(p: &Pc, id: i64, titulo: &str) {
    p.brain().edit(id, &MemoryEdit { title: Some(titulo), ..Default::default() }).unwrap();
}

fn titulo(p: &Pc, id: i64) -> String {
    p.brain().read(id).unwrap().unwrap().title
}

/// Voltas até não haver o que trocar.
fn assentar(d: &Falsa, pcs: &[&Pc]) {
    for _ in 0..3 {
        pcs.iter().for_each(|p| drop(p.sync(d)));
    }
}

fn dois() -> (Falsa, Pc, Pc) {
    let (d, a, b) = (Falsa::nova(), Pc::novo("pc"), Pc::novo("note"));
    a.salvar("base");
    a.sync(&d);
    b.sync(&d);
    (d, a, b)
}

#[test]
fn o_que_um_cria_com_o_outro_desligado_chega_depois() {
    let (d, a, b) = dois();
    let id = b.salvar("feita no note");
    b.sync(&d);
    // O note "desliga" aqui; só o PC roda.
    a.sync(&d);
    assert_eq!(titulo(&a, id), "feita no note");
    assert_eq!(a.brain().search(&Search { query: "note", ..Default::default() }).unwrap().len(), 1, "a busca acha o que chegou");
    assert_eq!(a.retrato(), b.retrato());
}

#[test]
fn os_dois_criam_sem_rede_e_nada_colide() {
    let (d, a, b) = dois();
    d.fora.set(true);
    let (x, y) = (a.salvar("do pc"), b.salvar("do note"));
    assert_ne!(x, y);
    assert!(a.tentar(&d, &|| Ok(None)).is_err());
    d.fora.set(false);
    assentar(&d, &[&a, &b]);
    for p in [&a, &b] {
        assert_eq!((titulo(p, x), titulo(p, y)), ("do pc".into(), "do note".into()));
    }
    assert_eq!(a.retrato(), b.retrato());
}

#[test]
fn vale_a_edicao_mais_recente_mesmo_se_sincronizar_antes_e_a_outra_fica_guardada() {
    let (d, a, b) = dois();
    editar(&b, 1, "antiga, do note");
    std::thread::sleep(std::time::Duration::from_millis(15));
    editar(&a, 1, "recente, do pc");
    a.sync(&d); // a recente chega primeiro à nuvem
    assentar(&d, &[&b, &a]);
    for p in [&a, &b] {
        assert_eq!(titulo(p, 1), "recente, do pc");
    }
    let guardada: String =
        b.conn().query_row("SELECT valor FROM sync_perdidas WHERE coluna = 'title'", [], |r| r.get(0)).unwrap();
    assert_eq!(guardada, "antiga, do note");
}

#[test]
fn colunas_diferentes_da_mesma_memoria_se_somam() {
    let (d, a, b) = dois();
    editar(&a, 1, "titulo novo");
    b.brain().edit(1, &MemoryEdit { priority: Some(5), ..Default::default() }).unwrap();
    b.brain().touch_access(&[1]);
    b.brain().touch_access(&[1]);
    a.brain().touch_access(&[1]);
    assentar(&d, &[&a, &b]);
    for p in [&a, &b] {
        let m = p.brain().read(1).unwrap().unwrap();
        assert_eq!((m.title.as_str(), m.priority, m.access_count), ("titulo novo", 5, 3));
    }
}

#[test]
fn quem_edita_depois_de_ver_ganha_mesmo_com_relogio_atrasado() {
    let (d, a, b) = dois();
    editar(&a, 1, "do pc");
    // O relógio do PC está uma hora adiantado.
    a.conn().execute("UPDATE sync_fila SET em = em + 3600000", []).unwrap();
    assentar(&d, &[&a, &b]);
    editar(&b, 1, "do note, depois de ver");
    assentar(&d, &[&b, &a]);
    assert_eq!((titulo(&a, 1), titulo(&b, 1)), ("do note, depois de ver".into(), "do note, depois de ver".into()));
}

#[test]
fn resposta_perdida_nao_duplica() {
    let (d, a, b) = dois();
    a.brain().touch_access(&[1]);
    a.salvar("x");
    a.conn().execute_batch("SELECT 1").unwrap();
    // Passa a fila para a saída e perde só a resposta do envio.
    let c = a.conn();
    let pc: String = c.query_row("SELECT pc FROM sync_local", [], |r| r.get(0)).unwrap();
    d.perde_resposta.set(true);
    assert!(enviar(&c, &CEREBRO, &d, &pc).is_err());
    let antes = d.eventos();
    assert!(pendentes(&c) > 0);
    a.sync(&d);
    assert_eq!(d.eventos(), antes);
    assert_eq!(pendentes(&c), 0);
    b.sync(&d);
    assert_eq!(b.brain().read(1).unwrap().unwrap().access_count, 1);
    assert_eq!(a.retrato(), b.retrato());
}

#[test]
fn quem_ja_tinha_dados_entra_sem_perder_nem_trocar_nada() {
    // Os dois partiram da mesma cópia e andaram separados, com os mesmos ids.
    let (d, a, b) = (Falsa::nova(), Pc::novo("pc"), Pc::novo("note"));
    a.salvar("comum");
    a.conn().execute_batch("PRAGMA wal_checkpoint(TRUNCATE)").unwrap();
    std::fs::copy(a.dir.join("brain.db"), b.dir.join("brain.db")).unwrap();
    let ia = a.salvar("so do pc");
    let ib = b.salvar("so do note");
    assert_eq!(ia, ib, "o caso ruim: mesmo id, coisas diferentes");
    let c = b.conn();
    c.execute("UPDATE memories SET created_at = '2026-01-01 00:00:00' WHERE id = ?1", [ib]).unwrap();
    let troca = b.brain().save(&NewMemory { supersedes: Some(ib), ..mem("troca do note") }).unwrap();
    assert_eq!(b.brain().read(ib).unwrap().unwrap().superseded_by, Some(troca));
    let t = b.brain().start_task("app", "orion", None, None).unwrap();
    b.brain().save_task_report(t, "relatorio", "").unwrap();

    a.sync(&d);
    b.sync(&d);
    assentar(&d, &[&a, &b]);
    assert_eq!(a.retrato(), b.retrato());
    let c = a.conn();
    let id = |t: &str| c.query_row("SELECT id FROM memories WHERE title = ?1", [t], |r| r.get::<_, i64>(0)).unwrap();
    assert_eq!(id("so do pc"), ia);
    let velha = a.brain().read(id("so do note")).unwrap().unwrap();
    assert_eq!(velha.superseded_by, Some(id("troca do note")), "a ligação acompanhou os ids novos");
    assert_eq!(velha.evidence.len(), 1);
    assert_eq!(c.query_row("SELECT COUNT(*) FROM memories WHERE title = 'comum'", [], |r| r.get::<_, i64>(0)).unwrap(), 1);
    let orfaos: i64 = c.query_row("SELECT COUNT(*) FROM task_reports r JOIN tasks t ON t.id = r.task_id", [], |r| r.get(0)).unwrap();
    assert_eq!(orfaos, 1);
    assert!(c.prepare("PRAGMA foreign_key_check").unwrap().query([]).unwrap().next().unwrap().is_none());
}

#[test]
fn primeiro_pc_parte_da_copia_inteira_que_estava_na_nuvem() {
    for sem_mudancas in [true, false] {
        let (d, a, velho) = (Falsa::nova(), Pc::novo("pc"), Pc::novo("copia"));
        velho.salvar("comum");
        velho.conn().execute_batch("PRAGMA wal_checkpoint(TRUNCATE)").unwrap();
        std::fs::copy(velho.dir.join("brain.db"), a.dir.join("brain.db")).unwrap();
        velho.salvar("mais nova, da nuvem");
        if !sem_mudancas {
            a.salvar("daqui");
            a.conn().execute("UPDATE memories SET created_at = '2026-01-01 00:00:00' WHERE title = 'daqui'", []).unwrap();
        }
        let r = a.tentar(&d, &|| Ok(Some(Legado { conn: velho.conn(), sem_mudancas_locais: sem_mudancas }))).unwrap();
        assert!(r.entrou && r.base_pronta);
        let n: i64 = a.conn().query_row("SELECT COUNT(*) FROM memories", [], |r| r.get(0)).unwrap();
        assert_eq!(n, if sem_mudancas { 2 } else { 3 });
        let b = Pc::novo("note");
        b.sync(&d);
        assert_eq!(a.retrato(), b.retrato());
    }
}

#[test]
fn app_e_mcp_entrando_juntos_entram_uma_vez_so() {
    let (d, a, b) = dois();
    b.salvar("daqui");
    b.conn().execute("UPDATE sync_local SET unido = 0, cursor = 0", []).unwrap();
    // Enquanto um processo faz a cópia de segurança, o outro entra por inteiro.
    let eu = Eu { maquina: "note", nome: "note", nuvem: "n" };
    let backup = |_: &Connection| Ok(drop(b.sync(&d)));
    sincronizar(&b.conn(), &CEREBRO, &d, &eu, &Entrada { legado: &|| Ok(None), backup: &backup }).unwrap();
    assentar(&d, &[&a, &b]);
    assert_eq!(a.conn().query_row("SELECT COUNT(*) FROM memories WHERE title = 'daqui'", [], |r| r.get::<_, i64>(0)).unwrap(), 1);
    assert_eq!(a.retrato(), b.retrato());
}

#[test]
fn segundo_pc_espera_o_primeiro_terminar_de_publicar() {
    let (d, a, b) = (Falsa::nova(), Pc::novo("pc"), Pc::novo("note"));
    a.salvar("base");
    // Reserva a vez e para antes de publicar.
    assert!(a.tentar(&d, &|| Err("caiu".into())).is_err());
    let e = b.tentar(&d, &|| Ok(None)).unwrap_err();
    assert!(e.contains("esperando pc"), "{e}");
    a.sync(&d);
    b.sync(&d);
    assert_eq!(a.retrato(), b.retrato());
}

#[test]
fn banco_copiado_de_outro_pc_ganha_identidade_propria() {
    let (d, a, b) = dois();
    a.salvar("ainda nao enviada");
    a.conn().execute_batch("PRAGMA wal_checkpoint(TRUNCATE)").unwrap();
    for ext in ["-wal", "-shm"] {
        let _ = std::fs::remove_file(b.dir.join(format!("brain.db{ext}")));
    }
    std::fs::copy(a.dir.join("brain.db"), b.dir.join("brain.db")).unwrap();
    assert!(b.sync(&d).entrou);
    let id_do = |p: &Pc| p.conn().query_row("SELECT pc, slot FROM sync_local", [], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))).unwrap();
    assert_ne!(id_do(&a), id_do(&b));
    let (x, y) = (a.salvar("a"), b.salvar("b"));
    assert_ne!(x, y);
    assentar(&d, &[&a, &b]);
    assert_eq!(a.retrato(), b.retrato());
    let n: i64 = a.conn().query_row("SELECT COUNT(*) FROM memories WHERE title = 'ainda nao enviada'", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 1);
}

#[test]
fn confianca_e_refeita_com_as_evidencias_dos_dois() {
    let (d, a, b) = dois();
    for p in [&a, &b] {
        let br = p.brain();
        let v = br
            .add_verification(&NewVerification {
                project: "app", kind: "UNIT", command: "cargo test", environment: "", status: "PASS",
                commit_hash: None, total_tests: 1, passed_tests: 1, failed_tests: 0, output_ref: None, executed_by: None, task_id: None,
            })
            .unwrap();
        br.add_evidence(&NewEvidence { memory_id: 1, kind: "UNIT_TEST", verification_id: Some(v), description: "teste", ..Default::default() }).unwrap();
    }
    assentar(&d, &[&a, &b]);
    assert_eq!(a.brain().evidence_of(1).unwrap().len(), 3);
    assert_eq!(a.retrato(), b.retrato());
}

#[test]
fn a_pasta_e_de_cada_pc_e_o_mesmo_agente_nos_dois_vira_um() {
    let (d, a, b) = dois();
    let novo = |pasta: &str, cor: &str| NewAgent {
        name: "Bolt".into(), project: "app".into(), engine: "claude-code".into(), folder: Some(pasta.into()), color: Some(cor.into()), ..Default::default()
    };
    a.brain().create_agent(&novo("/home/x", "#000001")).unwrap();
    b.brain().create_agent(&novo("C:\\x", "#000002")).unwrap();
    assentar(&d, &[&a, &b]);
    let ag = |p: &Pc| p.brain().list_agents().unwrap().remove(0);
    assert_eq!(ag(&a).folder.as_deref(), Some("/home/x"));
    assert_eq!(ag(&b).folder.as_deref(), Some("C:\\x"));
    assert_eq!(ag(&a).color, ag(&b).color);
    // As peças do agente viajam.
    a.brain().set_agent_skills("bolt", Some(&["design-cores".to_string()])).unwrap();
    assentar(&d, &[&a, &b]);
    assert_eq!(ag(&b).skills.as_deref(), Some(&["design-cores".to_string()][..]));
    assert_eq!(a.retrato(), b.retrato());
}

#[test]
fn tarefa_rodando_no_outro_pc_nao_e_encerrada_por_este() {
    let (d, a, b) = dois();
    let t = a.brain().start_task("app", "orion", None, None).unwrap();
    assentar(&d, &[&a, &b]);
    let u = b.brain().start_task("app", "orion", None, None).unwrap();
    assert_eq!(b.brain().task(t).unwrap().unwrap().outcome, "RUNNING");
    assert_eq!(b.brain().running_task_of("orion").unwrap().unwrap().id, u);
    assert_eq!(a.brain().running_task_of("orion").unwrap().unwrap().id, t);
}

#[test]
fn app_antigo_para_de_receber_mas_nao_perde_nada() {
    let (d, a, b) = dois();
    let id = a.salvar("do app novo");
    a.sync(&d);
    d.c.execute("UPDATE sync_eventos SET esquema = 999 WHERE seq = (SELECT MAX(seq) FROM sync_eventos)", []).unwrap();
    assert!(b.sync(&d).desatualizado);
    b.salvar("do app antigo");
    assert!(b.sync(&d).enviados > 0, "continua enviando");
    d.c.execute("UPDATE sync_eventos SET esquema = 1", []).unwrap(); // "atualizou"
    assentar(&d, &[&a, &b]);
    assert_eq!(titulo(&b, id), "do app novo");
    assert_eq!(a.retrato(), b.retrato());
}

#[test]
fn conversas_se_juntam_por_hora_limpar_vale_nos_dois_e_a_sessao_nao_viaja() {
    let (d, a, b) = (Falsa::nova(), Pc::novo("pc"), Pc::novo("note"));
    let m = |id: &str, em: &str| MensagemSalva {
        id: id.into(), pet_id: "orion".into(), tipo: "texto".into(), de: "usuario".into(), texto: id.into(), em: em.into(),
    };
    let ids = |p: &Pc| historico::carregar(&p.conversas(), 100).unwrap().mensagens.into_iter().map(|m| m.id).collect::<Vec<_>>();
    let volta = || (0..3).for_each(|_| drop((a.sync_conversas(&d), b.sync_conversas(&d))));
    volta();
    historico::gravar(&mut a.conversas(), "orion", &[m("1", "2026-01-01T10:00:00Z"), m("3", "2026-01-01T12:00:00Z")], Some("s-a")).unwrap();
    historico::gravar(&mut b.conversas(), "orion", &[m("2", "2026-01-01T11:00:00Z")], None).unwrap();
    volta();
    assert_eq!(ids(&a), ["1", "2", "3"]);
    assert_eq!(ids(&b), ["1", "2", "3"]);
    assert!(historico::carregar(&b.conversas(), 100).unwrap().sessoes.is_empty());
    historico::limpar(&mut a.conversas(), "orion").unwrap();
    volta();
    assert!(ids(&a).is_empty() && ids(&b).is_empty());
}

#[test]
fn objetivo_tarefas_e_andamento_chegam_ao_outro_pc() {
    use crate::brain::trabalho::{NewGoal, NewWork, Progress};
    let (d, a, b) = dois();
    let g = a.brain().create_goal(&NewGoal { project: "app", title: "Pix", ..Default::default() }).unwrap();
    let nova = |t| NewWork { project: "app", goal_id: Some(g), title: t, acceptance: vec!["ok"], ..Default::default() };
    let t1 = a.brain().create_work(&nova("pagar")).unwrap();
    let t2 = a.brain().create_work(&NewWork { depends_on: vec![t1], ..nova("confirmar") }).unwrap();
    a.brain().claim_work(t1, "orion", Some("feat/pay")).unwrap();
    a.brain().start_task("app", "orion", None, None).unwrap();
    a.brain().update_work(t1, "orion", &Progress { progress: Some("QR pronto"), ..Default::default() }).unwrap();
    assentar(&d, &[&a, &b]);
    assert_eq!(a.retrato(), b.retrato());
    // No outro PC o mesmo agente continua de onde parou, e a dependência vale lá também.
    let r = b.brain().resume_block("app", Some("orion"), None).unwrap().unwrap();
    assert!(r.contains("ONDE PAROU: QR pronto") && r.contains("feat/pay"), "{r}");
    assert!(b.brain().claim_work(t2, "scot", None).is_err());
    b.brain().submit_work(t1, "orion", &Progress::default()).unwrap();
    assentar(&d, &[&a, &b]);
    assert_eq!(a.brain().work_item(t1).unwrap().status, "REVIEW");
}

#[test]
fn nada_mudou_nada_viaja() {
    let (d, a, b) = dois();
    assentar(&d, &[&a, &b]);
    let n = d.eventos();
    assentar(&d, &[&a, &b]);
    assert_eq!(d.eventos(), n);
}

fn iguais(a: &Pc, b: &Pc, semente: u64) {
    let (x, y) = (a.retrato(), b.retrato());
    for (t, ls) in &x {
        assert_eq!(ls.len(), y[t].len(), "semente {semente}: linhas em {t}");
        for (l, m) in ls.iter().zip(&y[t]) {
            let dif: Vec<_> = l.iter().filter(|(c, v)| m[*c] != **v).map(|(c, v)| (c, v, &m[c])).collect();
            assert!(dif.is_empty(), "semente {semente}: {t} {:?} difere em {dif:?}", l.values().next());
        }
    }
}

/// Três PCs mexendo ao acaso, com a rede caindo: no fim, todos iguais.
#[test]
fn ao_acaso_todos_terminam_iguais() {
    for semente in 1..=6u64 {
        let mut x = semente.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let mut sorte = move |n: u64| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x % n
        };
        let d = Falsa::nova();
        let pcs = [Pc::novo("a"), Pc::novo("b"), Pc::novo("c")];
        pcs[0].salvar("base");
        pcs.iter().for_each(|p| drop(p.sync(&d)));
        for i in 0..90 {
            let p = &pcs[sorte(3) as usize];
            let ids: Vec<i64> = {
                let c = p.conn();
                let mut st = c.prepare("SELECT id FROM memories ORDER BY id").unwrap();
                let l = st.query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
                l
            };
            let id = ids[sorte(ids.len() as u64) as usize];
            match sorte(8) {
                0 => drop(p.salvar(&format!("m{i}"))),
                1 => drop(p.brain().save(&NewMemory { supersedes: Some(id), ..mem(&format!("s{i}")) }).unwrap()),
                2 => editar(p, id, &format!("e{i}")),
                3 => p.brain().add_feedback(id, "USEFUL", Some("orion"), None).unwrap(),
                4 => p.brain().set_status(id, "DISPUTED").unwrap(),
                5 => drop(p.brain().search_logged(&Search { query: "conteudo", ..Default::default() }, Some("orion"))),
                6 => {
                    let t = p.brain().start_task("app", "orion", None, None).unwrap();
                    p.brain().finish_task(t, "DONE", None, None).unwrap();
                }
                _ => {
                    d.perde_resposta.set(sorte(3) == 0);
                    let _ = p.tentar(&d, &|| Ok(None));
                    d.perde_resposta.set(false);
                }
            }
        }
        assentar(&d, &pcs.iter().collect::<Vec<_>>());
        iguais(&pcs[0], &pcs[1], semente);
        iguais(&pcs[1], &pcs[2], semente);
        for p in &pcs {
            p.conn().execute("INSERT INTO memories_fts(memories_fts, rank) VALUES ('integrity-check', 1)", []).unwrap();
        }
    }
}
