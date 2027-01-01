//! O que o agente fez com as ferramentas: quantas chamou, que arquivos do projeto leu, o que
//! repetiu e quais desses arquivos aparecem no que ele entregou. Só lê o fluxo; nenhum modelo opina.
//!
//! É um piso: `cat` dentro de um laço ou de um script não diz que arquivo abriu, e fica de fora.

use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};

use serde_json::Value;

use crate::brain::metricas::{Arquivo, Atividade};

/// Nomes que se repetem pelo projeto: só valem junto com a pasta.
const GENERICOS: &[&str] = &["index", "page", "layout", "route", "mod", "main", "types", "utils", "readme", "claude"];

struct Leitura {
    arquivo: String,
    /// O que exatamente foi lido: o arquivo inteiro ou um trecho.
    trecho: String,
}

pub struct Vigia {
    pasta: PathBuf,
    a: Atividade,
    /// Leituras pedidas, esperando a resposta: a que falhou não conta.
    pendentes: HashMap<String, Vec<Leitura>>,
    /// Comandos com ferramenta guardada, esperando a resposta.
    prontas: HashMap<String, Vec<i64>>,
    vistos: HashSet<(String, String)>,
    buscas: HashSet<String>,
    /// Tudo o que ele escreveu: respostas, arquivos, pareceres.
    escrito: String,
}

impl Vigia {
    pub fn novo(pasta: &Path) -> Self {
        Self { pasta: pasta.into(), a: Default::default(), pendentes: HashMap::new(), prontas: HashMap::new(), vistos: HashSet::new(), buscas: HashSet::new(), escrito: String::new() }
    }

    pub fn linha(&mut self, linha: &str) {
        let Ok(v) = serde_json::from_str::<Value>(linha) else { return };
        if v.get("parent_tool_use_id").is_some_and(|p| !p.is_null()) {
            return;
        }
        for b in v["message"]["content"].as_array().into_iter().flatten() {
            match (v["type"].as_str(), b["type"].as_str()) {
                (Some("assistant"), Some("text")) => self.escreveu(b["text"].as_str().unwrap_or("")),
                (Some("assistant"), Some("tool_use")) => self.ferramenta(b),
                (Some("user"), Some("tool_result")) => {
                    for id in b["tool_use_id"].as_str().and_then(|id| self.prontas.remove(id)).unwrap_or_default() {
                        let falhou = b["is_error"] == true;
                        // Negado, interrompido ou "achei problema" (código 1, como o grep) não é defeito da ferramenta.
                        if !falhou || quebrou(&super::observador::texto_do_resultado(&b["content"])) {
                            self.a.ferramentas_prontas.push((id, !falhou));
                        }
                    }
                    let lidos = b["tool_use_id"].as_str().and_then(|id| self.pendentes.remove(id)).unwrap_or_default();
                    if b["is_error"] != true {
                        lidos.into_iter().for_each(|l| self.leu(l));
                    }
                }
                _ => {}
            }
        }
    }

    fn ferramenta(&mut self, b: &Value) {
        let (nome, i) = (b["name"].as_str().unwrap_or("?"), &b["input"]);
        *self.a.ferramentas.entry(nome.into()).or_default() += 1;
        let campo = |k: &str| i[k].as_str().unwrap_or("");
        let lidos = match nome {
            "Read" => {
                let trecho = if i["offset"].is_null() && i["limit"].is_null() { String::new() } else { format!("{}+{}", i["offset"], i["limit"]) };
                self.relativo(Path::new(campo("file_path"))).map(|arquivo| Leitura { arquivo, trecho }).into_iter().collect()
            }
            "Bash" => {
                let l: Vec<i64> = executadas(campo("command"));
                if let Some(id) = b["id"].as_str().filter(|_| !l.is_empty()) {
                    self.prontas.insert(id.into(), l);
                }
                self.do_comando(campo("command"))
            }
            "Grep" | "Glob" | "WebSearch" | "WebFetch" => {
                if !self.buscas.insert(format!("{nome}{i}")) {
                    self.a.buscas_repetidas += 1;
                }
                vec![]
            }
            "Edit" | "MultiEdit" | "Write" | "NotebookEdit" => {
                if let Some(r) = self.relativo(Path::new(campo("file_path"))) {
                    self.editou(r);
                }
                self.escreveu(&i.to_string());
                vec![]
            }
            _ => {
                self.escreveu(&i.to_string());
                vec![]
            }
        };
        if let Some(id) = b["id"].as_str().filter(|_| !lidos.is_empty()) {
            self.pendentes.insert(id.into(), lidos);
        }
    }

    fn escreveu(&mut self, t: &str) {
        self.escrito.push_str(t);
        self.escrito.push('\n');
    }

    fn arquivo(&mut self, nome: String) -> &mut Arquivo {
        let l = &mut self.a.arquivos;
        let i = l.iter().position(|a| a.nome == nome).unwrap_or_else(|| {
            l.push(Arquivo { nome, ..Default::default() });
            l.len() - 1
        });
        &mut l[i]
    }

    fn leu(&mut self, l: Leitura) {
        let de_novo = !self.vistos.insert((l.arquivo.clone(), l.trecho));
        let a = self.arquivo(l.arquivo);
        a.leituras += 1;
        a.repetidas += de_novo as i64;
    }

    /// Depois de mudar, ler de novo é conferir, não repetir.
    fn editou(&mut self, nome: String) {
        self.vistos.retain(|(a, _)| *a != nome);
        self.buscas.clear();
        self.arquivo(nome).editado = true;
    }

    /// Caminho dentro do projeto. O que está fora dele não é exploração do projeto.
    fn relativo(&self, p: &Path) -> Option<String> {
        let mut limpo = PathBuf::new();
        for c in self.pasta.join(p).components() {
            match c {
                Component::ParentDir => drop(limpo.pop()),
                Component::CurDir => {}
                c => limpo.push(c),
            }
        }
        let r = limpo.strip_prefix(&self.pasta).ok()?.to_string_lossy().replace('\\', "/");
        (!r.is_empty()).then_some(r)
    }

    fn do_comando(&mut self, cmd: &str) -> Vec<Leitura> {
        let mut aqui = self.pasta.clone();
        let mut lidos = vec![];
        let partes = partir(cmd);
        for (n, (palavras, encadeado)) in partes.iter().enumerate() {
            let p: Vec<&String> = palavras.iter().skip_while(|p| matches!(p.as_str(), "do" | "then" | "else" | "time")).collect();
            let Some((programa, args)) = p.split_first() else { continue };
            if programa.as_str() == "cd" {
                if let Some(d) = args.first() {
                    aqui.push(d.as_str());
                }
                continue;
            }
            if !matches!(programa.as_str(), "cat" | "bat" | "nl" | "head" | "tail" | "sed" | "less") {
                continue;
            }
            let arquivos: Vec<String> = args.iter().flat_map(|a| abrir_curinga(&aqui, a)).filter(|c| c.is_file()).filter_map(|c| self.relativo(&c)).collect();
            if programa.as_str() == "sed" && args.iter().any(|a| a.starts_with("-i")) {
                arquivos.into_iter().for_each(|a| self.editou(a));
                continue;
            }
            let inteiro = matches!(programa.as_str(), "cat" | "bat" | "nl") && !encadeado;
            let trecho = if inteiro { String::new() } else { format!("{palavras:?}{:?}", partes.get(n + 1).filter(|_| *encadeado)) };
            lidos.extend(arquivos.into_iter().map(|arquivo| Leitura { arquivo, trecho: trecho.clone() }));
        }
        lidos
    }

    /// O resumo da execução. `None` se ele não usou nenhuma ferramenta.
    pub fn fechar(mut self) -> Atividade {
        for a in &mut self.a.arquivos {
            a.no_resultado = a.editado || citado(&a.nome, &self.escrito);
        }
        self.a
    }
}

/// O script não chegou ao fim, em vez de terminar dizendo não.
fn quebrou(saida: &str) -> bool {
    let codigo = saida.strip_prefix("Exit code ").and_then(|r| r.split_whitespace().next()?.parse::<i32>().ok());
    codigo.is_some_and(|c| matches!(c, 126 | 127) || ["Traceback (most recent call last)", "SyntaxError", "\nNode.js v", "syntax error"].iter().any(|s| saida.contains(s)))
}

/// As ferramentas guardadas que o comando roda. Olhar o código com `cat` não é usar.
fn executadas(cmd: &str) -> Vec<i64> {
    partir(cmd)
        .iter()
        .filter(|(p, _)| p.first().is_some_and(|p| !matches!(p.as_str(), "cat" | "bat" | "head" | "tail" | "sed" | "less" | "ls" | "grep" | "rg" | "cp" | "wc" | "cd")))
        .flat_map(|(p, _)| crate::brain::ferramentas::no_comando(&p.join(" ")))
        .map(|(id, _)| id)
        .collect()
}

/// O nome do arquivo aparece no texto, com ou sem a extensão, como palavra inteira?
fn citado(arquivo: &str, texto: &str) -> bool {
    let (pasta, nome) = arquivo.rsplit_once('/').unwrap_or(("", arquivo));
    let base = nome.split('.').next().unwrap_or(nome);
    let generico = GENERICOS.contains(&base.to_lowercase().as_str());
    let com_pasta = pasta.rsplit('/').next().filter(|p| !p.is_empty()).map(|p| format!("{p}/{nome}"));
    let procurar = match (generico, com_pasta) {
        (true, Some(p)) => vec![p],
        (true, None) => vec![nome.to_string()],
        // Nome curto e minúsculo (`button`, `card`) é palavra comum: só vale com a extensão.
        _ if base.len() < 6 || !base.chars().skip(1).any(|c| c.is_uppercase() || matches!(c, '-' | '_')) => vec![nome.to_string()],
        _ => vec![base.to_string()],
    };
    let solto = |c: Option<char>| !c.is_some_and(|c| c.is_alphanumeric() || c == '_');
    procurar.iter().any(|p| texto.match_indices(p.as_str()).any(|(i, _)| solto(texto[..i].chars().next_back()) && solto(texto[i + p.len()..].chars().next())))
}

/// Quebra um comando de shell em pedaços de palavras, e diz se cada um manda a saída para o próximo (`|`).
/// Para no primeiro `<<`: dali em diante é texto, não comando.
fn partir(cmd: &str) -> Vec<(Vec<String>, bool)> {
    let (mut partes, mut palavras, mut p, mut tem) = (vec![], vec![], String::new(), false);
    let (mut aspas, mut pular): (Option<char>, bool) = (None, false);
    let mut c = cmd.chars().peekable();
    // `pular`: a palavra é destino de um `>`.
    let fechar = |p: &mut String, tem: &mut bool, pular: &mut bool, palavras: &mut Vec<String>| {
        if *tem {
            let w = std::mem::take(p);
            if !std::mem::take(pular) {
                palavras.extend(chaves(&w));
            }
        }
        *tem = false;
    };
    while let Some(x) = c.next() {
        match (aspas, x) {
            (Some(a), x) if x == a => aspas = None,
            (Some('"'), '\\') | (None, '\\') => {
                if let Some(y) = c.next().filter(|y| *y != '\n') {
                    p.push(y);
                    tem = true;
                }
            }
            (Some(_), x) => p.push(x),
            (None, '\'' | '"') => (aspas, tem) = (Some(x), true),
            (None, '<') if c.peek() == Some(&'<') => break,
            (None, '>' | '<') => {
                // `2>`: o número é do redirecionamento.
                if !p.is_empty() && p.chars().all(|d| d.is_ascii_digit() || d == '&') {
                    p.clear();
                    tem = false;
                }
                fechar(&mut p, &mut tem, &mut pular, &mut palavras);
                while c.next_if(|y| matches!(y, '>' | '&')).is_some() {}
                pular = x == '>';
            }
            (None, ';' | '&' | '|' | '\n' | '(' | ')') => {
                fechar(&mut p, &mut tem, &mut pular, &mut palavras);
                let dobrado = c.next_if_eq(&x).is_some();
                if !palavras.is_empty() {
                    partes.push((std::mem::take(&mut palavras), x == '|' && !dobrado));
                }
            }
            (None, x) if x.is_whitespace() => fechar(&mut p, &mut tem, &mut pular, &mut palavras),
            (None, x) => {
                p.push(x);
                tem = true;
            }
        }
    }
    fechar(&mut p, &mut tem, &mut pular, &mut palavras);
    if !palavras.is_empty() {
        partes.push((palavras, false));
    }
    partes
}

/// `a/{b,c}.ts` vira `a/b.ts` e `a/c.ts`. No máximo 200, para um comando estranho não crescer sem fim.
fn chaves(p: &str) -> Vec<String> {
    let mut prontas = vec![];
    let mut fila = vec![p.to_string()];
    while let Some(s) = fila.pop() {
        let grupo = s.rfind('{').and_then(|a| Some((a, a + s[a..].find('}')?))).filter(|(a, f)| s[*a..*f].contains(','));
        match grupo {
            Some((a, f)) if fila.len() + prontas.len() < 200 => fila.extend(s[a + 1..f].split(',').rev().map(|o| format!("{}{o}{}", &s[..a], &s[f + 1..]))),
            _ => prontas.push(s),
        }
    }
    prontas
}

/// Resolve `*` no nome do arquivo. Em pasta (`**/x`) não: fica de fora.
fn abrir_curinga(aqui: &Path, p: &str) -> Vec<PathBuf> {
    let (pasta, nome) = p.rsplit_once('/').map_or((aqui.to_path_buf(), p), |(d, n)| (aqui.join(if d.is_empty() { "/" } else { d }), n));
    let Some((antes, depois)) = nome.split_once('*') else { return vec![aqui.join(p)] };
    let mut l: Vec<PathBuf> = std::fs::read_dir(pasta)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            n.len() >= antes.len() + depois.len() && n.starts_with(antes) && n.ends_with(depois) && !n.starts_with('.')
        })
        .map(|e| e.path())
        .collect();
    l.sort();
    l
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn pasta(nome: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("horlux-atividade-{}-{nome}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        for f in ["README.md", "web/lib/cor.ts", "web/lib/paleta-base.ts", "web/ui/button.tsx", "web/ui/SectionCard.tsx", "web/[slug]/page.tsx"] {
            let f = d.join(f);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, "x").unwrap();
        }
        d
    }

    fn usa(v: &mut Vigia, nome: &str, entrada: Value, erro: bool) {
        v.linha(&json!({"type":"assistant","message":{"content":[{"type":"tool_use","id":"a","name":nome,"input":entrada}]}}).to_string());
        v.linha(&json!({"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"a","is_error":erro,"content":"x"}]}}).to_string());
    }

    fn do_bash(d: &Path, cmd: &str) -> Vec<String> {
        let mut v = Vigia::novo(d);
        usa(&mut v, "Bash", json!({ "command": cmd }), false);
        v.fechar().arquivos.into_iter().map(|a| a.nome).collect()
    }

    #[test]
    fn conta_a_ferramenta_pronta_que_rodou() {
        let mut v = Vigia::novo(Path::new("/p"));
        for (i, (cmd, erro, saida)) in [
            ("cd /p && python3 '/h/ferramentas/buscar-7/b.py' x", false, "ok"),
            ("python3 /h/ferramentas/buscar-7/b.py", true, "Exit code 1\nTraceback (most recent call last):\nruim"),
            ("python3 /h/ferramentas/buscar-7/b.py", true, "Exit code 1\n1 link quebrado"),
            ("python3 /h/ferramentas/buscar-7/b.py", true, "A pessoa negou"),
            ("cat /h/ferramentas/buscar-7/b.py", false, "print(1)"),
        ]
        .into_iter()
        .enumerate()
        {
            v.linha(&serde_json::json!({"type":"assistant","message":{"content":[{"type":"tool_use","id":format!("t{i}"),"name":"Bash","input":{"command":cmd}}]}}).to_string());
            v.linha(&serde_json::json!({"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":format!("t{i}"),"is_error":erro,"content":saida}]}}).to_string());
        }
        assert_eq!(v.fechar().ferramentas_prontas, [(7, true), (7, false)]);
    }

    #[test]
    fn entende_o_cat_encadeado() {
        let d = pasta("cat");
        let r = |c: &str| do_bash(&d, c);
        assert_eq!(r(&format!("cd {}/web; cat lib/*.ts ui/{{button,SectionCard}}.tsx 2>/dev/null | head -5", d.display())), ["web/lib/cor.ts", "web/lib/paleta-base.ts", "web/ui/button.tsx", "web/ui/SectionCard.tsx"]);
        assert_eq!(r(r"cd web && cd lib; sed -n 1,20p cor.ts; cat ../\[slug\]/page.tsx '../[slug]/page.tsx'"), ["web/lib/cor.ts", "web/[slug]/page.tsx"]);
        assert!(r("grep -n x README.md; ls web; cat nao-existe; cat /etc/passwd; echo README.md > README.md").is_empty(), "busca, listagem e fora do projeto não são leitura");
        assert!(r("cat > README.md <<'F'\ncat web/lib/cor.ts\nF").is_empty(), "o texto do arquivo não é comando");
    }

    #[test]
    fn repetir_e_ler_o_mesmo_trecho_sem_ter_mudado() {
        let d = pasta("rep");
        let mut v = Vigia::novo(&d);
        let ler = |o: Value| json!({ "file_path": d.join("web/lib/cor.ts"), "offset": o });
        usa(&mut v, "Read", ler(Value::Null), false);
        usa(&mut v, "Read", ler(json!(50)), false);
        assert_eq!(v.a.arquivos[0].repetidas, 0, "a página seguinte não é repetição");
        usa(&mut v, "Bash", json!({"command": "cat web/lib/cor.ts"}), false);
        assert_eq!((v.a.arquivos[0].leituras, v.a.arquivos[0].repetidas), (3, 1), "inteiro de novo, por outra ferramenta");
        usa(&mut v, "Edit", ler(Value::Null), false);
        usa(&mut v, "Read", ler(Value::Null), false);
        assert_eq!(v.a.arquivos[0].repetidas, 1, "conferir o que mudou não conta");
        usa(&mut v, "Read", json!({ "file_path": d.join("README.md") }), true);
        for _ in 0..2 {
            usa(&mut v, "Grep", json!({"pattern": "x"}), false);
        }
        let a = v.fechar();
        assert_eq!((a.arquivos.len(), a.buscas_repetidas, a.ferramentas["Read"], a.ferramentas["Grep"]), (1, 1, 4, 2), "a leitura que falhou só conta como chamada");
    }

    #[test]
    fn no_resultado_so_o_que_foi_citado_ou_editado() {
        let t = "Uso o SectionCard e `paleta-base.ts`; o button fica em lib/cor.ts. Rota: [slug]/page.tsx";
        assert!(citado("web/ui/SectionCard.tsx", t) && citado("web/lib/paleta-base.ts", t) && citado("web/lib/cor.ts", t) && citado("web/[slug]/page.tsx", t));
        assert!(!citado("web/ui/button.tsx", t), "palavra comum só vale com a extensão");
        assert!(!citado("web/app/page.tsx", t) && !citado("web/ui/SectionCardSkeleton.tsx", t) && !citado("x/Section.tsx", t));
    }
}
