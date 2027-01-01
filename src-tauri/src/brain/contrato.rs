//! O contrato de cada rota que o Back entrega ao Front, no lugar do código do Back: método e caminho,
//! o que faz em uma frase, o que recebe, o que devolve e os erros. É o Swagger em poucas linhas.
//!
//! Anda dentro de um texto que já existe (o relatório do terminal ou o recado da tarefa), sempre no
//! fim e entre as marcas de `bloco`. Nunca é cortado no meio: ou cabe inteiro, ou é recusado.

use std::path::Path;

use serde::Deserialize;

const METODOS: &[&str] = &["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS", "WS", "SSE"];
pub const ROTAS_MAX: usize = 20;
/// O contrato inteiro, em caracteres: cerca de 3 mil tokens.
pub const CONTRATO_MAX: usize = 12_000;
const INICIO: &str = "CONTRATO:\n```\n";
const FIM: &str = "\n```";

/// Como o Back do time escreve. O app mostra isto também quando cobra.
pub const FORMATO: &str = "CONTRATO:
GET /api/pedidos/:id · quem pode chamar
Faz: a lógica da rota em uma frase
Recebe: corpo e query com os tipos (tire a linha se não recebe nada)
Retorna: 200 { \"id\": string, \"total\": number, \"status\": \"ABERTO\" | \"PAGO\" }
Erros: 404 | 409 PEDIDO_PAGO";

#[derive(Debug, Default, Clone, PartialEq, Deserialize)]
#[serde(default)]
pub struct Rota {
    /// `GET /api/pedidos/:id`
    pub route: String,
    pub auth: String,
    pub does: String,
    pub receives: String,
    pub returns: String,
    pub errors: String,
    pub removed: bool,
}

fn uma_linha(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// `GET /x`, com o método em maiúsculas. `None`: não é uma rota.
fn rota(s: &str) -> Option<String> {
    let (metodo, caminho) = s.trim().split_once(char::is_whitespace)?;
    let (metodo, caminho) = (metodo.to_uppercase(), caminho.trim());
    (METODOS.contains(&metodo.as_str()) && caminho.starts_with('/') && !caminho.contains(char::is_whitespace)).then(|| format!("{metodo} {caminho}"))
}

/// O texto do contrato. Diz tudo o que falta de uma vez.
pub fn escrever(rotas: &[Rota]) -> Result<String, String> {
    let (mut erros, mut blocos, mut vistas) = (vec![], vec![], std::collections::HashSet::new());
    if rotas.len() > ROTAS_MAX {
        erros.push(format!("no máximo {ROTAS_MAX} rotas: só as que mudaram"));
    }
    for r in rotas {
        let Some(nome) = rota(&r.route) else {
            erros.push(format!("'{}': escreva método e caminho, como GET /api/pedidos/:id", uma_linha(&r.route)));
            continue;
        };
        if !vistas.insert(nome.clone()) {
            erros.push(format!("{nome}: repetida"));
        }
        if r.removed {
            blocos.push(format!("{nome} · removida"));
            continue;
        }
        let mut b = nome.clone();
        if !r.auth.trim().is_empty() {
            b.push_str(&format!(" · {}", uma_linha(&r.auth)));
        }
        for (rotulo, valor, exigido) in [("Faz", &r.does, true), ("Recebe", &r.receives, false), ("Retorna", &r.returns, true), ("Erros", &r.errors, false)] {
            match uma_linha(valor) {
                v if !v.is_empty() => b.push_str(&format!("\n{rotulo}: {v}")),
                _ if exigido => erros.push(format!("{nome}: falta o {rotulo}")),
                _ => {}
            }
        }
        blocos.push(b);
    }
    let texto = blocos.join("\n\n");
    let n = texto.chars().count();
    if n > CONTRATO_MAX {
        erros.push(format!("o contrato tem {n} caracteres e o limite é {CONTRATO_MAX}: tire o que não mudou"));
    }
    if erros.is_empty() { Ok(texto) } else { Err(format!("- {}", erros.join("\n- "))) }
}

/// Lê o contrato de um texto. JSON em várias linhas entra no campo que estava aberto.
pub fn ler(texto: &str) -> Result<Vec<Rota>, String> {
    let mut rotas: Vec<Rota> = vec![];
    let mut campo = "";
    for linha in texto.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with("```")) {
        let limpa = linha.trim_start_matches(['-', '*', '#', ' ']).replace(['`', '*'], "");
        let (cabeca, resto) = limpa.split_once(" · ").unwrap_or((&limpa, ""));
        if let Some(route) = rota(cabeca) {
            let removed = resto.trim().eq_ignore_ascii_case("removida");
            rotas.push(Rota { route, auth: if removed { String::new() } else { resto.trim().into() }, removed, ..Default::default() });
            campo = "";
            continue;
        }
        let Some(r) = rotas.last_mut() else { return Err(format!("- '{limpa}': antes dos campos vem o método e o caminho")) };
        // O valor sai da linha original: `*` e crase podem ser parte dele.
        let rotulo = ["Faz", "Recebe", "Retorna", "Erros"].into_iter().find(|c| limpa.strip_prefix(c).is_some_and(|r| r.starts_with(':')));
        let valor = match rotulo {
            Some(c) => {
                campo = c;
                linha.split_once(':').map_or("", |(_, v)| v.trim_start_matches('*'))
            }
            None => linha,
        };
        let alvo = match campo {
            "Faz" => &mut r.does,
            "Recebe" => &mut r.receives,
            "Retorna" => &mut r.returns,
            "Erros" => &mut r.errors,
            _ => return Err(format!("- {}: não entendi a linha '{}'", r.route, uma_linha(linha))),
        };
        *alvo = uma_linha(&format!("{alvo} {valor}"));
    }
    Ok(rotas)
}

/// A resposta do Back sem o contrato, e o contrato que veio no fim dela. `Some(Ok(""))`: ele disse que nenhuma rota mudou.
pub fn da_resposta(resposta: &str) -> (&str, Option<Result<String, String>>) {
    let mut achado = None;
    let mut pos = 0;
    for linha in resposta.split_inclusive('\n') {
        let limpa = linha.trim().trim_start_matches(['#', '*', ' ']).replace('*', "");
        if limpa.trim() == "CONTRATO" || limpa.starts_with("CONTRATO:") {
            achado = Some((pos, pos + linha.len(), limpa.strip_prefix("CONTRATO:").unwrap_or("").trim().to_lowercase()));
        }
        pos += linha.len();
    }
    let Some((inicio, fim, resto)) = achado else { return (resposta, None) };
    // Uma cerca aberta antes do título ficaria sobrando no recado.
    let prosa = resposta[..inicio].trim_end();
    let prosa = prosa.strip_suffix("```").unwrap_or(prosa).trim_end();
    if resto.starts_with("nenhum") {
        return (prosa, Some(Ok(String::new())));
    }
    let lido = ler(&resposta[fim..]).and_then(|r| if r.is_empty() { Err("- não achei nenhuma rota".into()) } else { escrever(&r) });
    (prosa, Some(lido))
}

/// O contrato novo por cima do antigo, rota por rota: quem continua um assunto manda só o que mudou.
pub fn juntar(antigo: &str, novo: &str) -> Result<String, String> {
    let novas = ler(novo)?;
    let mut todas = ler(antigo)?;
    todas.retain(|a| !novas.iter().any(|n| n.route == a.route));
    todas.extend(novas);
    escrever(&todas)
}

/// `texto` com o contrato guardado no fim.
pub fn com_contrato(texto: &str, contrato: &str) -> String {
    if contrato.is_empty() { texto.to_string() } else { format!("{}\n\n{INICIO}{contrato}{FIM}", texto.trim_end()) }
}

/// O texto e o contrato que `com_contrato` guardou.
pub fn separar(texto: &str) -> (&str, Option<&str>) {
    match texto.rsplit_once(INICIO).and_then(|(antes, c)| Some((antes, c.trim_end().strip_suffix(FIM)?))) {
        Some((antes, c)) => (antes.trim_end(), Some(c)),
        None => (texto, None),
    }
}

pub fn quantas(contrato: &str) -> usize {
    contrato.split("\n\n").filter(|b| !b.trim().is_empty()).count()
}

/// Este arquivo define rotas ou o formato delas? Pelo nome ou pelas marcas dos frameworks comuns.
/// É um palpite: serve para cobrar o contrato uma vez, não para barrar.
pub fn define_rota(caminho: &str, texto: &str) -> bool {
    let c = format!("/{}", caminho.to_lowercase());
    let nome = Path::new(&c).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    if [".spec.", ".test.", "_test.", ".md"].iter().any(|t| nome.contains(t)) || nome.starts_with("test_") || c.contains("/tests/") || c.contains("/__tests__/") {
        return false;
    }
    nome.contains("controller")
        || ["/routes/", "/routers/", "/dto/", "/dtos/"].iter().any(|p| c.contains(p))
        || ["route.ts", "route.js", "routes.ts", "routes.js", "routes.go", "routes.rs", "router.ts", "router.js", "router.go", "urls.py"].contains(&nome.as_str())
        || ["@Controller(", "@RestController", "@GetMapping", "@PostMapping", "app.get(\"/", "app.get('/", "app.post(\"/", "app.post('/", "router.get(", "router.post(", ".HandleFunc(\"", "@app.get(", "@app.post(", "@app.route(", "@router.", "#[get(\"", "#[post(\""]
            .iter()
            .any(|m| texto.contains(m))
}

#[cfg(test)]
mod testes {
    use super::*;

    fn ver() -> Rota {
        Rota { route: "get /api/shows/:token".into(), auth: "público".into(), does: "mostra a proposta".into(), returns: "200 {\n  \"fee\": number,\n  \"nota\": \"a*b\"\n}".into(), errors: "404 | 410 EXPIRED".into(), ..Default::default() }
    }

    #[test]
    fn escreve_e_le_de_volta_igual() {
        let t = escrever(&[ver(), Rota { route: "DELETE /api/x".into(), removed: true, ..Default::default() }]).unwrap();
        assert_eq!(t, "GET /api/shows/:token · público\nFaz: mostra a proposta\nRetorna: 200 { \"fee\": number, \"nota\": \"a*b\" }\nErros: 404 | 410 EXPIRED\n\nDELETE /api/x · removida");
        assert_eq!(escrever(&ler(&t).unwrap()).unwrap(), t);
        assert_eq!(quantas(&t), 2);
        let guardado = com_contrato("Pronto.", &t);
        assert_eq!(separar(&guardado), ("Pronto.", Some(t.as_str())));
        assert_eq!(separar("CONTRATO: solto"), ("CONTRATO: solto", None));
    }

    #[test]
    fn recusa_dizendo_tudo_o_que_falta() {
        let e = escrever(&[Rota { returns: " ".into(), ..ver() }, Rota { route: "/sem/metodo".into(), ..ver() }]).unwrap_err();
        assert!(e.contains("falta o Retorna") && e.contains("'/sem/metodo'"), "{e}");
        let grande = Rota { returns: "x".repeat(CONTRATO_MAX), ..ver() };
        assert!(escrever(&[grande]).unwrap_err().contains("limite"));
    }

    #[test]
    fn acha_o_contrato_no_fim_da_resposta() {
        let r = "Criei a rota.\n\n**CONTRATO:**\n```\n**GET /a** · logado\nFaz: lista\nRetorna: 200 {\n  \"id\": string\n}\n\n`POST /a`\n- Faz: cria\n- **Retorna:** 201\n```";
        let (prosa, c) = da_resposta(r);
        assert_eq!(prosa, "Criei a rota.");
        assert_eq!(c.unwrap().unwrap(), "GET /a · logado\nFaz: lista\nRetorna: 200 { \"id\": string }\n\nPOST /a\nFaz: cria\nRetorna: 201");
        assert_eq!(da_resposta("Ok.\nCONTRATO: nenhuma rota mudou").1, Some(Ok(String::new())));
        assert_eq!(da_resposta("O CONTRATO: não muda"), ("O CONTRATO: não muda", None));
        assert!(da_resposta("CONTRATO:\nfiz umas rotas").1.unwrap().is_err());
        assert!(da_resposta(FORMATO).1.unwrap().is_ok(), "o exemplo que o app manda vale");
    }

    #[test]
    fn junta_por_rota() {
        let (a, b) = ("GET /a\nFaz: x\nRetorna: 200", "GET /b\nFaz: y\nRetorna: 200");
        let novo = "GET /a\nFaz: x\nRetorna: 204";
        assert_eq!(juntar(&format!("{a}\n\n{b}"), novo).unwrap(), format!("{b}\n\n{novo}"));
        assert_eq!(juntar(a, "").unwrap(), a);
    }

    #[test]
    fn reconhece_arquivo_de_rota() {
        for c in ["src/pedidos/pedidos.controller.ts", "app/api/x/route.ts", "src/modules/x/dto/x.dto.ts", "internal/http/routes.go"] {
            assert!(define_rota(c, ""), "{c}");
        }
        for c in ["src/pedidos/pedidos.controller.spec.ts", "src/preco.service.ts", "apps/api/prisma/schema.prisma", "docs/routes/x.md"] {
            assert!(!define_rota(c, ""), "{c}");
        }
        assert!(define_rota("main.go", "mux.HandleFunc(\"/x\", y)"));
    }
}
