//! Pontos de retorno: uma foto do projeto antes e outra depois de cada tarefa de código, para dar
//! para desfazer só o que ela fez e para o QA ver só o que ela mudou.
//!
//! A foto é um commit solto, guardado em `refs/horlux/T<tarefa>/<rodada>/{antes,depois}`. Usa um
//! índice à parte: não muda os commits, a branch nem o que a pessoa já pôs para commitar, e um
//! `git push` comum não o envia. O que o `.gitignore` ignora fica de fora.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};

const VALIDADE_DIAS: u64 = 30;

struct Repo {
    raiz: PathBuf,
    git: PathBuf,
}

fn saida(cmd: &mut Command, entrada: Option<&[u8]>) -> Result<Vec<u8>, String> {
    cmd.stdin(if entrada.is_some() { Stdio::piped() } else { Stdio::null() }).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut filho = cmd.spawn().map_err(|e| e.to_string())?;
    if let (Some(mut s), Some(e)) = (filho.stdin.take(), entrada) {
        s.write_all(e).map_err(|e| e.to_string())?;
    }
    let o = filho.wait_with_output().map_err(|e| e.to_string())?;
    if o.status.success() {
        Ok(o.stdout)
    } else {
        Err(String::from_utf8_lossy(&o.stderr).trim().chars().take(300).collect())
    }
}

impl Repo {
    fn em(pasta: &Path) -> Result<Self, String> {
        let achar = |o: &str| {
            let s = saida(Command::new("git").arg("-C").arg(pasta).args(["rev-parse", "--path-format=absolute", o]), None)?;
            Ok::<_, String>(PathBuf::from(String::from_utf8_lossy(&s).trim_end_matches(['\n', '\r'])))
        };
        Ok(Self { raiz: achar("--show-toplevel")?, git: achar("--git-dir")? })
    }

    fn cmd(&self, args: &[&str]) -> Command {
        let mut c = Command::new("git");
        // Nenhum gancho da pessoa roda por causa de uma foto.
        c.arg("-C").arg(&self.raiz).args(["-c", "core.hooksPath=/dev/null", "-c", "core.safecrlf=false"]).args(args);
        c.env("GIT_LITERAL_PATHSPECS", "1");
        for quem in ["AUTHOR", "COMMITTER"] {
            c.env(format!("GIT_{quem}_NAME"), "Horlux").env(format!("GIT_{quem}_EMAIL"), "horlux@localhost");
        }
        c
    }

    fn texto(&self, args: &[&str]) -> Result<String, String> {
        saida(&mut self.cmd(args), None).map(|s| String::from_utf8_lossy(&s).trim().to_string())
    }

    /// Um índice só do app, que não atrapalha o da pessoa.
    fn indice(&self) -> PathBuf {
        static N: AtomicU32 = AtomicU32::new(0);
        self.git.join(format!("horlux-index-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)))
    }

    /// Fotografa o projeto como está agora e devolve o commit.
    fn foto(&self) -> Result<String, String> {
        let (tmp, guardado) = (self.indice(), self.git.join("horlux-index"));
        // Partir do último índice evita ler de novo o que não mudou.
        let base = if guardado.is_file() { guardado.clone() } else { self.git.join("index") };
        let _ = std::fs::copy(base, &tmp);
        let com = |args: &[&str]| saida(self.cmd(args).env("GIT_INDEX_FILE", &tmp), None);
        // Um arquivo que não dá para ler fica de fora das duas fotos, e portanto não é mexido.
        let _ = com(&["add", "-A", "--ignore-errors"]);
        let arvore = com(&["write-tree"]);
        if arvore.is_ok() {
            let _ = std::fs::rename(&tmp, &guardado);
        }
        let _ = std::fs::remove_file(&tmp);
        let arvore = String::from_utf8_lossy(&arvore?).trim().to_string();
        self.texto(&["commit-tree", &arvore, "-m", "Ponto de retorno do Horlux"])
    }

    /// Arquivo → conteúdo (modo e blob) numa foto.
    fn arquivos(&self, foto: &str) -> Result<BTreeMap<String, String>, String> {
        let s = saida(&mut self.cmd(&["ls-tree", "-r", "-z", foto]), None)?;
        let mut m = BTreeMap::new();
        for l in String::from_utf8_lossy(&s).split('\0').filter(|l| !l.is_empty()) {
            let (dados, caminho) = l.split_once('\t').ok_or("resposta do git que não entendi")?;
            m.insert(caminho.to_string(), dados.to_string());
        }
        Ok(m)
    }

    fn rodadas(&self, id: i64) -> Result<Vec<Rodada>, String> {
        let lista = self.texto(&["for-each-ref", "--format=%(refname)", &format!("refs/horlux/T{id}/")])?;
        let mut m: BTreeMap<u32, (bool, bool)> = BTreeMap::new();
        for l in lista.lines() {
            let mut p = l.rsplit('/');
            let (lado, n) = (p.next().unwrap_or(""), p.next().and_then(|n| n.parse().ok()));
            if let Some(n) = n {
                let e = m.entry(n).or_default();
                match lado {
                    "antes" => e.0 = true,
                    "depois" => e.1 = true,
                    _ => {}
                }
            }
        }
        Ok(m.into_iter().filter(|(_, (a, _))| *a).map(|(n, (_, fechada))| Rodada { id, n, fechada }).collect())
    }

    /// Fotos velhas saem, para o repositório não crescer para sempre.
    fn podar(&self) {
        let agora = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let lista = self.texto(&["for-each-ref", "--format=%(creatordate:unix) %(refname)", "refs/horlux/"]).unwrap_or_default();
        for l in lista.lines() {
            if let Some((quando, nome)) = l.split_once(' ') {
                if quando.parse::<u64>().is_ok_and(|q| q + VALIDADE_DIAS * 86_400 < agora) {
                    let _ = self.texto(&["update-ref", "-d", nome]);
                }
            }
        }
    }
}

/// Uma ida do dev à tarefa. Ele volta quando o QA reprova.
#[derive(Debug, Clone, PartialEq)]
pub struct Rodada {
    id: i64,
    n: u32,
    fechada: bool,
}

impl Rodada {
    fn antes(&self) -> String {
        format!("refs/horlux/T{}/{}/antes", self.id, self.n)
    }
    fn depois(&self) -> String {
        format!("refs/horlux/T{}/{}/depois", self.id, self.n)
    }
}

/// Fotografa antes de a tarefa começar. Devolve o número da rodada.
pub fn abrir(pasta: &Path, id: i64) -> Result<u32, String> {
    let r = Repo::em(pasta)?;
    let rodadas = r.rodadas(id)?;
    // O app fechou no meio: a rodada continua, com a foto de antes que já existe.
    if let Some(aberta) = rodadas.last().filter(|x| !x.fechada) {
        return Ok(aberta.n);
    }
    r.podar();
    let nova = Rodada { id, n: rodadas.last().map_or(1, |x| x.n + 1), fechada: false };
    let foto = r.foto()?;
    r.texto(&["update-ref", &nova.antes(), &foto])?;
    Ok(nova.n)
}

pub fn fechar(pasta: &Path, id: i64, n: u32) -> Result<(), String> {
    let r = Repo::em(pasta)?;
    let foto = r.foto()?;
    r.texto(&["update-ref", &Rodada { id, n, fechada: true }.depois(), &foto]).map(|_| ())
}

/// Os arquivos que mudaram entre as duas fotos de uma rodada fechada.
pub fn mudados(pasta: &Path, id: i64, n: u32) -> Result<Vec<String>, String> {
    let (repo, r) = (Repo::em(pasta)?, Rodada { id, n, fechada: true });
    let s = saida(&mut repo.cmd(&["diff", "--name-only", "--no-renames", "-z", &r.antes(), &r.depois()]), None)?;
    Ok(String::from_utf8_lossy(&s).split('\0').filter(|c| !c.is_empty()).map(String::from).collect())
}

pub fn comando_de_diff(id: i64, n: u32) -> String {
    let r = Rodada { id, n, fechada: true };
    format!("git diff {} {}", r.antes(), r.depois())
}

/// Esquece uma rodada que não mudou nada.
pub fn descartar(pasta: &Path, id: i64, n: u32) -> Result<(), String> {
    let (repo, r) = (Repo::em(pasta)?, Rodada { id, n, fechada: true });
    repo.texto(&["update-ref", "-d", &r.antes()])?;
    repo.texto(&["update-ref", "-d", &r.depois()]).map(|_| ())
}

/// Os comandos que mostram só o que a tarefa mudou, arquivo novo incluído.
pub fn comandos_de_diff(pasta: &Path, id: i64) -> Vec<String> {
    let rodadas = Repo::em(pasta).and_then(|r| r.rodadas(id)).unwrap_or_default();
    let n = rodadas.len().saturating_sub(3);
    rodadas[n..].iter().filter(|r| r.fechada).map(|r| format!("git diff {} {}", r.antes(), r.depois())).collect()
}

/// O que volta: o arquivo e a foto de onde ele sai, ou `None` se ele não existia.
struct Plano {
    repo: Repo,
    volta: BTreeMap<String, Option<String>>,
}

fn planejar(pasta: &Path, id: i64) -> Result<Plano, String> {
    let repo = Repo::em(pasta).map_err(|_| "O projeto não está num repositório git: não há ponto de retorno".to_string())?;
    let rodadas = repo.rodadas(id)?;
    if rodadas.is_empty() {
        return Err(format!("A T{id} não tem ponto de retorno"));
    }
    let agora = repo.arquivos(&repo.foto()?)?;
    let mut estado = agora.clone();
    let mut volta: BTreeMap<String, Option<String>> = BTreeMap::new();
    let mut presos: BTreeSet<String> = BTreeSet::new();
    for r in rodadas.iter().rev() {
        let antes = repo.arquivos(&r.antes())?;
        let depois = if r.fechada { repo.arquivos(&r.depois())? } else { estado.clone() };
        let caminhos: BTreeSet<&String> = antes.keys().chain(depois.keys()).collect();
        for c in caminhos {
            let (a, d) = (antes.get(c), depois.get(c));
            // Repositório dentro do repositório: o conteúdo não está na foto.
            if a == d || [a, d].into_iter().flatten().any(|x| x.starts_with("160000")) {
                continue;
            }
            if estado.get(c) != d || c.contains('\u{fffd}') {
                presos.insert(c.clone());
                continue;
            }
            match a {
                Some(x) => estado.insert(c.clone(), x.clone()),
                None => estado.remove(c),
            };
            volta.insert(c.clone(), a.map(|_| r.antes()));
        }
    }
    if !presos.is_empty() {
        let lista: Vec<String> = presos.into_iter().take(10).collect();
        return Err(format!("Não desfiz nada: estes arquivos mudaram depois da T{id}: {}. Se foi outra tarefa, desfaça a mais nova primeiro", lista.join(", ")));
    }
    // Mudou e voltou sozinho: não há o que fazer nele.
    volta.retain(|c, _| agora.get(c) != estado.get(c));
    if volta.is_empty() {
        return Err(format!("A T{id} não deixou mudança para desfazer"));
    }
    Ok(Plano { repo, volta })
}

/// Os arquivos que voltariam, para a pessoa ver antes de decidir.
pub fn o_que_volta(pasta: &Path, id: i64) -> Result<Vec<String>, String> {
    Ok(planejar(pasta, id)?.volta.into_iter().map(|(c, de)| if de.is_some() { c } else { format!("{c} (some: a tarefa o criou)") }).collect())
}

/// Volta os arquivos da tarefa ao que eram antes dela. Ou todos, ou nenhum.
pub fn desfazer(pasta: &Path, id: i64) -> Result<usize, String> {
    let Plano { repo, volta } = planejar(pasta, id)?;
    let mut por_foto: BTreeMap<&String, Vec<&String>> = BTreeMap::new();
    for (c, de) in &volta {
        if let Some(f) = de {
            por_foto.entry(f).or_default().push(c);
        }
    }
    let tmp = repo.indice();
    let mut r = Ok(());
    for (foto, caminhos) in por_foto {
        let lista = caminhos.iter().map(|c| c.as_str()).collect::<Vec<_>>().join("\0");
        let mut cmd = repo.cmd(&["checkout", "--quiet", foto, "--pathspec-from-file=-", "--pathspec-file-nul"]);
        r = r.and(saida(cmd.env("GIT_INDEX_FILE", &tmp), Some(lista.as_bytes())).map(|_| ()));
    }
    let _ = std::fs::remove_file(&tmp);
    r?;
    for (c, _) in volta.iter().filter(|(_, de)| de.is_none()) {
        std::fs::remove_file(repo.raiz.join(c)).map_err(|e| format!("Não consegui apagar {c}: {e}"))?;
    }
    Ok(volta.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Pasta(PathBuf);
    impl Drop for Pasta {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    impl Pasta {
        fn nova() -> Self {
            static N: AtomicU32 = AtomicU32::new(0);
            let p = Pasta(std::env::temp_dir().join(format!("horlux-pontos-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed))));
            let _ = std::fs::remove_dir_all(&p.0);
            std::fs::create_dir_all(&p.0).unwrap();
            p.git(&["init", "-q"]);
            p.poe("a.txt", "a0");
            p.poe("pasta/b com espaço.txt", "b0");
            p.poe(".gitignore", "segredo\n");
            p.git(&["add", "-A"]);
            p.git(&["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", "inicio"]);
            p
        }
        fn git(&self, args: &[&str]) -> String {
            String::from_utf8(saida(Command::new("git").arg("-C").arg(&self.0).args(args), None).unwrap()).unwrap()
        }
        fn poe(&self, c: &str, t: &str) {
            let p = self.0.join(c);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, t).unwrap();
        }
        fn le(&self, c: &str) -> Option<String> {
            std::fs::read_to_string(self.0.join(c)).ok()
        }
        fn tarefa(&self, id: i64, faz: impl Fn()) {
            let n = abrir(&self.0, id).unwrap();
            faz();
            fechar(&self.0, id, n).unwrap();
        }
    }

    #[test]
    fn diz_o_que_mudou_e_esquece_a_foto_vazia() {
        let p = Pasta::nova();
        let n = abrir(&p.0, -5).unwrap();
        fechar(&p.0, -5, n).unwrap();
        assert!(mudados(&p.0, -5, n).unwrap().is_empty());
        descartar(&p.0, -5, n).unwrap();
        assert_eq!(p.git(&["for-each-ref", "refs/horlux/"]), "");
        let n = abrir(&p.0, -5).unwrap();
        p.poe("novo é.txt", "x");
        fechar(&p.0, -5, n).unwrap();
        // Volta a fechar depois de cada correção.
        p.poe("a.txt", "a1");
        fechar(&p.0, -5, n).unwrap();
        assert_eq!(mudados(&p.0, -5, n).unwrap(), ["a.txt", "novo é.txt"]);
        assert!(p.git(&comando_de_diff(-5, n).split(' ').skip(1).collect::<Vec<_>>()).contains("+a1"));
    }

    #[test]
    fn desfaz_so_o_que_a_tarefa_fez() {
        let p = Pasta::nova();
        p.poe("a.txt", "a da pessoa, sem commit");
        p.poe("rascunho.txt", "da pessoa");
        p.git(&["add", "rascunho.txt"]);
        let antes = (p.git(&["status", "--porcelain"]), p.git(&["log", "--format=%H"]));
        p.tarefa(1, || {
            p.poe("a.txt", "a da tarefa");
            p.poe("novo/c.txt", "novo");
            p.poe("segredo", "x");
            std::fs::remove_file(p.0.join("pasta/b com espaço.txt")).unwrap();
        });
        p.poe("rascunho.txt", "a pessoa mexeu depois");
        assert_eq!(o_que_volta(&p.0, 1).unwrap(), ["a.txt", "novo/c.txt (some: a tarefa o criou)", "pasta/b com espaço.txt"]);
        assert_eq!(desfazer(&p.0, 1).unwrap(), 3);
        assert_eq!(p.le("a.txt").unwrap(), "a da pessoa, sem commit", "volta ao que a pessoa tinha, não ao commit");
        assert_eq!(p.le("pasta/b com espaço.txt").unwrap(), "b0");
        assert!(p.le("novo/c.txt").is_none() && p.le("segredo").is_some());
        assert_eq!(p.le("rascunho.txt").unwrap(), "a pessoa mexeu depois");
        p.poe("rascunho.txt", "da pessoa");
        assert_eq!((p.git(&["status", "--porcelain"]), p.git(&["log", "--format=%H"])), antes, "índice e commits intactos");
        assert!(desfazer(&p.0, 1).is_err(), "não desfaz duas vezes");
    }

    #[test]
    fn recusa_se_o_arquivo_mudou_depois() {
        let p = Pasta::nova();
        p.tarefa(1, || {
            p.poe("a.txt", "a1");
            p.poe("so1.txt", "x");
        });
        p.tarefa(2, || p.poe("a.txt", "a2"));
        let e = desfazer(&p.0, 1).unwrap_err();
        assert!(e.contains("a.txt") && !e.contains("so1.txt"), "{e}");
        assert!(p.le("a.txt").unwrap() == "a2" && p.le("so1.txt").is_some(), "tudo ou nada");
        desfazer(&p.0, 2).unwrap();
        desfazer(&p.0, 1).unwrap();
        assert!(p.le("a.txt").unwrap() == "a0" && p.le("so1.txt").is_none());
        assert!(desfazer(&p.0, 9).is_err());
    }

    #[test]
    fn tarefa_que_voltou_do_qa_desfaz_as_duas_rodadas_sem_levar_a_do_meio() {
        let p = Pasta::nova();
        p.tarefa(1, || p.poe("a.txt", "a1"));
        p.tarefa(2, || p.poe("front.txt", "f"));
        p.tarefa(1, || p.poe("a.txt", "a1 corrigido"));
        assert_eq!(comandos_de_diff(&p.0, 1).len(), 2);
        assert!(p.git(&["diff", "refs/horlux/T2/1/antes", "refs/horlux/T2/1/depois"]).contains("front.txt"), "arquivo novo aparece");
        desfazer(&p.0, 1).unwrap();
        assert!(p.le("a.txt").unwrap() == "a0" && p.le("front.txt").is_some());
    }

    #[test]
    fn o_app_fechou_no_meio_e_a_rodada_continua() {
        let p = Pasta::nova();
        assert_eq!(abrir(&p.0, 1).unwrap(), 1);
        p.poe("a.txt", "pela metade");
        assert_eq!(abrir(&p.0, 1).unwrap(), 1);
        desfazer(&p.0, 1).unwrap();
        assert_eq!(p.le("a.txt").unwrap(), "a0");
    }

    #[test]
    fn subpasta_projeto_sem_commit_e_fora_do_git() {
        let p = Pasta::nova();
        let n = abrir(&p.0.join("pasta"), 1).unwrap();
        p.poe("a.txt", "x");
        fechar(&p.0.join("pasta"), 1, n).unwrap();
        desfazer(&p.0.join("pasta"), 1).unwrap();
        assert_eq!(p.le("a.txt").unwrap(), "a0");
        let vazio = std::env::temp_dir().join(format!("horlux-pontos-vazio-{}", std::process::id()));
        std::fs::create_dir_all(&vazio).unwrap();
        let v = Pasta(vazio);
        assert!(abrir(&v.0, 1).is_err());
        v.git(&["init", "-q"]);
        v.tarefa(1, || v.poe("n.txt", "x"));
        desfazer(&v.0, 1).unwrap();
        assert!(v.le("n.txt").is_none());
    }
}
