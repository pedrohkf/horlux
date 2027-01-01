//! O porteiro: o hook que o Claude Code chama antes de cada leitura. Arquivo grande não abre inteiro, porque quem
//! lê isso é o Leitor (ver `leitura.rs`), e os trechos de um mesmo arquivo somam. Quem edita só abre arquivo grande
//! depois de perguntar ao Leitor onde fica o que vai mudar. O próprio Leitor também tem limite.
//!
//! A conta fica em `~/.horlux/porteiro/<conversa>`: as linhas zeram a cada mensagem, e a pergunta vale até o fim
//! da conversa. Na dúvida (sem pasta, sem conversa, comando que só o shell resolve), deixa passar.

use std::io::{Read, Seek, Write};
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

/// Linhas que um comando de terminal pode despejar de arquivos.
const DESPEJO_MAX: usize = 200;
/// Linhas em volta de cada achado do Grep.
const CONTEXTO_MAX: u64 = 20;
const PERGUNTA: &str = "mcp__horlux__code_ask";
/// Conversa sem uso por mais tempo que isto perde a conta.
const GUARDA: std::time::Duration = std::time::Duration::from_secs(7 * 24 * 3600);

struct Limites {
    /// Arquivo de código maior que isto só abre em trechos.
    inteiro: usize,
    trecho: usize,
    /// Linhas de um mesmo arquivo grande, somando os trechos.
    total: usize,
    /// Arquivos e buscas por mensagem. Zero: sem limite.
    arquivos: usize,
    buscas: usize,
    /// Só abre arquivo grande depois de perguntar ao Leitor.
    pergunta_antes: bool,
    /// O próprio Leitor, que não tem a quem perguntar.
    leitor: bool,
}

const PLANEJA: Limites = Limites { inteiro: 150, trecho: 80, total: 240, arquivos: 0, buscas: 0, pergunta_antes: false, leitor: false };
const CONFERE: Limites = Limites { total: 400, ..PLANEJA };
const EDITA: Limites = Limites { trecho: 100, total: 800, pergunta_antes: true, ..PLANEJA };
/// Acima de 100 mil tokens o Haiku encarece.
const LEITOR: Limites = Limites { inteiro: 400, trecho: 400, total: 1200, arquivos: 15, buscas: 25, pergunta_antes: false, leitor: true };

impl Limites {
    fn do_modo(modo: &str) -> Limites {
        match modo {
            "edita" => EDITA,
            "confere" => CONFERE,
            "leitor" => LEITOR,
            _ => PLANEJA,
        }
    }

    fn saida(&self) -> &'static str {
        if self.leitor { "Responda com o que você já tem; o que faltou ver vai em NÃO ACHEI." } else { "Só quer entender, ou não sabe onde fica: pergunte ao Leitor com code_ask, que ele aponta as linhas." }
    }
}

fn linhas(arquivo: &Path) -> usize {
    std::fs::read(arquivo).map_or(0, |b| b.iter().filter(|c| **c == b'\n').count())
}

/// Documento, imagem e o que está fora do projeto não contam.
fn codigo(arquivo: &Path, pasta: &Path) -> bool {
    let ext = arquivo.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    arquivo.starts_with(pasta) && !["md", "mdx", "txt", "png", "jpg", "jpeg", "webp", "gif", "pdf"].contains(&ext.as_str())
}

/// O motivo de não abrir, se for o caso.
fn barrar(entrada: &Value, pasta: &Path, lim: &Limites) -> Option<String> {
    let caminho = pasta.join(entrada["file_path"].as_str()?);
    if entrada["limit"].as_u64().is_some_and(|l| l as usize <= lim.trecho) || !codigo(&caminho, pasta) {
        return None;
    }
    let n = linhas(&caminho);
    (n > lim.inteiro).then(|| format!("O arquivo tem {n} linhas. Abra só o trecho que decide, com offset e limit de até {}. {}", lim.trecho, lim.saida()))
}

/// Padrão de busca que casa com o arquivo inteiro.
fn casa_tudo(padrao: &str) -> bool {
    let p = padrao.trim_matches(|c| matches!(c, '^' | '$' | '(' | ')'));
    ["", ".", ".*", ".+", "\\s*", "\\S", "\\S+", "\\w", "\\w+"].contains(&p)
}

/// Grep que devolve o arquivo em vez de achar um ponto nele: padrão que casa com tudo, ou contexto enorme.
fn barrar_busca(entrada: &Value, lim: &Limites) -> Option<String> {
    if entrada["output_mode"] != "content" {
        return None;
    }
    let contexto: u64 = ["-A", "-B", "-C", "context"].iter().filter_map(|k| entrada[*k].as_u64()).sum();
    (casa_tudo(entrada["pattern"].as_str().unwrap_or("")) || contexto > CONTEXTO_MAX)
        .then(|| format!("Esta busca devolve o arquivo, não um ponto dele. Busque um nome exato com até {CONTEXTO_MAX} linhas em volta. {}", lim.saida()))
}

/// As palavras de um comando, sem as aspas. `None`: tem algo que só o shell resolve.
fn palavras_do_comando(t: &str) -> Option<Vec<String>> {
    let (mut l, mut atual, mut aspa, mut aberta) = (vec![], String::new(), None, false);
    for c in t.chars() {
        match (aspa, c) {
            (Some(a), c) if a == c => aspa = None,
            (Some('\''), c) => atual.push(c),
            (_, '`' | '\\') => return None,
            (Some(_), c) => atual.push(c),
            (None, '\'' | '"') => (aspa, aberta) = (Some(c), true),
            (None, c) if c.is_whitespace() => {
                if aberta || !atual.is_empty() {
                    l.push(std::mem::take(&mut atual));
                }
                aberta = false;
            }
            (None, c) => atual.push(c),
        }
    }
    if aberta || !atual.is_empty() {
        l.push(atual);
    }
    aspa.is_none().then_some(l)
}

/// Quantas linhas `sed -n 'A,Bp'` mostra de um arquivo com `total`.
fn linhas_do_sed(expressao: &str, total: usize) -> Option<usize> {
    expressao.split(';').map(str::trim).filter(|p| !p.is_empty()).map(|p| {
        let p = p.strip_suffix('p')?;
        let (a, b) = p.split_once(',').unwrap_or((p, p));
        let n = |t: &str| if t.trim() == "$" { Some(total) } else { t.trim().parse().ok() };
        let (a, b): (usize, usize) = (n(a)?, n(b)?);
        Some((b.min(total) + 1).saturating_sub(a.max(1)))
    }).sum()
}

/// `head` e `tail`: quantas linhas pedem (`usize::MAX`: até o fim) e os arquivos. `None`: em bytes, não dá para contar.
fn pontas(resto: &[String]) -> Option<(usize, Vec<&str>)> {
    // `tail -n +20`: do começo pedido até o fim.
    let valor = |v: &str| if v.starts_with('+') { usize::MAX } else { v.trim_start_matches('-').parse().unwrap_or(10) };
    let (mut n, mut arquivos, mut i) = (10, vec![], 0);
    while i < resto.len() {
        match resto[i].as_str() {
            a if a.starts_with("-c") || a.starts_with("--bytes") => return None,
            "-n" | "--lines" => {
                n = resto.get(i + 1).map_or(10, |v| valor(v));
                i += 1;
            }
            a if a.starts_with("--lines=") => n = valor(&a[8..]),
            a if a.starts_with("-n") => n = valor(&a[2..]),
            a if a.starts_with('-') && a[1..].parse::<usize>().is_ok() => n = valor(a),
            a if a.starts_with('-') => {}
            a => arquivos.push(a),
        }
        i += 1;
    }
    Some((n, arquivos))
}

/// O que este comando simples despeja: cada arquivo e quantas linhas dele.
fn despeja(palavras: &[String], pasta: &Path) -> Vec<(PathBuf, usize)> {
    let Some((programa, resto)) = palavras.split_first() else { return vec![] };
    let nomes: Vec<&str> = resto.iter().map(String::as_str).filter(|a| !a.starts_with('-')).collect();
    let inteiros = |l: &[&str]| l.iter().map(|a| (pasta.join(a), linhas(&pasta.join(a)))).collect();
    match programa.as_str() {
        "cat" | "nl" | "less" | "more" | "bat" => inteiros(&nomes),
        "head" | "tail" => pontas(resto).map_or(vec![], |(n, l)| l.iter().map(|a| (pasta.join(a), linhas(&pasta.join(a)).min(n))).collect()),
        "sed" if resto.first().is_some_and(|a| a == "-n") => match &resto[1..] {
            [expressao, arquivos @ ..] => arquivos.iter().map(|a| (pasta.join(a), linhas_do_sed(expressao, linhas(&pasta.join(a))).unwrap_or(0))).collect(),
            _ => vec![],
        },
        "grep" if nomes.first().is_some_and(|p| casa_tudo(p)) => inteiros(&nomes[1..]),
        "git" if nomes.first() == Some(&"show") => nomes[1..].iter().filter_map(|a| {
            let (_, arquivo) = a.split_once(':')?;
            let r = std::process::Command::new("git").arg("-C").arg(pasta).args(["show", a]).output().ok().filter(|r| r.status.success())?;
            Some((pasta.join(arquivo), r.stdout.iter().filter(|c| **c == b'\n').count()))
        }).collect(),
        _ => vec![],
    }
}

/// O que vem depois de um `|` e reduz o que aparece.
fn filtra(cano: &str) -> bool {
    let Some(p) = palavras_do_comando(cano) else { return true };
    match p.first().map(String::as_str) {
        None | Some("cat" | "nl" | "less" | "more" | "bat" | "tee" | "sort") => false,
        Some("grep") => !p[1..].iter().any(|a| !a.starts_with('-') && casa_tudo(a)),
        Some("head" | "tail") => pontas(&p[1..]).is_none_or(|(n, _)| n <= DESPEJO_MAX),
        _ => true,
    }
}

/// Os arquivos que um comando joga na conversa. Com filtro de verdade (`| grep x`), com saída para arquivo ou com
/// algo que só o shell resolve, passa.
fn do_comando(comando: &str, pasta: &Path) -> Vec<(PathBuf, usize)> {
    if comando.contains("<<") || comando.contains("$(") {
        return vec![];
    }
    let comando = comando.replace("2>&1", "").replace("2>/dev/null", "").replace("2> /dev/null", "");
    let (mut aqui, mut saiu) = (pasta.to_path_buf(), vec![]);
    for parte in comando.split(['\n', ';', '&']).filter(|p| !p.contains(['>', '<'])) {
        // Separador dentro de aspas parte o comando no lugar errado: as aspas ficam abertas e a parte passa.
        let mut canos = parte.split('|');
        let Some(p) = palavras_do_comando(canos.next().unwrap_or("")) else { continue };
        if canos.any(filtra) {
            continue;
        }
        match p.as_slice() {
            [cd, para] if cd == "cd" => aqui = aqui.join(para),
            p => saiu.extend(despeja(p, &aqui)),
        }
    }
    saiu
}

fn barrar_comando(comando: &str, pasta: &Path, lim: &Limites) -> Option<String> {
    let total: usize = do_comando(comando, pasta).iter().map(|(_, n)| n).sum();
    (total > DESPEJO_MAX).then(|| format!("Este comando despeja {total} linhas na conversa, e elas são relidas a cada passo. Abra só o trecho com Read, com offset e limit de até {}. {}", lim.trecho, lim.saida()))
}

/// O que esta chamada soma à conta: o arquivo ou a busca, e as linhas de cada arquivo grande.
fn da_chamada(ferramenta: &str, entrada: &Value, pasta: &Path, lim: &Limites) -> Vec<String> {
    let abertos = match ferramenta {
        "Bash" => do_comando(entrada["command"].as_str().unwrap_or(""), pasta),
        "Read" => entrada["file_path"].as_str().map(|a| pasta.join(a)).filter(|a| a.is_file()).map(|a| {
            let n = linhas(&a);
            let pedido = entrada["limit"].as_u64().map_or(n, |l| (l as usize).min(n));
            (a, pedido)
        }).into_iter().collect(),
        _ => return vec!["busca".into()],
    };
    let inteiro = |a: &PathBuf| a.canonicalize().unwrap_or_else(|_| a.clone());
    let raiz = inteiro(&pasta.to_path_buf());
    let mut r = vec![];
    for (a, n) in abertos.iter().map(|(a, n)| (inteiro(a), *n)).filter(|(a, n)| *n > 0 && codigo(a, &raiz)) {
        r.push(format!("arquivo {}", a.display()));
        if linhas(&a) > lim.inteiro {
            r.push(format!("linhas {n} {}", a.display()));
        }
    }
    r
}

fn das_linhas(l: &str) -> Option<(usize, &str)> {
    let (n, arquivo) = l.strip_prefix("linhas ")?.split_once(' ')?;
    Some((n.parse().ok()?, arquivo))
}

/// O motivo de recusar pelo que já foi lido nesta mensagem.
fn cobrar(feitas: &[String], novas: &[String], lim: &Limites) -> Option<String> {
    for nova in novas {
        if let Some((n, arquivo)) = das_linhas(nova) {
            let nome = Path::new(arquivo).file_name().unwrap_or_default().to_string_lossy();
            if lim.pergunta_antes && !feitas.iter().any(|f| f == "pergunta") {
                return Some(format!("{nome} é grande: quem acha o ponto é o Leitor. Pergunte com code_ask onde fica o que você vai mudar, e depois abra só o trecho que ele apontar."));
            }
            let ja: usize = feitas.iter().filter_map(|f| das_linhas(f)).filter(|(_, a)| *a == arquivo).map(|(n, _)| n).sum();
            if ja + n > lim.total {
                return Some(format!("Você já leu {ja} linhas de {nome} em trechos, e o teto é {} por arquivo. {}", lim.total, lim.saida()));
            }
        } else if nova == "busca" {
            if lim.buscas > 0 && feitas.iter().filter(|f| *f == "busca").count() >= lim.buscas {
                return Some(format!("Limite de {} buscas atingido. {}", lim.buscas, lim.saida()));
            }
        } else if lim.arquivos > 0 && !feitas.contains(nova) {
            let abertos: std::collections::BTreeSet<_> = feitas.iter().filter(|f| f.starts_with("arquivo ")).collect();
            if abertos.len() >= lim.arquivos {
                return Some(format!("Limite de {} arquivos atingido. {}", lim.arquivos, lim.saida()));
            }
        }
    }
    None
}

/// Lê e regrava a conta da conversa de uma vez: as chamadas vêm em paralelo.
fn na_conta<T>(arquivo: &Path, f: impl FnOnce(&mut Vec<String>) -> T) -> std::io::Result<T> {
    let mut a = std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(false).open(arquivo)?;
    a.lock()?;
    let mut t = String::new();
    a.read_to_string(&mut t)?;
    let mut feitas: Vec<String> = t.lines().map(String::from).collect();
    let r = f(&mut feitas);
    a.set_len(0)?;
    a.rewind()?;
    a.write_all(feitas.iter().map(|l| format!("{l}\n")).collect::<String>().as_bytes())?;
    Ok(r)
}

fn conta_da_conversa(v: &Value) -> Option<PathBuf> {
    let id = v["session_id"].as_str().filter(|i| !i.is_empty() && i.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'))?;
    let pasta = crate::brain::db::default_path().ok()?.parent()?.join("porteiro");
    std::fs::create_dir_all(&pasta).ok()?;
    Some(pasta.join(id))
}

/// Tira as contas de conversas paradas há muito tempo.
fn arrumar(pasta: &Path) {
    for e in std::fs::read_dir(pasta).into_iter().flatten().flatten() {
        let velha = e.metadata().and_then(|m| m.modified()).ok().and_then(|m| m.elapsed().ok()).is_some_and(|t| t > GUARDA);
        if velha {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

fn responder(v: &Value, lim: &Limites, conta: Option<&Path>) -> Option<String> {
    let ferramenta = v["tool_name"].as_str().unwrap_or("");
    if ferramenta == PERGUNTA {
        // Vale mesmo se o Leitor falhar: o trabalho não pode parar por causa dele.
        let _ = na_conta(conta?, |f| if !f.iter().any(|l| l == "pergunta") { f.push("pergunta".into()) });
        return None;
    }
    let (pasta, entrada) = (Path::new(v["cwd"].as_str()?), &v["tool_input"]);
    let motivo = match ferramenta {
        "Bash" => barrar_comando(entrada["command"].as_str()?, pasta, lim),
        "Grep" => barrar_busca(entrada, lim),
        "Read" => barrar(entrada, pasta, lim),
        _ => None,
    };
    if motivo.is_some() {
        return motivo;
    }
    let novas = da_chamada(ferramenta, entrada, pasta, lim);
    na_conta(conta?, |feitas| {
        let motivo = cobrar(feitas, &novas, lim);
        if motivo.is_none() {
            feitas.extend(novas);
        }
        motivo
    }).ok()?
}

/// `horlux porteiro [edita|confere|leitor]` antes de cada leitura; `horlux porteiro mensagem` quando a pessoa ou o app escreve.
pub fn porteiro() {
    let modo = std::env::args().nth(2).unwrap_or_default();
    let mut t = String::new();
    let _ = std::io::stdin().read_to_string(&mut t);
    let v: Value = serde_json::from_str(&t).unwrap_or_default();
    let conta = conta_da_conversa(&v);
    if modo == "mensagem" {
        if let Some(c) = &conta {
            let _ = na_conta(c, |f| f.retain(|l| l == "pergunta"));
            c.parent().into_iter().for_each(arrumar);
        }
        return;
    }
    if let Some(motivo) = responder(&v, &Limites::do_modo(&modo), conta.as_deref()) {
        println!("{}", json!({ "hookSpecificOutput": { "hookEventName": "PreToolUse", "permissionDecision": "deny", "permissionDecisionReason": motivo } }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn projeto(nome: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("horlux-porteiro-{nome}-{}", std::process::id()));
        std::fs::create_dir_all(d.join("src")).unwrap();
        std::fs::write(d.join("src/a.ts"), "x\n".repeat(20)).unwrap();
        d
    }

    #[test]
    fn grep_acha_ponto_mas_nao_le_o_arquivo() {
        let b = |e: Value| barrar_busca(&e, &PLANEJA).is_some();
        assert!(b(json!({ "pattern": ".", "output_mode": "content" })) && b(json!({ "pattern": "^.*$", "output_mode": "content" })));
        assert!(b(json!({ "pattern": "export", "output_mode": "content", "-A": 200 })));
        assert!(!b(json!({ "pattern": "." })) && !b(json!({ "pattern": "take:|limit", "output_mode": "content", "-C": 5 })));
    }

    #[test]
    fn terminal_nao_despeja_arquivo_grande() {
        let d = projeto("despejo");
        std::fs::write(d.join("src/g.ts"), "x\n".repeat(500)).unwrap();
        let b = |c: &str| barrar_comando(c, &d, &EDITA).is_some();
        for c in ["cat src/g.ts", "cd src && cat g.ts", "cat -n 'src/g.ts'", "sed -n '1,300p' src/g.ts", "sed -n '100,$p' src/g.ts", "head -n 400 src/g.ts", "head -300 src/g.ts", "tail -n +20 src/g.ts", "sed -n 1,150p src/g.ts; sed -n 200,350p src/g.ts",
            "cat src/g.ts | cat", "cat src/g.ts 2>/dev/null", "grep -n '' src/g.ts", "grep . src/g.ts", "cat src/g.ts | grep .", "cat src/g.ts | head -n 400"] {
            assert!(b(c), "devia barrar: {c}");
        }
        for c in ["cat src/a.ts", "cat src/g.ts | grep x", "cat src/g.ts | head -50", "cat src/g.ts | wc -l", "grep -n nome src/g.ts", "git show HEAD", "cat src/g.ts > copia", "head src/g.ts", "sed -n '10,60p' src/g.ts", "sed -i 's/a/b/' src/g.ts", "cat nao-existe", "npm test", "cat <<EOF\nsrc/g.ts\nEOF", "tail -c 100 src/g.ts", "head -c100 src/g.ts"] {
            assert!(!b(c), "devia passar: {c}");
        }
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn arquivo_grande_so_abre_em_trecho() {
        let d = projeto("porteiro");
        std::fs::write(d.join("src/g.ts"), "x\n".repeat(PLANEJA.inteiro + 1)).unwrap();
        std::fs::write(d.join("g.md"), "x\n".repeat(PLANEJA.inteiro + 1)).unwrap();
        let b = |e: Value| barrar(&e, &d, &PLANEJA).is_some();
        let g = d.join("src/g.ts");
        assert!(b(json!({ "file_path": g })) && b(json!({ "file_path": g, "offset": 10 })) && b(json!({ "file_path": "src/g.ts", "limit": 2000 })));
        assert!(!b(json!({ "file_path": g, "limit": PLANEJA.trecho })) && !b(json!({ "file_path": d.join("src/a.ts") })) && !b(json!({ "file_path": d.join("g.md") })));
        assert!(!b(json!({ "file_path": "/outro/g.ts" })) && !b(json!({})));
        let edita = |e: Value| barrar(&e, &d, &EDITA).is_some();
        assert!(b(json!({ "file_path": g, "limit": EDITA.trecho })) && !edita(json!({ "file_path": g, "limit": EDITA.trecho })));
        assert!(edita(json!({ "file_path": g })) && edita(json!({ "file_path": g, "limit": EDITA.trecho + 1 })) && !edita(json!({ "file_path": d.join("src/a.ts") })));
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn git_show_tambem_conta() {
        let d = projeto("git");
        std::fs::write(d.join("src/g.ts"), "x\n".repeat(500)).unwrap();
        for a in [&["init", "-q"][..], &["add", "."], &["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", "x"]] {
            assert!(std::process::Command::new("git").arg("-C").arg(&d).args(a).status().unwrap().success());
        }
        assert!(barrar_comando("git show HEAD:src/g.ts", &d, &EDITA).is_some() && barrar_comando("git show HEAD:src/a.ts", &d, &EDITA).is_none());
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn trechos_somam_e_quem_edita_pergunta_antes() {
        let d = projeto("conta");
        std::fs::write(d.join("src/g.ts"), "x\n".repeat(900)).unwrap();
        let conta = d.join("conta");
        let faz = |lim: &Limites, nome: &str, e: Value| responder(&json!({ "cwd": d, "tool_name": nome, "tool_input": e }), lim, Some(&conta));
        let trecho = |lim: &Limites| faz(lim, "Read", json!({ "file_path": d.join("src/g.ts"), "limit": 80 }));
        assert!(trecho(&EDITA).unwrap().contains("quem acha o ponto é o Leitor"));
        assert!(faz(&EDITA, "Read", json!({ "file_path": "src/a.ts" })).is_none(), "arquivo pequeno abre direto");
        assert!(faz(&EDITA, PERGUNTA, json!({})).is_none() && trecho(&EDITA).is_none());
        // Com o do terminal são 240, o teto de quem planeja.
        assert!(faz(&EDITA, "Bash", json!({ "command": "head -n 160 src/g.ts" })).is_none());
        assert!(trecho(&PLANEJA).unwrap().contains("já leu 240 linhas"));
        assert!(trecho(&EDITA).is_none(), "quem edita tem teto maior");
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn o_leitor_tambem_tem_teto() {
        let feitas: Vec<String> = (0..LEITOR.arquivos).map(|i| format!("arquivo {i}")).chain(vec!["busca".to_string(); LEITOR.buscas]).collect();
        assert!(cobrar(&feitas, &["arquivo 0".into()], &LEITOR).is_none());
        for nova in ["arquivo novo", "busca"] {
            let m = cobrar(&feitas, &[nova.into()], &LEITOR).unwrap();
            assert!(m.contains("NÃO ACHEI") && !m.contains("code_ask"), "{m}");
        }
        assert!(cobrar(&feitas, &["busca".into()], &EDITA).is_none());
    }
}
