use super::*;
use std::sync::atomic::{AtomicU32, Ordering};

fn brain() -> Brain {
    static N: AtomicU32 = AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!("horlux-pesquisa-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    let _ = std::fs::remove_dir_all(&dir);
    Brain::open(&dir.join("brain.db")).unwrap()
}

fn achado(angle: &str, strength: &str, quote: &str) -> Achado {
    Achado { url: "https://exemplo.com/a".into(), quote: quote.into(), claim: format!("afirmação sobre {quote}"), angle: angle.into(), strength: strength.into(), date: "2026-05".into() }
}

fn vazio(angle: &str) -> Vazio {
    Vazio { angle: angle.into(), terms: vec!["um termo".into(), "outro termo".into()] }
}

fn pagina(corpo: &str) -> Pagina {
    ler(format!("<html><head><style>p{{x:1}}</style><script>var d={{\"plano\":\"Escondido R$ 99\"}}</script></head><body>{corpo}<p>{}</p></body></html>", "palavra ".repeat(60)).as_bytes())
}

#[test]
fn trecho_e_conferido_na_pagina() {
    let p = pagina("<p>Plano Pro: R$&nbsp;<b>49</b>,00 por m&ecirc;s &#8212; “sem fidelidade”</p><!-- oculto -->");
    for t in ["Plano Pro: R$ 49,00 por mês", "por mês - \"SEM fidelidade\"", "Escondido R$ 99"] {
        assert_eq!(conferir(&p, t), Conferida::Sim, "{t}");
    }
    let Conferida::Nao(m) = conferir(&p, "Plano Pro: R$ 39,00 por mês") else { panic!() };
    assert!(m.contains("O mais parecido") && m.contains("49"), "{m}");
    assert!(matches!(conferir(&p, "nada disso existe aqui"), Conferida::Nao(m) if !m.contains("parecido")));
}

#[test]
fn pagina_vazia_ou_antiga() {
    assert!(matches!(ler(b"<div id=root></div>"), Pagina::Fechada(_)));
    let mut latin = b"<p>Reclama\xe7\xe3o do cliente</p>".to_vec();
    latin.extend("palavra ".repeat(60).bytes());
    assert_eq!(conferir(&ler(&latin), "Reclamação do cliente"), Conferida::Sim);
    // HTML quebrado não derruba nada.
    for t in ["<", "a < b", "<script>", "<!--", "&", "&#xffffffff;", "<é", "&ção;"] {
        let _ = entidades(&sem_tags(t));
    }
}

#[test]
fn so_abre_site_publico() {
    for u in ["http://localhost:8080/x", "http://127.0.0.1", "http://10.0.0.1", "http://169.254.169.254/latest", "http://[::1]/", "http://[::ffff:192.168.0.1]/", "http://0.0.0.0", "file:///etc/passwd", "https://eu:senha@8.8.8.8/", "nada"] {
        assert!(matches!(abrir(u), Pagina::Recusada(_)), "{u}");
    }
    assert!(publico("8.8.8.8".parse().unwrap()) && publico("2606:4700::1111".parse().unwrap()));
    assert!(!publico("100.64.0.1".parse().unwrap()) && !publico("fd00::1".parse().unwrap()) && !publico("2002:7f00:1::".parse().unwrap()));
}

#[test]
fn lote_errado_e_recusado_antes_da_rede() {
    assert!(validar(&[], &[]).is_err());
    assert!(validar(&[achado("concorrente", "oferta", "trecho bom")], &[]).is_ok());
    assert!(validar(&[achado("outro", "oferta", "trecho bom")], &[]).is_err());
    assert!(validar(&[achado("cliente", "certeza", "trecho bom")], &[]).is_err());
    assert!(validar(&[achado("cliente", "relato", "curto")], &[]).is_err());
    assert!(validar(&[], &[vazio("contra")]).is_ok());
    let repetido = Vazio { angle: "contra".into(), terms: vec!["Igual".into(), "igual ".into()] };
    assert!(validar(&[], &[repetido]).is_err());
}

#[test]
fn so_grava_o_que_passou_e_nao_repete() {
    let b = brain();
    let l = [achado("concorrente", "oferta", "trecho um"), achado("cliente", "relato", "trecho dois"), achado("dinheiro", "pagou", "trecho três")];
    let c = [Conferida::Sim, Conferida::SemAcesso("barrou".into()), Conferida::Nao("não está".into())];
    let (salvas, fora) = b.save_findings("loja", "t--mercado", &l, &c, &[]).unwrap();
    assert_eq!((salvas.len(), fora.len()), (2, 1));
    b.save_findings("loja", "t--mercado", &l[1..2], &[Conferida::Sim], &[]).unwrap();
    let f = b.findings("loja").unwrap();
    assert_eq!(f.len(), 2);
    assert!(f.iter().all(|p| p.status == "VERIFIED"));
    assert!(b.findings("outro").unwrap().is_empty());
}

#[test]
fn documento_so_entra_com_angulos_e_provas() {
    let b = brain();
    let l = [achado("concorrente", "oferta", "trecho um"), achado("cliente", "relato", "trecho dois"), achado("dinheiro", "pagou", "trecho três"), achado("mercado", "oficial", "trecho quatro")];
    b.save_findings("loja", "t--mercado", &l, &[Conferida::Sim, Conferida::Sim, Conferida::SemAcesso("barrou".into()), Conferida::Sim], &[vazio("tentou")]).unwrap();
    let grava = |t: &str| b.write_doc("loja", "mercado", "t--mercado", t);
    let corpo = "O X cobra R$ 49 [P1].\nQueixas [P2] e receita [P3], setor [P4], ninguém fechou [P5].";

    let e = grava(&format!("Vale a pena: 80%\n{corpo}\nO mercado cresce 30% ao ano [P99]\nCusta R$ 10 mil")).unwrap_err().to_string();
    assert!(e.contains("Veredito") && e.contains("P99") && e.contains("contra") && e.contains("R$ 10 mil"), "{e}");
    assert!(b.docs("loja").unwrap().is_empty());

    b.save_findings("loja", "t--mercado", &[], &[], &[vazio("contra")]).unwrap();
    let corpo = format!("{corpo}\nNada contra [P6].\nCusta R$ 10 mil (estimativa).");
    let e = grava(&format!("**Veredito: Construir**\n{corpo}")).unwrap_err().to_string();
    assert!(e.contains("alguém paga"), "P3 não foi conferida: {e}");

    grava(&format!("# Veredito: Testar antes\n{corpo}")).unwrap();
    let doc = b.docs("loja").unwrap().remove(0).body;
    assert!(doc.contains("- P1 [concorrente, oferta, conferido pelo app") && doc.contains("- P3 [dinheiro, pagou, não conferido"));
    // Regravar o que leu não duplica a lista.
    grava(&doc).unwrap();
    assert_eq!(b.docs("loja").unwrap()[0].body.matches(TITULO_DAS_PROVAS).count(), 1);
    // Os outros documentos seguem livres.
    b.write_doc("loja", "po", "t--po", "Escopo de R$ 10").unwrap();
}

#[test]
fn resposta_precisa_bater_com_o_documento() {
    let doc = Some("Veredito: Testar antes\n...");
    assert!(conferir_resposta("**Veredito:** Testar antes. Porque...", doc, false).is_ok());
    assert!(conferir_resposta("Veredito: Construir", doc, false).is_err());
    assert!(conferir_resposta("Veredito: Construir", None, false).is_err());
    assert!(conferir_resposta("Vale a pena: 80%", doc, false).is_err());
    assert!(conferir_resposta("Resposta: custa R$ 49", None, true).is_ok());
    assert!(conferir_resposta("Resposta: custa R$ 49", None, false).is_err(), "só quando o pedido é pontual");
    assert_eq!(veredito("Veredito: não construir"), Some("Não construir"));
}
