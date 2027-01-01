//! O time de ponta a ponta com o Claude Code de verdade, sem janela. Gasta
//! tokens, então só roda a pedido. Precisa do `horlux` compilado, de uma tela e
//! de um banco à parte:
//!
//! ```bash
//! cargo build && d=$(mktemp -d) && XDG_DATA_HOME=$d/dados HORLUX_BRAIN_DB=$d/brain.db \
//!   TIME_PASTA=/projeto/de/teste TIME_PEDIDO="..." cargo test time_real -- --ignored --nocapture
//! ```
//!
//! `TIME_PAPEL=leitor`: direto no terminal de uma função. `TIME_SO=1`: um agente só. `TIME_CONTEXTO=16000`: força a troca de conversa.
//! `TIME_SEM_MAPA=1`: sem o mapa do Leitor, para comparar o gasto. `TIME_SEM_LEITOR=1`: sem as perguntas a ele.

use super::*;
use crate::brain::db::NewAgent;
use crate::brain::Brain;
use tauri::Listener;

#[test]
#[ignore = "chama o Claude Code e gasta tokens"]
fn pedido_vira_plano_e_o_time_entrega() {
    assert!(std::env::var_os("HORLUX_BRAIN_DB").is_some(), "use um banco à parte");
    let pasta = PathBuf::from(std::env::var("TIME_PASTA").unwrap());
    let pedido = std::env::var("TIME_PEDIDO").unwrap();
    let mut ctx = tauri::generate_context!();
    ctx.config_mut().app.windows.clear();
    let app = tauri::Builder::default().any_thread().manage(AgentesState::default()).build(ctx).unwrap();
    let h = app.handle().clone();

    let b = Brain::open_default().unwrap();
    let novo = NewAgent { name: "Teste".into(), project: "teste".into(), engine: "claude-code".into(), skills: Some(vec![]), ..Default::default() };
    let a = b.create_agent(&crate::brain::modelos::aplicar("time", novo).unwrap()).unwrap();

    // O que o cliente disse, já colado em Documentos.
    if let Ok(c) = std::env::var("TIME_CRU") {
        b.add_raw("teste", "Reunião", &std::fs::read_to_string(c).unwrap()).unwrap();
    }

    let inicio = std::time::Instant::now();
    h.listen("pet:evento", move |e| {
        let v: Value = serde_json::from_str(e.payload()).unwrap();
        if v["tipo"] == "texto" {
            print!("{}", v["texto"].as_str().unwrap_or(""));
        }
        if v["tipo"] == "atividade" {
            println!("{:>4}s {:<20} {}", inicio.elapsed().as_secs(), v["autor"].as_str().unwrap_or("-"), v["texto"].as_str().unwrap_or(""));
        }
    });
    // Faz o papel da pessoa: aprova tudo o que chega.
    let h2 = h.clone();
    h.listen("pet:aprovacao", move |e| {
        let v: Value = serde_json::from_str(e.payload()).unwrap();
        println!("     PERGUNTOU ({}): {}", v["autor"].as_str().unwrap_or("-"), v["resumo"].as_str().unwrap_or(""));
        let (h, id) = (h2.clone(), v["id"].as_str().unwrap().to_string());
        tauri::async_runtime::spawn(async move {
            aprovacao::aprovacao_responder(h.state(), id, true).await.unwrap();
        });
    });

    let papel = std::env::var("TIME_PAPEL").ok();
    let tela = papel.as_ref().map_or(a.id.clone(), |p| format!("{}--{p}", a.id));
    let fim = tauri::async_runtime::block_on(async {
        let (tx, rx) = oneshot::channel();
        h.state::<AgentesState>().ativos.lock().await.insert(tela.clone(), tx);
        let time = time::Time {
            app: &h,
            tela: &tela,
            agente: &a,
            membros: a.team.as_deref().unwrap(),
            claude: &achar_claude().unwrap(),
            pasta: &pasta,
            projeto: "teste",
            anexos_dir: None,
            conta: Default::default(),
            pedido: "teste-real",
        };
        // Várias mensagens, separadas por `---`. Entre elas, a pessoa aprova as regras.
        let (mut sessao, mut fim, mut parada) = (None, Evento::Erro { mensagem: "sem pedido".into() }, Parada::nova(rx));
        for (i, p) in pedido.split("---").enumerate() {
            if i > 0 {
                println!("     APROVOU {} regras", Brain::open_default().unwrap().approve_rules("teste").unwrap());
            }
            // TIME_PAPEL=leitor: direto no terminal de uma função. TIME_SO=1: um agente só, no lugar do time.
            fim = if let Some(p2) = &papel {
                time.conversar(p2, p.trim(), sessao.take(), &mut parada).await
            } else if std::env::var_os("TIME_SO").is_some() {
                time.conduzir_so(p.trim(), sessao.take(), &mut parada).await
            } else {
                time.conduzir(p.trim(), sessao.take(), &mut parada).await
            };
            if let Evento::Fim { sessao: s, .. } = &fim {
                sessao = s.clone();
            }
        }
        fim
    });
    println!("{fim:?}\n");
    println!("{}", serde_json::to_string(&Brain::open_default().unwrap().metricas(None, None).unwrap().pedidos).unwrap());
    assert!(matches!(fim, Evento::Fim { erro: None, .. }));
}
