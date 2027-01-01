//! Observador: lê o `stream-json` do Claude Code e, quando o agente roda um
//! comando de teste, build ou lint, devolve o resultado como fato observado
//! (a "verificação" do cérebro). Nada aqui chama modelo: é só ler o que já
//! passou pelo fluxo.
//!
//! Regra de ouro: **só registra o que dá para afirmar**. Um comando com `|` ou
//! `;` (por exemplo `cargo test | tail`) devolve o código de saída do último
//! pedaço e esconde a falha do teste, então nesses casos só se confia no que o
//! texto da saída diz. Se nem a saída permite decidir, o comando é ignorado.
//! Comando bloqueado ou interrompido (não rodou) também é ignorado.

use std::collections::HashMap;

use serde_json::Value;

/// Um comando de verificação que rodou e cujo resultado se sabe.
#[derive(Debug, Clone, PartialEq)]
pub struct Observacao {
    /// O comando, sem segredos (`CHAVE=valor` de nome sensível vira `CHAVE=***`).
    pub comando: String,
    /// `UNIT`, `BUILD` ou `LINT`.
    pub tipo: &'static str,
    /// `PASS` ou `FAIL`.
    pub status: &'static str,
    pub total: i64,
    pub aprovados: i64,
    pub falhos: i64,
    /// Saída completa (cortada em `MAX_SAIDA`), para guardar em arquivo e não no banco.
    pub saida: String,
}

const MAX_SAIDA: usize = 200 * 1024;
const MAX_COMANDO: usize = 300;

#[derive(Default)]
pub struct Observador {
    /// Comandos Bash vistos, esperando o resultado (`tool_use_id` → comando).
    pendentes: HashMap<String, String>,
    /// O que já se viu rodar. Só interessa para o QA.
    pub conferencia: super::prova::Conferencia,
}

impl Observador {
    /// Processa uma linha do `stream-json`; devolve as observações que ela completa.
    pub fn linha(&mut self, linha: &str) -> Vec<Observacao> {
        let Ok(v) = serde_json::from_str::<Value>(linha) else {
            return vec![];
        };
        // Eventos de subagentes ficam de fora, como no resto do app.
        if v.get("parent_tool_use_id").is_some_and(|p| !p.is_null()) {
            return vec![];
        }
        let Some(blocos) = v["message"]["content"].as_array() else {
            return vec![];
        };
        let mut saida = vec![];
        match v["type"].as_str() {
            Some("assistant") => {
                for b in blocos.iter().filter(|b| b["type"] == "tool_use" && b["name"] == "Bash") {
                    if let (Some(id), Some(cmd)) = (b["id"].as_str(), b["input"]["command"].as_str()) {
                        // Só teste, build ou lint vira registro (ver `observar`).
                        self.pendentes.insert(id.to_string(), cmd.to_string());
                    }
                }
            }
            Some("user") => {
                for b in blocos.iter().filter(|b| b["type"] == "tool_result") {
                    let Some(cmd) = b["tool_use_id"].as_str().and_then(|id| self.pendentes.remove(id)) else {
                        continue;
                    };
                    // Saída grande chega ao agente só como prévia; a contagem dos testes está no arquivo.
                    let inteira = v["tool_use_result"]["persistedOutputPath"].as_str().and_then(|p| std::fs::read(p).ok());
                    let texto = inteira.map_or_else(|| texto_do_resultado(&b["content"]), |t| String::from_utf8_lossy(&t).into_owned());
                    let erro = b["is_error"].as_bool().unwrap_or(false);
                    // Erro sem código de saída: foi negado ou interrompido, não rodou.
                    self.conferencia.exercitou |= exercita(&cmd) && (!erro || codigo_de_saida(&texto).is_some());
                    if let Some(o) = observar(&cmd, &texto, erro) {
                        if o.tipo != "LINT" {
                            self.conferencia.ultimos.insert(o.comando.clone(), o.status == "PASS");
                        }
                        saida.push(o);
                    }
                }
            }
            _ => {}
        }
        saida
    }
}

pub fn texto_do_resultado(c: &Value) -> String {
    match c {
        Value::String(s) => s.clone(),
        Value::Array(partes) => partes.iter().filter_map(|p| p["text"].as_str()).collect::<Vec<_>>().join("\n"),
        _ => String::new(),
    }
}

// ---------------------------------------------------------------------
// Reconhecer o comando
// ---------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq)]
enum Ferramenta {
    Cargo,
    Pytest,
    Jest,
    Go,
    Tsc,
    Unittest,
    /// Roda testes; a contagem sai do que a saída disser.
    Variada,
    Outra,
}

/// Quebra o comando em pedaços (`&&`, `||`, `;`, `|`, quebra de linha).
fn segmentos(cmd: &str) -> Vec<&str> {
    cmd.split(|c| matches!(c, '&' | '|' | ';' | '\n')).map(str::trim).filter(|s| !s.is_empty()).collect()
}

/// Tira as atribuições de ambiente do começo (`A=1 B=2 cargo test`).
fn sem_ambiente(seg: &str) -> &str {
    let mut resto = seg;
    loop {
        let Some((primeira, depois)) = resto.split_once(char::is_whitespace) else { return resto };
        let atribuicao = primeira.split_once('=').is_some_and(|(nome, _)| {
            !nome.is_empty() && nome.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        });
        if !atribuicao {
            return resto;
        }
        resto = depois.trim_start();
    }
}

/// `npm test`, `pnpm run test:unit`, `yarn build`...: o que diz o que ele faz é o nome do script.
fn script_de_js(seg: &str) -> Option<(&'static str, Ferramenta)> {
    let mut p = seg.split_whitespace();
    let gerente = p.next().filter(|g| matches!(*g, "npm" | "pnpm" | "yarn" | "bun"))?;
    let (rodou, script) = match p.next()? {
        "run" => (true, p.next()?),
        s => (false, s),
    };
    // `npm build` não roda o script, e `bun test` é o testador do próprio bun.
    if !rodou && (gerente == "bun" || (gerente == "npm" && script != "test")) {
        return None;
    }
    match script.split(':').next()? {
        "test" => Some(("UNIT", Ferramenta::Jest)),
        "build" | "typecheck" => Some(("BUILD", Ferramenta::Outra)),
        "lint" => Some(("LINT", Ferramenta::Outra)),
        _ => None,
    }
}

/// Tira quem só abre o programa instalado no projeto (`npx vitest`, `uv run pytest`).
fn sem_lancador(seg: &str) -> &str {
    ["npx ", "bunx ", "pnpm exec ", "yarn exec ", "uv run ", "poetry run ", "pipenv run ", "bundle exec "]
        .iter()
        .find_map(|l| seg.strip_prefix(l))
        .map_or(seg, str::trim_start)
}

/// `UNIT`, `BUILD` ou `LINT`, e qual ferramenta. Só vale se o pedaço **começa** com o comando:
/// `echo "cargo test"` e `git commit -m "cargo test"` não contam.
fn classificar(cmd: &str) -> Option<(&'static str, Ferramenta)> {
    const REGRAS: &[(&str, &str, Ferramenta)] = &[
        ("cargo test", "UNIT", Ferramenta::Cargo),
        ("cargo build", "BUILD", Ferramenta::Cargo),
        ("cargo check", "BUILD", Ferramenta::Cargo),
        ("cargo clippy", "LINT", Ferramenta::Cargo),
        ("pytest", "UNIT", Ferramenta::Pytest),
        ("python -m pytest", "UNIT", Ferramenta::Pytest),
        ("python3 -m pytest", "UNIT", Ferramenta::Pytest),
        ("python -m unittest", "UNIT", Ferramenta::Unittest),
        ("python3 -m unittest", "UNIT", Ferramenta::Unittest),
        ("cargo nextest run", "UNIT", Ferramenta::Variada),
        ("vitest", "UNIT", Ferramenta::Jest),
        ("jest", "UNIT", Ferramenta::Jest),
        ("mocha", "UNIT", Ferramenta::Jest),
        ("playwright test", "UNIT", Ferramenta::Jest),
        ("bun test", "UNIT", Ferramenta::Variada),
        ("deno test", "UNIT", Ferramenta::Variada),
        ("make test", "UNIT", Ferramenta::Variada),
        ("mvn test", "UNIT", Ferramenta::Variada),
        ("./mvnw test", "UNIT", Ferramenta::Variada),
        ("mvn verify", "UNIT", Ferramenta::Variada),
        ("gradle test", "UNIT", Ferramenta::Variada),
        ("./gradlew test", "UNIT", Ferramenta::Variada),
        ("dotnet test", "UNIT", Ferramenta::Variada),
        ("dotnet build", "BUILD", Ferramenta::Outra),
        ("php artisan test", "UNIT", Ferramenta::Variada),
        ("phpunit", "UNIT", Ferramenta::Variada),
        ("./vendor/bin/phpunit", "UNIT", Ferramenta::Variada),
        ("vendor/bin/phpunit", "UNIT", Ferramenta::Variada),
        ("rspec", "UNIT", Ferramenta::Variada),
        ("flutter test", "UNIT", Ferramenta::Variada),
        ("mix test", "UNIT", Ferramenta::Variada),
        ("node --test", "UNIT", Ferramenta::Jest),
        ("go test", "UNIT", Ferramenta::Go),
        ("go build", "BUILD", Ferramenta::Go),
        ("go vet", "LINT", Ferramenta::Go),
        ("tsc", "BUILD", Ferramenta::Tsc),
        ("./node_modules/.bin/tsc", "BUILD", Ferramenta::Tsc),
        ("vite build", "BUILD", Ferramenta::Outra),
        ("eslint", "LINT", Ferramenta::Outra),
        ("ruff", "LINT", Ferramenta::Outra),
    ];
    let achados = segmentos(cmd).into_iter().map(sem_ambiente).filter_map(|seg| {
        let seg = match script_de_js(seg) {
            Some(achou) => return Some(achou),
            None => sem_lancador(seg),
        };
        REGRAS.iter().find_map(|(prefixo, tipo, f)| {
            let casa = seg == *prefixo || seg.strip_prefix(prefixo).is_some_and(|r| r.starts_with(char::is_whitespace));
            casa.then_some((*tipo, *f))
        })
    });
    // `npm run build && npm test`: o que conta é o teste.
    let achados: Vec<_> = achados.collect();
    achados.iter().find(|(tipo, _)| *tipo == "UNIT").or(achados.first()).copied()
}

/// Roda algum teste? Build e lint só dizem que o código compila.
pub fn e_teste(cmd: &str) -> bool {
    classificar(cmd).is_some_and(|(tipo, _)| tipo == "UNIT")
}

/// Pedaços de um comando, sem quebrar dentro de aspas nem em `2>&1`.
fn pedacos(cmd: &str) -> Vec<String> {
    let (mut l, mut aspas, mut antes) = (vec![String::new()], None, ' ');
    let mut cs = cmd.chars().peekable();
    while let Some(c) = cs.next() {
        let redireciona = c == '&' && (antes == '>' || cs.peek() == Some(&'>'));
        match aspas {
            Some(a) if a == c => aspas = None,
            None if matches!(c, '\'' | '"') => aspas = Some(c),
            _ => {}
        }
        if aspas.is_none() && matches!(c, '&' | '|' | ';' | '\n') && !redireciona {
            l.push(String::new());
        } else if let Some(u) = l.last_mut() {
            u.push(c);
        }
        antes = c;
    }
    l
}

/// Faz algo além de ler arquivo e olhar o git? É o mínimo para dizer que conferiu.
fn exercita(cmd: &str) -> bool {
    const SO_OLHA: &[&str] = &[
        "git", "ls", "cat", "head", "tail", "grep", "egrep", "rg", "find", "fd", "sed", "awk", "wc", "cd", "echo", "printf", "pwd", "which", "type",
        "tree", "sleep", "sort", "uniq", "cut", "tr", "diff", "stat", "file", "du", "true", "false", "test", "[", "export", "set", "date", "less", "env", "ps", "kill", "mkdir", "command",
    ];
    pedacos(cmd).iter().any(|p| {
        let primeira = sem_ambiente(p.trim()).split_whitespace().next().unwrap_or("");
        let programa = primeira.rsplit('/').next().unwrap_or("");
        !programa.is_empty() && !primeira.starts_with('#') && !SO_OLHA.contains(&programa)
    })
}

/// O app sabe observar este comando? Um comando que ele não observa nunca prova uma tarefa.
pub fn reconhece(cmd: &str) -> bool {
    classificar(cmd).is_some()
}

/// Passar sem ter rodado nenhum teste não prova nada. Só dá para saber nas
/// ferramentas que dizem quantos testes rodaram.
pub fn rodou_algum_teste(cmd: &str, total: i64) -> bool {
    let conta = matches!(classificar(cmd), Some(("UNIT", Ferramenta::Cargo | Ferramenta::Pytest | Ferramenta::Jest | Ferramenta::Unittest | Ferramenta::Variada)));
    !conta || total > 0
}

/// `|` (sozinho), `;` ou `||` escondem o código de saída do comando que importa.
pub fn mascara_codigo(cmd: &str) -> bool {
    cmd.contains(';') || cmd.contains('|')
}

// ---------------------------------------------------------------------
// Ler o resultado
// ---------------------------------------------------------------------

#[derive(Default)]
struct Contagem {
    total: i64,
    aprovados: i64,
    falhos: i64,
    /// Se a saída trouxe contagem de testes de algum jeito.
    achou: bool,
}

/// Número que vem logo antes de `palavra` na linha ("12 passed" → 12).
fn numero_antes(linha: &str, palavra: &str) -> Option<i64> {
    let i = linha.find(palavra)?;
    linha[..i].trim_end().rsplit(|c: char| !c.is_ascii_digit()).next()?.parse().ok()
}

/// `npm test` chama o que o projeto usar. Node: "ℹ pass 4" (ou "# pass 4");
/// Mocha: "4 passing (10ms)"; Playwright: "4 passed (3.2s)".
fn contar_outros_de_js(saida: &str, c: &mut Contagem) {
    for l in saida.lines().map(str::trim) {
        let palavras: Vec<&str> = l.split_whitespace().collect();
        let (n, passou) = match palavras.as_slice() {
            ["ℹ" | "#", p @ ("pass" | "fail"), n] => (*n, *p == "pass"),
            [n, p @ ("passing" | "failing" | "passed" | "failed"), ..] => (*n, p.starts_with("pass")),
            _ => continue,
        };
        let Ok(n) = n.parse::<i64>() else { continue };
        if passou {
            c.aprovados += n;
        } else {
            c.falhos += n;
        }
        c.achou |= n > 0;
    }
}

/// Número que vem logo depois de `chave` ("Failures: 2" → 2).
fn numero_depois(linha: &str, chave: &str) -> Option<i64> {
    let (_, r) = linha.split_once(chave)?;
    r.trim_start().split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()
}

/// Maven e PHPUnit ("Tests run: 4, Failures: 1, Errors: 0", "Tests: 5, Assertions: 6, Failures: 1."),
/// PHPUnit sem falha ("OK (5 tests, 6 assertions)"), .NET ("Failed: 0, Passed: 5"), nextest
/// ("4 tests run: 4 passed"), Bun ("4 pass"), Deno ("ok | 5 passed | 0 failed") e RSpec ("5 examples, 1 failure").
fn contar_variada(saida: &str, c: &mut Contagem) {
    let mut maven = None;
    for l in saida.lines().map(str::trim) {
        let palavras: Vec<&str> = l.split_whitespace().collect();
        let n = |chave: &str| numero_depois(l, chave).unwrap_or(0);
        let (total, falhos) = if let Some(t) = numero_depois(l, "Tests run:") {
            // O Maven repete a soma no fim: vale a maior linha.
            let desta = (t, n("Failures:") + n("Errors:"));
            maven = maven.max(Some(desta));
            continue;
        } else if let (Some(f), Some(p)) = (numero_depois(l, "Failed:"), numero_depois(l, "Passed:")) {
            (p + f, f)
        } else if l.starts_with("OK (") {
            (numero_antes(l, " test").unwrap_or(0), 0)
        } else if l.contains("Assertions:") {
            (n("Tests:"), n("Failures:") + n("Errors:"))
        } else if l.contains(" tests run:") || l.starts_with("ok | ") || l.starts_with("FAILED | ") || l.starts_with("Tests:") {
            let (p, f) = (numero_antes(l, " passed").unwrap_or(0), numero_antes(l, " failed").unwrap_or(0));
            (p + f, f)
        } else if l.contains(" example") && l.contains(" failure") {
            (numero_antes(l, " example").unwrap_or(0), numero_antes(l, " failure").unwrap_or(0))
        } else if let [q, p @ ("pass" | "fail")] = palavras.as_slice() {
            let q = q.parse().unwrap_or(0);
            (q, if *p == "fail" { q } else { 0 })
        } else {
            continue;
        };
        c.aprovados += (total - falhos).max(0);
        c.falhos += falhos;
        c.achou |= total > 0;
    }
    if let Some((total, falhos)) = maven {
        c.aprovados += (total - falhos).max(0);
        c.falhos += falhos;
        c.achou |= total > 0;
    }
}

fn contar(f: Ferramenta, saida: &str) -> Contagem {
    let mut c = Contagem::default();
    match f {
        // "test result: ok. 69 passed; 0 failed; 1 ignored; ..." (uma linha por binário de teste)
        Ferramenta::Cargo => {
            for l in saida.lines().filter(|l| l.trim_start().starts_with("test result:")) {
                if let (Some(p), Some(f)) = (numero_antes(l, " passed"), numero_antes(l, " failed")) {
                    c.aprovados += p;
                    c.falhos += f;
                    c.achou = true;
                }
            }
        }
        // "=== 3 passed, 1 failed in 0.12s ===" ou "3 passed in 0.5s"
        Ferramenta::Pytest => {
            for l in saida.lines().filter(|l| l.contains(" passed") || l.contains(" failed")) {
                if l.contains(" in ") && (l.contains("=") || l.contains("s")) {
                    let p = numero_antes(l, " passed").unwrap_or(0);
                    let f = numero_antes(l, " failed").unwrap_or(0);
                    if p + f > 0 {
                        c.aprovados = p;
                        c.falhos = f;
                        c.achou = true;
                    }
                }
            }
        }
        // jest: "Tests:       1 failed, 2 passed, 3 total"; vitest: "Tests  1 failed | 2 passed (3)"
        Ferramenta::Jest => {
            for l in saida.lines().map(str::trim_start).filter(|l| l.starts_with("Tests")) {
                let p = numero_antes(l, " passed").unwrap_or(0);
                let f = numero_antes(l, " failed").unwrap_or(0);
                if p + f > 0 {
                    c.aprovados = p;
                    c.falhos = f;
                    c.achou = true;
                }
            }
            if !c.achou {
                contar_outros_de_js(saida, &mut c);
            }
        }
        // "Ran 4 tests in 0.001s" e, se falhou, "FAILED (failures=1, errors=1)"
        Ferramenta::Unittest => {
            let depois = |l: &str, chave: &str| -> i64 {
                l.split_once(chave).and_then(|(_, r)| r.split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()).unwrap_or(0)
            };
            let rodaram = saida.lines().filter(|l| l.starts_with("Ran ")).map(|l| depois(l, "Ran ")).last().unwrap_or(0);
            let falhos = saida
                .lines()
                .filter(|l| l.starts_with("FAILED ("))
                .map(|l| depois(l, "failures=") + depois(l, "errors="))
                .last()
                .unwrap_or(0);
            if rodaram > 0 {
                c.falhos = falhos.min(rodaram);
                c.aprovados = rodaram - c.falhos;
                c.achou = true;
            }
        }
        // Quem está por trás (`make test`) pode ser qualquer um: tenta os outros formatos também.
        Ferramenta::Variada => {
            contar_variada(saida, &mut c);
            for outro in [Ferramenta::Cargo, Ferramenta::Pytest, Ferramenta::Jest, Ferramenta::Unittest] {
                if !c.achou {
                    c = contar(outro, saida);
                }
            }
        }
        // go conta pacotes, não testes: só se sabe se passou ou falhou.
        Ferramenta::Go | Ferramenta::Tsc | Ferramenta::Outra => {}
    }
    c.total = c.aprovados + c.falhos;
    c
}

/// A saída diz, por si só, que falhou?
fn saida_falhou(f: Ferramenta, saida: &str) -> bool {
    match f {
        Ferramenta::Cargo => saida.contains("could not compile") || saida.contains("error[E") || saida.contains("test result: FAILED"),
        Ferramenta::Tsc => saida.lines().any(|l| l.contains("error TS")),
        Ferramenta::Go => saida.lines().any(|l| l.starts_with("FAIL") || l.starts_with("--- FAIL")),
        _ => false,
    }
}

/// A saída diz, por si só, que deu certo?
fn saida_passou(f: Ferramenta, saida: &str) -> bool {
    match f {
        Ferramenta::Cargo => saida.lines().any(|l| l.trim_start().starts_with("Finished")) || saida.contains("test result: ok."),
        Ferramenta::Go => saida.lines().any(|l| l.starts_with("ok ") || l.starts_with("ok\t")),
        _ => false,
    }
}

/// "Exit code 101\n..." é como o Claude Code devolve o comando que saiu com erro.
fn codigo_de_saida(texto: &str) -> Option<i32> {
    texto.strip_prefix("Exit code ")?.split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()
}

pub fn observar(cmd: &str, texto: &str, erro: bool) -> Option<Observacao> {
    let (tipo, ferramenta) = classificar(cmd)?;
    // Erro sem "Exit code N": o comando não rodou (bloqueado, interrompido). Não é resultado.
    if erro && codigo_de_saida(texto).is_none() {
        return None;
    }
    let mut c = contar(ferramenta, texto);
    let falhou_pelo_texto = saida_falhou(ferramenta, texto) || c.falhos > 0;
    let passou_pelo_texto = saida_passou(ferramenta, texto) || (c.achou && c.falhos == 0 && c.aprovados > 0);

    let status = if falhou_pelo_texto {
        "FAIL"
    } else if passou_pelo_texto {
        "PASS"
    } else if !mascara_codigo(cmd) {
        // Sem `|` nem `;`, o código de saída é o do próprio comando.
        if erro { "FAIL" } else { "PASS" }
    } else {
        return None;
    };
    if status == "PASS" && c.falhos > 0 {
        c = Contagem::default();
    }
    Some(Observacao {
        comando: limpar_comando(cmd),
        tipo,
        status,
        total: c.total,
        aprovados: c.aprovados,
        falhos: c.falhos,
        saida: cortar(texto, MAX_SAIDA),
    })
}

// ---------------------------------------------------------------------
// Segredos e tamanho
// ---------------------------------------------------------------------

const NOMES_SENSIVEIS: &[&str] = &["TOKEN", "SECRET", "PASSWORD", "PASSWD", "KEY", "AUTH", "CREDENTIAL"];

/// Esconde o valor de `CHAVE=valor` quando o nome parece segredo, e corta o comando.
fn limpar_comando(cmd: &str) -> String {
    let limpo: Vec<String> = cmd
        .split_whitespace()
        .map(|t| match t.split_once('=') {
            Some((nome, _))
                if !nome.is_empty()
                    && nome.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
                    && NOMES_SENSIVEIS.iter().any(|s| nome.to_ascii_uppercase().contains(s)) =>
            {
                format!("{nome}=***")
            }
            _ => t.to_string(),
        })
        .collect();
    cortar(&limpo.join(" "), MAX_COMANDO)
}

fn cortar(s: &str, max: usize) -> String {
    if s.len() <= max {
        return s.to_string();
    }
    let mut fim = max;
    while !s.is_char_boundary(fim) {
        fim -= 1;
    }
    format!("{}…", &s[..fim])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn npm_test_conta_os_testes_de_node_mocha_e_playwright() {
        let ve = |saida: &str, erro| observar("npm test", saida, erro).map(|o| (o.status, o.total, o.falhos)).unwrap();
        assert_eq!(ve("✔ lista (2ms)\nℹ tests 4\nℹ suites 0\nℹ pass 4\nℹ fail 0\nℹ duration_ms 1018", false), ("PASS", 4, 0));
        assert_eq!(ve("Exit code 1\n# tests 3\n# pass 2\n# fail 1", true), ("FAIL", 3, 1));
        assert_eq!(ve("  4 passing (10ms)", false), ("PASS", 4, 0));
        assert_eq!(ve("Exit code 1\n  1 failed\n    a.spec.ts\n  3 passed (3.2s)", true), ("FAIL", 4, 1));
        assert_eq!(ve("ℹ tests 0\nℹ pass 0\nℹ fail 0", false), ("PASS", 0, 0));
        assert!(!rodou_algum_teste("npm test", 0));
    }
    use serde_json::json;

    #[test]
    fn unittest_do_python_e_contado() {
        let o = observar("python -m unittest test_carrinho", "....\n-----\nRan 4 tests in 0.001s\n\nOK", false).unwrap();
        assert_eq!((o.status, o.total, o.falhos), ("PASS", 4, 0));
        let o = observar("python3 -m unittest", "Exit code 1\nRan 4 tests in 0.001s\n\nFAILED (failures=1, errors=1)", true).unwrap();
        assert_eq!((o.status, o.total, o.falhos), ("FAIL", 4, 2));
    }

    #[test]
    fn zero_testes_nao_prova_nada() {
        assert!(!rodou_algum_teste("cargo test nao_existe", 0) && rodou_algum_teste("cargo test", 3));
        assert!(rodou_algum_teste("cargo build", 0) && rodou_algum_teste("go test ./...", 0));
        assert!(reconhece("cd api && go vet ./...") && !reconhece("echo ok") && !reconhece("true"));
    }

    #[test]
    fn build_nao_e_teste_mas_build_com_teste_e() {
        assert!(!e_teste("npm run build") && !e_teste("cargo check") && !e_teste("npx eslint ."));
        assert!(e_teste("npm test") && e_teste("npm run build && npm test") && e_teste("go test ./..."));
        assert!(!rodou_algum_teste("cargo build && cargo test", 0));
    }

    #[test]
    fn conhece_os_testadores_mais_usados() {
        for c in [
            "pnpm test", "pnpm run test", "npm run test:unit", "yarn test", "bun test", "bun run test", "npx playwright test", "pnpm exec vitest run", "make test",
            "mvn test", "./gradlew test", "dotnet test", "php artisan test", "cargo nextest run", "uv run pytest -q", "deno test", "bundle exec rspec",
        ] {
            assert!(e_teste(c), "{c}");
            assert!(!rodou_algum_teste(c, 0), "sem contagem, {c} não prova");
        }
        for c in ["pnpm build", "yarn build", "npm run typecheck", "npx tsc --noEmit", "npm run lint", "npx eslint ."] {
            assert!(reconhece(c) && !e_teste(c), "{c}");
        }
        assert!(!reconhece("npm run dev") && !reconhece("npm build") && !reconhece("npm install") && !reconhece("npm run tester"));
    }

    #[test]
    fn conta_os_testes_de_cada_um() {
        let ve = |cmd: &str, saida: &str| observar(cmd, saida, false).map(|o| (o.status, o.total, o.falhos)).unwrap();
        assert_eq!(ve("mvn test", "Tests run: 2, Failures: 0, Errors: 0, Skipped: 0\nTests run: 6, Failures: 1, Errors: 0, Skipped: 0"), ("FAIL", 6, 1));
        assert_eq!(ve("dotnet test", "Passed!  - Failed:     0, Passed:     5, Skipped:     0, Total:     5"), ("PASS", 5, 0));
        assert_eq!(ve("phpunit", "OK (5 tests, 6 assertions)"), ("PASS", 5, 0));
        assert_eq!(ve("phpunit", "Tests: 5, Assertions: 6, Failures: 1."), ("FAIL", 5, 1));
        assert_eq!(ve("php artisan test", "  Tests:    1 failed, 4 passed (9 assertions)"), ("FAIL", 5, 1));
        assert_eq!(ve("cargo nextest run", "     Summary [   0.1s] 4 tests run: 4 passed, 0 skipped"), ("PASS", 4, 0));
        assert_eq!(ve("bun test", " 3 pass\n 1 fail\nRan 4 tests across 1 file."), ("FAIL", 4, 1));
        assert_eq!(ve("deno test", "ok | 5 passed | 0 failed (12ms)"), ("PASS", 5, 0));
        assert_eq!(ve("make test", "== 3 passed in 0.12s =="), ("PASS", 3, 0));
        assert_eq!(ve("make test", "test result: ok. 7 passed; 0 failed; 0 ignored"), ("PASS", 7, 0));
        assert_eq!(ve("./gradlew test", "BUILD SUCCESSFUL in 3s"), ("PASS", 0, 0));
    }

    #[test]
    fn so_olhar_nao_e_conferir() {
        for c in ["git diff 2>&1 | head -50", "cat a.ts && ls", "grep -n \"a|npm test\" x", "cd web; git status", "echo oi", "A=1 cat x"] {
            assert!(!exercita(c), "{c}");
        }
        for c in ["npm test", "cd web && npx playwright test", "curl -s localhost:3000", "PORT=3001 node server.js &", "timeout 20 npm run dev"] {
            assert!(exercita(c), "{c}");
        }
        let viu = |saida: &str, erro| {
            let mut o = Observador::default();
            o.linha(&uso("t", "npm test"));
            o.linha(&resultado("t", saida, erro));
            o.conferencia
        };
        assert!(!viu("O usuário negou este pedido no Horlux.", true).exercitou);
        let c = viu("Exit code 1\n1 failing", true);
        assert!(c.exercitou && c.ultimos["npm test"] == false);
    }

    fn uso(id: &str, cmd: &str) -> String {
        json!({"type":"assistant","message":{"role":"assistant","content":[
            {"type":"tool_use","id":id,"name":"Bash","input":{"command":cmd,"description":"x"}}]}})
        .to_string()
    }

    fn resultado(id: &str, texto: &str, erro: bool) -> String {
        json!({"type":"user","message":{"role":"user","content":[
            {"type":"tool_result","tool_use_id":id,"content":texto,"is_error":erro}]},
            "parent_tool_use_id":null,"session_id":"s"})
        .to_string()
    }

    fn rodar(cmd: &str, saida: &str, erro: bool) -> Vec<Observacao> {
        let mut o = Observador::default();
        assert!(o.linha(&uso("t1", cmd)).is_empty(), "o uso sozinho não conclui nada");
        o.linha(&resultado("t1", saida, erro))
    }

    // Linhas reais capturadas do `claude -p --output-format stream-json --verbose`.
    const REAL_USO: &str = r#"{"type":"assistant","message":{"model":"claude-sonnet-5-5","id":"msg_1","type":"message","role":"assistant","content":[{"type":"tool_use","id":"toolu_01J8vsR7kY5EH4Dmea8PHjTu","name":"Bash","input":{"command":"cargo check","description":"Print oi"},"caller":{"type":"direct"}}],"stop_reason":null}}"#;
    #[test]
    fn saida_grande_e_lida_do_arquivo() {
        let arquivo = std::env::temp_dir().join(format!("horlux-saida-{}.txt", std::process::id()));
        std::fs::write(&arquivo, format!("{}\ntest result: FAILED. 11 passed; 1 failed; 0 ignored\n", "x\n".repeat(9000))).unwrap();
        let mut o = Observador::default();
        o.linha(r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"a","name":"Bash","input":{"command":"cargo test; true"}}]}}"#);
        let volta = serde_json::json!({"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"a","is_error":false,"content":"<persisted-output> Preview: x"}]},"tool_use_result":{"persistedOutputPath":arquivo}});
        let visto = o.linha(&volta.to_string());
        let _ = std::fs::remove_file(&arquivo);
        assert_eq!((visto[0].status, visto[0].aprovados, visto[0].falhos), ("FAIL", 11, 1));
    }

    const REAL_RESULTADO: &str = r#"{"type":"user","message":{"role":"user","content":[{"tool_use_id":"toolu_01J8vsR7kY5EH4Dmea8PHjTu","type":"tool_result","content":"    Finished `dev` profile [unoptimized + debuginfo] target(s) in 5.61s","is_error":false}]},"parent_tool_use_id":null,"session_id":"adabedb6","tool_use_result":{"stdout":"x","stderr":"","interrupted":false}}"#;

    #[test]
    fn reads_the_real_stream_format() {
        let mut o = Observador::default();
        assert!(o.linha(REAL_USO).is_empty());
        let r = o.linha(REAL_RESULTADO);
        assert_eq!(r.len(), 1);
        assert_eq!((r[0].comando.as_str(), r[0].tipo, r[0].status), ("cargo check", "BUILD", "PASS"));
    }

    /// Duas linhas reais: o Claude Code rodando `cargo check` neste projeto.
    const REAL_CARGO_CHECK: &str = include_str!("fixtures/stream_cargo_check.jsonl");

    #[test]
    fn replays_a_real_claude_code_session() {
        let mut o = Observador::default();
        let observacoes: Vec<_> = REAL_CARGO_CHECK.lines().flat_map(|l| o.linha(l)).collect();
        assert_eq!(observacoes.len(), 1);
        let r = &observacoes[0];
        assert_eq!(r.comando, "cargo check --manifest-path src-tauri/Cargo.toml");
        assert_eq!((r.tipo, r.status), ("BUILD", "PASS"));
        assert!(r.saida.contains("Finished"), "a saída completa fica para o arquivo de log");
    }

    #[test]
    fn cargo_test_counts_across_binaries() {
        let saida = "running 2 tests\ntest result: ok. 69 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 1.76s\n\nrunning 1 test\ntest result: ok. 3 passed; 0 failed; 0 ignored; 0 measured\n";
        let r = rodar("cd src-tauri && cargo test --lib", saida, false);
        assert_eq!((r[0].tipo, r[0].status, r[0].total, r[0].aprovados, r[0].falhos), ("UNIT", "PASS", 72, 72, 0));
    }

    #[test]
    fn failing_cargo_test_is_fail_with_counts() {
        let saida = "Exit code 101\ntest brain::x ... FAILED\ntest result: FAILED. 48 passed; 1 failed; 1 ignored; 0 measured; 0 filtered out\n";
        let r = rodar("cargo test --lib", saida, true);
        assert_eq!((r[0].status, r[0].total, r[0].aprovados, r[0].falhos), ("FAIL", 49, 48, 1));
    }

    #[test]
    fn a_pipe_cannot_hide_a_failure() {
        // `| grep` devolve 0 mesmo com teste falhando: o texto manda, não o código de saída.
        let saida = "test result: FAILED. 0 passed; 1 failed; 0 ignored";
        let r = rodar("cargo test 2>&1 | grep result", saida, false);
        assert_eq!((r[0].status, r[0].falhos), ("FAIL", 1));
    }

    #[test]
    fn a_piped_command_with_unreadable_output_is_ignored() {
        // Sem contagem e sem "Finished": não dá para afirmar nada, então não registra.
        assert!(rodar("cargo test | tail -3", "...", false).is_empty());
        assert!(rodar("npm test; echo $?", "ok", false).is_empty());
    }

    #[test]
    fn plain_command_trusts_the_exit_code() {
        assert_eq!(rodar("npm run build", "built in 8s", false)[0].status, "PASS");
        let r = rodar("npm run build", "Exit code 1\nerror: x", true);
        assert_eq!((r[0].tipo, r[0].status), ("BUILD", "FAIL"));
    }

    #[test]
    fn blocked_or_interrupted_command_is_not_a_result() {
        let bloqueado = "cargo test was blocked. For security, Claude Code may only run ...";
        assert!(rodar("cargo test", bloqueado, true).is_empty());
    }

    #[test]
    fn tsc_errors_fail_and_clean_run_passes() {
        let r = rodar("npx tsc --noEmit", "Exit code 2\nsrc/a.ts(3,5): error TS2304: Cannot find name 'x'.", true);
        assert_eq!(r[0].status, "FAIL");
        assert_eq!(rodar("npx tsc --noEmit", "", false)[0].status, "PASS");
    }

    #[test]
    fn pytest_vitest_and_go_summaries() {
        let r = rodar("pytest -q", "Exit code 1\n== 3 passed, 1 failed in 0.12s ==", true);
        assert_eq!((r[0].status, r[0].aprovados, r[0].falhos), ("FAIL", 3, 1));
        let r = rodar("npm test", " Tests  1 failed | 2 passed (3)\n", false);
        assert_eq!((r[0].status, r[0].aprovados, r[0].falhos), ("FAIL", 2, 1));
        let r = rodar("go test ./...", "Exit code 1\nok  \tapp/x\t0.3s\nFAIL\tapp/y\t0.1s\n", true);
        assert_eq!(r[0].status, "FAIL");
        assert_eq!(rodar("go test ./...", "ok  \tapp/x\t0.3s\n", false)[0].status, "PASS");
    }

    #[test]
    fn only_commands_that_start_with_a_test_tool_count() {
        assert!(rodar("echo \"cargo test passou\"", "cargo test passou", false).is_empty());
        assert!(rodar("git commit -m \"fix cargo test\"", "[main abc] fix", false).is_empty());
        assert!(rodar("ls src", "a b", false).is_empty());
        // Mas dentro de uma cadeia, com ambiente na frente, conta.
        let r = rodar("cd src-tauri && RUST_LOG=debug cargo clippy -- -D warnings", "Finished `dev`", false);
        assert_eq!(r[0].tipo, "LINT");
    }

    #[test]
    fn secrets_in_the_command_are_masked() {
        let r = rodar("API_TOKEN=abc123 DB_PASSWORD=xyz cargo test", "test result: ok. 1 passed; 0 failed", false);
        assert_eq!(r[0].comando, "API_TOKEN=*** DB_PASSWORD=*** cargo test");
        assert!(!r[0].comando.contains("abc123"));
    }

    #[test]
    fn subagent_events_and_other_tools_are_ignored() {
        let mut o = Observador::default();
        let sub = json!({"type":"assistant","parent_tool_use_id":"x","message":{"content":[
            {"type":"tool_use","id":"t","name":"Bash","input":{"command":"cargo test"}}]}})
        .to_string();
        o.linha(&sub);
        assert!(o.linha(&resultado("t", "test result: ok. 1 passed; 0 failed", false)).is_empty());
        let read = json!({"type":"assistant","message":{"content":[
            {"type":"tool_use","id":"r","name":"Read","input":{"file_path":"/a"}}]}})
        .to_string();
        o.linha(&read);
        assert!(o.linha(&resultado("r", "conteúdo", false)).is_empty());
    }

    #[test]
    fn result_content_can_be_a_list_of_text_blocks() {
        let mut o = Observador::default();
        o.linha(&uso("t", "cargo test"));
        let l = json!({"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t","is_error":false,
            "content":[{"type":"text","text":"test result: ok. 4 passed; 0 failed"}]}]}})
        .to_string();
        let r = o.linha(&l);
        assert_eq!((r[0].status, r[0].aprovados), ("PASS", 4));
    }

    #[test]
    fn garbage_lines_and_huge_output_are_safe() {
        let mut o = Observador::default();
        assert!(o.linha("não é json").is_empty());
        assert!(o.linha("{}").is_empty());
        let grande = "x".repeat(MAX_SAIDA * 2) + "\ntest result: ok. 1 passed; 0 failed";
        let r = rodar("cargo test", &grande, false);
        assert!(r[0].saida.len() <= MAX_SAIDA + 4, "log cortado");
        assert!(rodar(&format!("cargo test {}", "a".repeat(2000)), "test result: ok. 1 passed; 0 failed", false)[0].comando.len() <= MAX_COMANDO + 4);
    }
}
