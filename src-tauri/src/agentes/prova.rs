//! A prova rodada pelo próprio app. O agente roda o comando combinado, mas pode editar depois ou
//! mexer no teste até ele passar. Aqui o app repete o comando no fim e compara os testes que já
//! existiam antes de a tarefa começar.
//!
//! Só se repete um comando que o agente já rodou na tarefa: a permissão da pessoa valeu para ele.

use std::collections::{BTreeMap, HashMap};
use std::ffi::OsString;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::{Child, Command};
use tokio::sync::OnceCell;

use super::Parada;

const ESPERA_MAX: Duration = Duration::from_secs(600);
const ESPERA_PATH: Duration = Duration::from_secs(10);
/// Acima disto, guarda só o fim: é onde fica a contagem.
const SAIDA_MAX: usize = 4 * 1024 * 1024;
const TESTE_MAX: u64 = 2 * 1024 * 1024;

#[derive(Debug, PartialEq)]
pub enum Rodada {
    /// Rodou até o fim. O texto vem como o Claude Code o devolve: "Exit code N" na frente, se falhou.
    Saiu { texto: String, erro: bool },
    /// O app não conseguiu rodar aqui: não diz nada sobre o código.
    NaoDeu(String),
    Interrompido,
}

/// O que repetir. O agente pode ter precisado de `cd pasta &&` antes do comando combinado; qualquer
/// outra coisa que ele tenha juntado não se repete.
pub fn comando_para_repetir(observado: &str, combinado: &str) -> String {
    let normal = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    let alvo = normal(combinado);
    let mut pastas = vec![];
    for p in observado.split("&&").map(normal) {
        if p == alvo {
            break;
        }
        if !p.starts_with("cd ") || p.contains(['$', '`', '(', ')', '<', '>', '|', ';', '&', '\n']) {
            return combinado.to_string();
        }
        pastas.push(p);
    }
    pastas.push(combinado.to_string());
    pastas.join(" && ")
}

fn shell() -> Option<PathBuf> {
    if cfg!(windows) {
        let de_fora = std::env::var_os("CLAUDE_CODE_GIT_BASH_PATH").map(PathBuf::from);
        let padrao = std::env::var_os("ProgramFiles").map(|p| PathBuf::from(p).join("Git").join("bin").join("bash.exe"));
        return [de_fora, padrao].into_iter().flatten().find(|p| p.is_file());
    }
    Some(if Path::new("/bin/bash").is_file() { "/bin/bash".into() } else { "/bin/sh".into() })
}

/// Sessão própria: dá para encerrar o comando com tudo o que ele abriu, e ele não alcança o terminal
/// de onde o app foi aberto.
fn isolar(cmd: &mut Command) {
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
    #[cfg(unix)]
    unsafe {
        cmd.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
}

/// Encerra o que o comando deixou aberto. Com `pid` pego antes do `wait`: depois ele some.
fn encerrar_grupo(pid: Option<u32>) {
    #[cfg(unix)]
    if let Some(p) = pid.and_then(|p| i32::try_from(p).ok()).filter(|p| *p > 1) {
        unsafe { libc::kill(-p, libc::SIGKILL) };
    }
    #[cfg(not(unix))]
    let _ = pid;
}

async fn ler(fonte: Option<impl AsyncRead + Unpin>) -> Vec<u8> {
    let (mut tudo, mut pedaco) = (vec![], [0u8; 16 * 1024]);
    let Some(mut f) = fonte else { return tudo };
    while let Ok(n) = f.read(&mut pedaco).await {
        if n == 0 {
            break;
        }
        tudo.extend_from_slice(&pedaco[..n]);
        if tudo.len() > SAIDA_MAX {
            tudo.drain(..tudo.len() - SAIDA_MAX / 2);
        }
    }
    tudo
}

/// App aberto pelo menu não herda o PATH do terminal, e é nele que costumam estar o node e o cargo.
async fn path_do_terminal() -> Option<OsString> {
    static PATH: OnceCell<Option<OsString>> = OnceCell::const_new();
    PATH.get_or_init(|| async {
        let atual = std::env::var_os("PATH").unwrap_or_default();
        if cfg!(windows) {
            return Some(atual);
        }
        const M: &str = "__HORLUX_PATH__";
        let shell = std::env::var_os("SHELL").unwrap_or_else(|| "/bin/sh".into());
        let mut cmd = Command::new(shell);
        cmd.args(["-ilc", &format!("printf '{M}%s{M}' \"$PATH\"")]);
        isolar(&mut cmd);
        let mut filho = cmd.spawn().ok()?;
        let pid = filho.id();
        let saida = tokio::time::timeout(ESPERA_PATH, ler(filho.stdout.take())).await.ok();
        encerrar_grupo(pid);
        let _ = filho.wait().await;
        let texto = String::from_utf8_lossy(&saida?).into_owned();
        let achado = texto.split(M).nth(1).filter(|p| !p.is_empty())?;
        std::env::join_paths(std::env::split_paths(achado).chain(std::env::split_paths(&atual))).ok()
    })
    .await
    .clone()
}

pub async fn rodar(comando: &str, pasta: &Path, parada: &mut Parada) -> Rodada {
    rodar_por(comando, pasta, parada, ESPERA_MAX).await
}

async fn rodar_por(comando: &str, pasta: &Path, parada: &mut Parada, espera: Duration) -> Rodada {
    let Some(shell) = shell() else { return Rodada::NaoDeu("não achei o Git Bash".into()) };
    let mut cmd = Command::new(shell);
    cmd.args(["-c", comando]).current_dir(pasta);
    if let Some(p) = path_do_terminal().await {
        cmd.env("PATH", p);
    }
    isolar(&mut cmd);
    let mut filho: Child = match cmd.spawn() {
        Ok(f) => f,
        Err(e) => return Rodada::NaoDeu(e.to_string()),
    };
    let pid = filho.id();
    let saida = tauri::async_runtime::spawn(ler(filho.stdout.take()));
    let erros = tauri::async_runtime::spawn(ler(filho.stderr.take()));
    let fim = tokio::select! {
        s = filho.wait() => Ok(s),
        _ = tokio::time::sleep(espera) => Err(Rodada::NaoDeu(format!("passou de {} minutos", espera.as_secs().div_ceil(60)))),
        _ = parada.esperar() => Err(Rodada::Interrompido),
    };
    // Um servidor deixado aberto pelo teste seguraria a leitura da saída.
    encerrar_grupo(pid);
    let status = match fim {
        Ok(Ok(s)) => s,
        Ok(Err(e)) => return Rodada::NaoDeu(e.to_string()),
        Err(r) => {
            let _ = filho.kill().await;
            return r;
        }
    };
    let (a, b) = (saida.await.unwrap_or_default(), erros.await.unwrap_or_default());
    let texto = format!("{}\n{}", String::from_utf8_lossy(&a), String::from_utf8_lossy(&b)).trim().to_string();
    match status.code() {
        Some(0) => Rodada::Saiu { texto, erro: false },
        // Não achou ou não pôde abrir o programa: falta algo no ambiente do app, não no código.
        Some(c @ (126 | 127)) => Rodada::NaoDeu(format!("código {c}: {}", texto.lines().last().unwrap_or(""))),
        c => Rodada::Saiu { texto: format!("Exit code {}\n{texto}", c.unwrap_or(137)), erro: true },
    }
}

/// O caminho parece de teste? Teste dentro do arquivo do código (comum em Rust) não aparece aqui.
fn e_arquivo_de_teste(caminho: &str) -> bool {
    let (pastas, nome) = caminho.rsplit_once('/').unwrap_or(("", caminho));
    let baixo = nome.to_lowercase();
    let base = nome.split('.').next().unwrap_or("");
    pastas.split('/').any(|p| matches!(p.to_lowercase().as_str(), "test" | "tests" | "__tests__" | "spec" | "specs" | "e2e" | "__snapshots__"))
        || [".test.", ".spec.", "_test.", "_tests.", "_testes.", "_spec."].iter().any(|m| baixo.contains(m))
        || baixo.starts_with("test_")
        || baixo == "conftest.py"
        || (base.len() > 5 && (base.ends_with("Test") || base.ends_with("Tests")))
}

/// Os testes do projeto e o conteúdo de cada um. Fora de um repositório git: nada.
pub fn testes_do_projeto(pasta: &Path) -> BTreeMap<String, u64> {
    let lista = std::process::Command::new("git").arg("-C").arg(pasta).args(["ls-files", "-co", "--exclude-standard", "-z"]).output();
    let Some(l) = lista.ok().filter(|o| o.status.success()) else { return BTreeMap::new() };
    String::from_utf8_lossy(&l.stdout)
        .split('\0')
        .filter(|c| !c.is_empty() && e_arquivo_de_teste(c))
        .filter_map(|c| {
            let arquivo = pasta.join(c);
            if std::fs::metadata(&arquivo).ok()?.len() > TESTE_MAX {
                return None;
            }
            let mut h = std::collections::hash_map::DefaultHasher::new();
            std::fs::read(&arquivo).ok()?.hash(&mut h);
            Some((c.to_string(), h.finish()))
        })
        .collect()
}

/// Testes que já existiam e mudaram ou sumiram. Teste novo é bem-vindo e não entra.
pub fn testes_mexidos(antes: &BTreeMap<String, u64>, depois: &BTreeMap<String, u64>) -> Vec<String> {
    antes
        .iter()
        .filter_map(|(c, h)| match depois.get(c) {
            Some(d) if d == h => None,
            Some(_) => Some(c.clone()),
            None => Some(format!("{c} (apagado)")),
        })
        .collect()
}

/// O que o app viu o QA fazer na tarefa.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Conferencia {
    /// Rodou algo além de ler arquivo e olhar o git.
    pub exercitou: bool,
    /// Teste ou build → passou na última vez?
    pub ultimos: HashMap<String, bool>,
}

impl Conferencia {
    pub fn somar(&mut self, outra: Conferencia) {
        self.exercitou |= outra.exercitou;
        self.ultimos.extend(outra.ultimos);
    }

    /// Por que uma aprovação dele não convence.
    pub fn falta(&self) -> Option<String> {
        if !self.exercitou {
            return Some("não rodou nada".into());
        }
        let mut falhos: Vec<&str> = self.ultimos.iter().filter(|(_, ok)| !**ok).map(|(c, _)| c.as_str()).collect();
        falhos.sort();
        (!falhos.is_empty()).then(|| format!("viu `{}` falhar", falhos.join("`, `")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roda(cmd: &str, ms: u64) -> (Rodada, Duration) {
        let inicio = std::time::Instant::now();
        let r = tauri::async_runtime::block_on(async {
            let (_tx, rx) = tokio::sync::oneshot::channel();
            rodar_por(cmd, &std::env::temp_dir(), &mut Parada::nova(rx), Duration::from_millis(ms)).await
        });
        (r, inicio.elapsed())
    }

    #[test]
    fn repete_so_o_combinado_e_a_pasta() {
        let c = |o| comando_para_repetir(o, "npm test");
        assert_eq!(c("npm  test"), "npm test");
        assert_eq!(c("cd web && npm test"), "cd web && npm test");
        assert_eq!(c("cd web && npm test && rm -rf x"), "cd web && npm test");
        assert_eq!(c("rm -rf x && npm test"), "npm test");
        assert_eq!(c("cd $(rm -rf x) && npm test"), "npm test");
    }

    #[cfg(unix)]
    #[test]
    fn diz_se_passou_se_falhou_ou_se_nao_deu_para_rodar() {
        assert_eq!(roda("echo 4 passing", 9000).0, Rodada::Saiu { texto: "4 passing".into(), erro: false });
        assert_eq!(roda("echo ruim >&2; exit 3", 9000).0, Rodada::Saiu { texto: "Exit code 3\nruim".into(), erro: true });
        assert!(matches!(roda("programa_que_nao_existe_xyz", 9000).0, Rodada::NaoDeu(_)));
    }

    #[cfg(unix)]
    #[test]
    fn nao_fica_preso_em_quem_nao_termina() {
        let _ = roda("true", 9000); // o PATH do terminal só é lido uma vez
        let (r, t) = roda("sleep 30", 300);
        assert!(matches!(r, Rodada::NaoDeu(_)) && t < Duration::from_secs(5), "{r:?} {t:?}");
        let (r, t) = roda("sleep 30 & echo ok", 9000);
        assert!(matches!(r, Rodada::Saiu { erro: false, .. }) && t < Duration::from_secs(5), "{r:?} {t:?}");
    }

    #[test]
    fn reconhece_arquivo_de_teste() {
        for c in ["src/a.test.ts", "tests/x.py", "pkg/a_test.go", "src/__tests__/b.js", "test_a.py", "src/main/UserTest.java", "src/brain/time_testes.rs", "web/e2e/login.ts"] {
            assert!(e_arquivo_de_teste(c), "{c}");
        }
        for c in ["src/a.ts", "src/contest.ts", "src/latest.ts", "docs/testing.md", "Test.java"] {
            assert!(!e_arquivo_de_teste(c), "{c}");
        }
    }

    #[test]
    fn teste_mudado_ou_apagado_aparece_e_teste_novo_nao() {
        let m = |l: &[(&str, u64)]| l.iter().map(|(c, h)| (c.to_string(), *h)).collect();
        let v = testes_mexidos(&m(&[("a.test.ts", 1), ("b.test.ts", 2), ("c.test.ts", 3)]), &m(&[("a.test.ts", 1), ("b.test.ts", 9), ("d.test.ts", 4)]));
        assert_eq!(v, ["b.test.ts", "c.test.ts (apagado)"]);
    }

    #[test]
    fn aprovacao_so_convence_se_ele_rodou_e_nada_ficou_falhando() {
        let c = |ex, l: &[(&str, bool)]| Conferencia { exercitou: ex, ultimos: l.iter().map(|(c, ok)| (c.to_string(), *ok)).collect() };
        let mut t = c(false, &[]);
        assert!(t.falta().unwrap().contains("nada"));
        t.somar(c(true, &[("npm test", false)]));
        assert!(t.falta().unwrap().contains("npm test"));
        t.somar(c(false, &[("npm test", true)]));
        assert_eq!(t.falta(), None);
    }
}
