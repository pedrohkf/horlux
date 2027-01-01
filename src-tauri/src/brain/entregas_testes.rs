use super::*;
use crate::brain::db::NewVerification;

/// Um cérebro e um projeto com Git, já com um commit.
fn cena(nome: &str) -> (Brain, std::path::PathBuf) {
    let d = std::env::temp_dir().join(format!("horlux-ent-{}-{nome}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    let p = d.join("app");
    std::fs::create_dir_all(p.join("src/[slug]")).unwrap();
    std::fs::write(p.join("src/a.ts"), "import { soma } from './b'\nsoma(1)\nexport function total() {}\n").unwrap();
    std::fs::write(p.join("src/[slug]/b.ts"), "export const soma = 1\n").unwrap();
    std::fs::write(p.join(".env"), "S=1\n").unwrap();
    for a in [&["init", "-q"][..], &["add", "src"], &["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", "x"]] {
        git(&p, a).unwrap();
    }
    (Brain::open(&d.join("brain.db")).unwrap(), p)
}

fn aponta(path: &str, symbol: &str) -> NovoPonteiro {
    NovoPonteiro { path: path.into(), symbol: symbol.into(), note: "o ponto".into() }
}

fn entrega(titulo: &str, pointers: Vec<NovoPonteiro>) -> Entrega {
    Entrega { title: titulo.into(), result: "A soma agora fecha".into(), outcome: "worked".into(), pointers, ..Default::default() }
}

#[test]
fn ponteiro_que_nao_leva_a_nada_e_recusado() {
    let (b, p) = cena("recusa");
    let ruins = vec![aponta("src/nao.ts", ""), aponta("src/a.ts", "inventado"), aponta(".env", ""), aponta("../fora", "")];
    let e = b.save_delivery("app", "t--back", &p, &entrega("X", ruins)).unwrap_err().to_string();
    assert!(["src/nao.ts", "inventado", ".env", "../fora"].iter().all(|x| e.contains(x)), "{e}");
    assert!(b.save_delivery("app", "t--back", &p, &Entrega { outcome: "ótimo".into(), ..entrega("X", vec![]) }).is_err());
}

#[test]
fn ponteiro_segue_o_simbolo_e_avisa_quando_o_arquivo_muda() {
    let (b, p) = cena("segue");
    let id = b.save_delivery("app", "t--back", &p, &entrega("Total", vec![aponta("src/a.ts", "total")])).unwrap();
    let ver = || resolver(&p, &b.read(id).unwrap().unwrap().evidence, false).remove(0);
    assert_eq!((ver().line, ver().state), (Some(3), "igual"));
    let t = std::fs::read_to_string(p.join("src/a.ts")).unwrap();
    std::fs::write(p.join("src/a.ts"), format!("// novo\n{t}")).unwrap();
    assert_eq!((ver().line, ver().state), (Some(4), "mudou"));
    std::fs::remove_file(p.join("src/a.ts")).unwrap();
    assert_eq!((ver().line, ver().state), (None, "sumiu"));
}

#[test]
fn link_so_depois_que_o_commit_foi_enviado() {
    let (_, p) = cena("link");
    let caminho = "src/[slug]/b.ts";
    let blob = blobs(&p, &[caminho])[caminho].clone();
    git(&p, &["remote", "add", "origin", "https://github.com/dono/repo.git"]).unwrap();
    assert_eq!(link(&p, caminho, &blob, Some(1)), None, "ainda não foi enviado");
    git(&p, &["update-ref", "refs/remotes/origin/main", "HEAD"]).unwrap();
    let commit = git(&p, &["rev-parse", "HEAD"]).unwrap();
    assert_eq!(link(&p, caminho, &blob, Some(1)).unwrap(), format!("https://github.com/dono/repo/blob/{commit}/src/%5Bslug%5D/b.ts#L1"));
    assert_eq!(link(&p, caminho, "outro", None), None, "mudou depois do commit");
}

#[test]
fn quem_comeca_recebe_o_parecido_e_quem_continua_so_a_novidade() {
    let (b, p) = cena("bloco");
    let bloco = |quem: &str, pedido: &str, nova| b.deliveries_block("app", quem, &p, pedido, nova).unwrap();
    assert!(bloco("t--front", "oi", true).is_none());
    let login = b.save_delivery("app", "t--back", &p, &entrega("Login com Google", vec![aponta("src/a.ts", "total")])).unwrap();
    for i in 0..5 {
        b.save_delivery("app", "t--back", &p, &entrega(&format!("Assunto {i}"), vec![])).unwrap();
    }
    b.save_delivery("outro", "x--back", &p, &entrega("Login de outro projeto", vec![])).unwrap();
    let (t, n) = bloco("t--front", "arrume o login", true).unwrap();
    assert!(t.contains(&format!("#{login} ")) && t.contains("`src/a.ts:3` total (igual)") && !t.contains("outro projeto"), "{t}");
    assert_eq!(n, 1 + RECENTES);

    // Sem conversa anterior não há "desde a última resposta".
    assert!(bloco("t--front", "e agora?", false).is_none());
    b.conn.execute("INSERT INTO tasks (id, project, agent, outcome, finished_at) VALUES (1, 'app', 't--front', 'DONE', '2020-01-01 00:00:00')", []).unwrap();
    assert_eq!(bloco("t--front", "e agora?", false).unwrap().1, NOVIDADES);
    b.conn.execute("UPDATE tasks SET finished_at = '2999-01-01 00:00:00'", []).unwrap();
    assert!(bloco("t--front", "e agora?", false).is_none());
}

#[test]
fn relatorio_novo_troca_o_antigo_do_mesmo_terminal() {
    let (b, p) = cena("troca");
    let um = b.save_delivery("app", "t--back", &p, &entrega("Um", vec![])).unwrap();
    let troca = Entrega { replaces: Some(um), ..entrega("Dois", vec![]) };
    assert!(b.save_delivery("app", "t--front", &p, &troca).is_err(), "é de outro terminal");
    let dois = b.save_delivery("app", "t--back", &p, &troca).unwrap();
    assert_eq!(b.deliveries_since("app", "t--back", "2020-01-01").unwrap(), [(dois, "Dois".to_string())]);
}

#[test]
fn app_completa_com_o_que_viu() {
    let (b, p) = cena("completa");
    let t = b.start_task("app", "t--back", None, None).unwrap();
    for status in ["FAIL", "PASS"] {
        b.add_verification(&NewVerification { project: "app", kind: "UNIT", command: "npm test", status, task_id: Some(t), ..Default::default() }).unwrap();
    }
    let id = b.save_delivery("app", "t--back", &p, &entrega("X", vec![aponta("src/a.ts", "total")])).unwrap();
    let editados = ["src/a.ts".to_string(), "src/[slug]/b.ts".into(), ".env".into(), "apagado.ts".into()];
    for _ in 0..2 {
        b.complete_delivery(id, Some(t), &p, &editados).unwrap();
    }
    let m = b.read(id).unwrap().unwrap();
    assert_eq!(resolver(&p, &m.evidence, false).iter().map(|x| x.path.as_str()).collect::<Vec<_>>(), ["src/a.ts", "src/[slug]/b.ts"]);
    let provas: Vec<_> = m.evidence.iter().filter(|e| e.verification_id.is_some()).collect();
    assert!(provas.len() == 1 && provas[0].description.contains("viu passar"), "vale o último resultado: {provas:?}");
}

#[test]
fn front_recebe_o_contrato_no_lugar_do_codigo_do_back() {
    use crate::brain::contrato::Rota;
    let (b, p) = cena("rotas");
    std::fs::create_dir_all(p.join("src/routes")).unwrap();
    std::fs::write(p.join("src/routes/shows.ts"), "export const shows = 1\n").unwrap();
    let rota = |r: &str, ret: &str| Rota { route: r.into(), does: "mostra o show".into(), returns: ret.into(), ..Default::default() };
    let com = |rotas| Entrega { routes: Some(rotas), ..entrega("Shows pela API", vec![aponta("src/routes/shows.ts", "shows")]) };
    assert!(b.save_delivery("app", "t--back", &p, &com(vec![rota("GET /shows", "")])).unwrap_err().to_string().contains("falta o Retorna"));

    let retorno = format!("200 {{ \"fee\": number }} {}", "x".repeat(3000));
    let um = b.save_delivery("app", "t--back", &p, &com(vec![rota("GET /shows", &retorno), rota("POST /shows", "201")])).unwrap();
    let ver = |quem: &str| b.deliveries_block("app", quem, &p, "faça a tela", true).unwrap().unwrap().0;
    let front = ver("t--front");
    assert!(front.contains(&retorno) && front.contains("não abra o código do Back") && !front.contains("shows.ts"), "{front}");
    let qa = ver("t--qa");
    assert!(qa.contains("contrato de 2 rota(s)") && qa.contains("shows.ts") && !qa.contains(&retorno), "{qa}");

    std::fs::write(p.join("src/routes/shows.ts"), "export const shows = 2\n").unwrap();
    assert!(ver("t--front").contains("mudou depois deste contrato: `src/routes/shows.ts` (mudou)"));

    // Continuou o assunto: só a rota que mudou vem, e a outra fica.
    let troca = Entrega { replaces: Some(um), ..com(vec![rota("POST /shows", "204")]) };
    b.save_delivery("app", "t--back", &p, &troca).unwrap();
    let front = ver("t--front");
    assert!(front.contains(&retorno) && front.contains("Retorna: 204") && !front.contains("Retorna: 201"), "{front}");
}
