//! Endereço do repositório de um agente e o `git clone` com o login do Horlux.
//!
//! O endereço viaja pela nuvem, então nunca guarda usuário nem senha. A
//! subpasta em que o agente trabalha, quando há, vai no fim, depois de `#`:
//! `https://github.com/dono/repo.git#backend`.
//!
//! O token do GitHub só existe no ambiente do processo do clone. Um credential
//! helper o entrega ao Git, e só para `https://github.com`.

use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use super::workspace::url_valida;

const VAR_TOKEN: &str = "HORLUX_GIT_TOKEN";

/// Roda no `sh` que acompanha o Git (também no Windows). `printf` é interno do
/// shell: o token não vira argumento de processo nenhum.
const HELPER: &str = r#"!f() { test "$1" = get || exit 0; p=; h=; while IFS='=' read -r k v; do case "$k" in protocol) p=$v;; host) h=$v;; esac; done; if test "$p" = https && test "$h" = github.com; then printf 'username=x-access-token\npassword=%s\n' "$HORLUX_GIT_TOKEN"; fi; }; f"#;

// ---------------------------------------------------------------------
// Endereço
// ---------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct Endereco {
    /// O que o `git clone` recebe, sem credenciais.
    pub base: String,
    /// Pasta do agente dentro do repositório, com `/`.
    pub sub: Option<String>,
}

impl std::fmt::Display for Endereco {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.base)?;
        match &self.sub {
            Some(s) => write!(f, "#{}", s.replace('%', "%25").replace(' ', "%20")),
            None => Ok(()),
        }
    }
}

impl Endereco {
    /// Lê, valida e tira credenciais. O erro nunca repete o que foi digitado.
    pub fn ler(url: &str) -> Result<Self, String> {
        let u = url_valida(url)?;
        let (base, sub) = match u.split_once('#') {
            Some((b, s)) => (b, Some(s.replace("%20", " ").replace("%25", "%"))),
            None => (u, None),
        };
        let sub = match sub.as_deref().map(|s| s.trim_matches('/')).filter(|s| !s.is_empty()) {
            Some(s) => Some(sub_valida(s)?),
            None => None,
        };
        let e = Endereco { base: limpar(base).ok_or("Não entendi o endereço do repositório. Exemplo: https://github.com/dono/repo")?, sub };
        if e.host_caminho().is_some_and(|(h, _)| h == "github.com") && e.github().is_none() {
            return Err("Use o endereço do repositório, sem o resto da página: https://github.com/dono/repo".into());
        }
        Ok(e)
    }

    /// Host (minúsculo, sem a porta padrão) e caminho, sem `.git`.
    fn host_caminho(&self) -> Option<(String, String)> {
        let (aut, caminho, porta) = if let Some(r) = self.base.strip_prefix("https://") {
            let (a, c) = r.split_once('/')?;
            (a, c, ":443")
        } else if let Some(r) = self.base.strip_prefix("ssh://") {
            let (a, c) = r.split_once('/')?;
            (a, c, ":22")
        } else {
            let (a, c) = self.base.split_once(':')?;
            (a, c, ":22")
        };
        let host = aut.rsplit('@').next()?.to_lowercase();
        let host = host.strip_suffix(porta).unwrap_or(&host);
        let host = match host {
            "www.github.com" | "ssh.github.com:443" => "github.com",
            h => h,
        };
        let caminho = caminho.trim_matches('/');
        Some((host.to_string(), caminho.strip_suffix(".git").unwrap_or(caminho).to_string()))
    }

    /// Dono e nome, se for um repositório do github.com.
    pub fn github(&self) -> Option<(String, String)> {
        let (host, caminho) = self.host_caminho()?;
        let (dono, repo) = caminho.split_once('/')?;
        let ok = |s: &str| !matches!(s, "" | "." | "..") && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
        (host == "github.com" && ok(dono) && ok(repo)).then(|| (dono.to_string(), repo.to_string()))
    }

    /// Igual para o mesmo repositório, seja por HTTPS ou SSH. Não considera a subpasta.
    fn identidade(&self) -> Option<String> {
        let (host, caminho) = self.host_caminho()?;
        Some(if host == "github.com" { format!("{host}/{}", caminho.to_lowercase()) } else { format!("{host}/{caminho}") })
    }

    pub fn mesmo_repositorio(&self, outro: &Endereco) -> bool {
        self.identidade().is_some_and(|i| Some(i) == outro.identidade())
    }

    /// Nome do repositório e do grupo acima dele, para montar a pasta de destino.
    pub fn nomes(&self) -> Option<(String, Option<String>)> {
        let (_, caminho) = self.host_caminho()?;
        let mut p = caminho.rsplit('/');
        let repo = p.next().filter(|r| !r.is_empty())?.to_string();
        Some((repo, p.next().filter(|d| !d.is_empty()).map(String::from)))
    }
}

fn sub_valida(s: &str) -> Result<String, String> {
    let ok = !s.contains(['\\', ':', '\0'])
        && s.split('/').all(|p| !p.is_empty())
        && Path::new(s).components().all(|c| matches!(c, Component::Normal(_)))
        && !s.split('/').any(|p| p == "." || p.eq_ignore_ascii_case(".git"));
    ok.then(|| s.to_string()).ok_or_else(|| "A subpasta depois de # precisa ser um caminho dentro do repositório".into())
}

/// Tira usuário, senha e parâmetros. `None` se sobrar algo que possa ser
/// credencial (por exemplo, senha com `/` ou `#`) ou se não der para entender.
fn limpar(base: &str) -> Option<String> {
    let host_ok = |h: &str| {
        let (nome, porta) = h.split_once(':').unwrap_or((h, "0"));
        !nome.is_empty()
            && !nome.starts_with('-')
            && nome.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
            && porta.parse::<u16>().is_ok()
    };
    let caminho_ok = |c: &str| !c.trim_matches('/').is_empty() && !c.contains(['@', '\\']);
    if let Some(r) = base.strip_prefix("https://") {
        let (aut, caminho) = r.split_once('/')?;
        let host = aut.rsplit('@').next()?;
        let caminho = caminho.split('?').next()?.trim_end_matches('/');
        return (host_ok(host) && caminho_ok(caminho)).then(|| format!("https://{host}/{caminho}"));
    }
    if let Some(r) = base.strip_prefix("ssh://") {
        let (aut, caminho) = r.split_once('/')?;
        let caminho = caminho.split('?').next()?.trim_end_matches('/');
        let (usuario, host) = match aut.rsplit_once('@') {
            Some((u, h)) => (format!("{}@", u.split(':').next()?), h),
            None => (String::new(), aut),
        };
        return (host_ok(host) && caminho_ok(caminho) && !usuario.starts_with('-')).then(|| format!("ssh://{usuario}{host}/{caminho}"));
    }
    let (host, caminho) = base.strip_prefix("git@")?.split_once(':')?;
    let caminho = caminho.trim_end_matches('/');
    (host_ok(host) && caminho_ok(caminho)).then(|| format!("git@{host}:{caminho}"))
}

/// Endereço pronto para guardar no banco.
pub fn limpar_url(url: &str) -> Result<String, String> {
    Endereco::ler(url).map(|e| e.to_string())
}

// ---------------------------------------------------------------------
// Leitura de uma pasta que já existe
// ---------------------------------------------------------------------

/// `git` sem herdar um repositório do ambiente e sem abrir console no Windows.
fn git() -> Command {
    let mut c = Command::new("git");
    c.stdin(Stdio::null());
    for v in ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE"] {
        c.env_remove(v);
    }
    sem_console(&mut c);
    c
}

pub(super) fn sem_console(_c: &mut Command) {
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(_c, 0x0800_0000); // CREATE_NO_WINDOW
}

fn ler_git(pasta: &Path, args: &[&str]) -> Option<String> {
    let o = git().arg("-C").arg(pasta).args(args).output().ok()?;
    o.status.success().then(|| String::from_utf8_lossy(&o.stdout).trim_end_matches(['\r', '\n']).to_string())
}

/// Endereço (com a subpasta) do repositório em que `pasta` está. `None` se ela
/// não for versionada, não tiver `origin` ou o `origin` só servir neste PC.
pub fn descobrir(pasta: &Path) -> Option<Endereco> {
    let prefixo = ler_git(pasta, &["rev-parse", "--show-prefix"])?;
    // Pasta solta dentro do repositório de outra coisa (ex.: a pessoal versionada) não é dele.
    if !prefixo.is_empty() && ler_git(pasta, &["ls-tree", "--name-only", "HEAD"])?.is_empty() {
        return None;
    }
    let origem = ler_git(pasta, &["remote", "get-url", "origin"])?;
    if origem.contains('#') {
        return None;
    }
    let mut e = Endereco::ler(&origem).ok()?;
    // Host sem ponto costuma ser apelido do ~/.ssh/config daqui.
    if !e.host_caminho()?.0.contains('.') {
        return None;
    }
    let sub = prefixo.trim_matches('/');
    if !sub.is_empty() {
        e.sub = Some(sub_valida(sub).ok()?);
    }
    // O que for gravado precisa ser lido de volta igual (ex.: nome com tabulação não serve).
    (Endereco::ler(&e.to_string()).ok()? == e).then_some(e)
}

/// `pasta` é a raiz de um clone deste repositório?
pub fn e_clone_de(pasta: &Path, e: &Endereco) -> bool {
    pasta.is_dir()
        && ler_git(pasta, &["rev-parse", "--show-prefix"]).is_some_and(|p| p.is_empty())
        && ler_git(pasta, &["remote", "get-url", "origin"])
            .and_then(|o| Endereco::ler(&o).ok())
            .is_some_and(|o| o.mesmo_repositorio(e))
}

// ---------------------------------------------------------------------
// Clone
// ---------------------------------------------------------------------

/// Pasta criada por este clone; some ao sair, a não ser que vire a definitiva.
struct Temporaria(Option<PathBuf>);

impl Temporaria {
    fn criar(raiz: &Path) -> Result<Self, String> {
        let mut n = [0u8; 8];
        getrandom::fill(&mut n).map_err(|e| e.to_string())?;
        let p = raiz.join(format!(".baixando-{:016x}", u64::from_le_bytes(n)));
        // `create_dir` falha se já existir: só apagamos o que é nosso.
        std::fs::create_dir(&p).map_err(|e| format!("Não consegui criar uma pasta em {}: {e}", raiz.display()))?;
        Ok(Self(Some(p)))
    }

    fn caminho(&self) -> &Path {
        self.0.as_deref().expect("a pasta temporária só sai em `virar`")
    }

    fn virar(mut self, destino: &Path) -> Result<(), String> {
        let mut tentativa = 0;
        loop {
            if destino.exists() {
                return Err(format!("A pasta {} apareceu durante o download. Não mexi nela.", destino.display()));
            }
            match std::fs::rename(self.caminho(), destino) {
                Ok(()) => {
                    self.0 = None;
                    return Ok(());
                }
                // No Windows o antivírus pode segurar os arquivos por um instante.
                Err(_) if cfg!(windows) && tentativa < 10 => {
                    tentativa += 1;
                    std::thread::sleep(Duration::from_millis(300));
                }
                Err(e) => return Err(format!("Baixei, mas não consegui mover para {}: {e}", destino.display())),
            }
        }
    }
}

impl Drop for Temporaria {
    fn drop(&mut self) {
        if let Some(p) = &self.0 {
            if let Err(e) = std::fs::remove_dir_all(p) {
                eprintln!("projeto: não apagou {}: {e}", p.display());
            }
        }
    }
}

#[derive(Debug, PartialEq)]
struct Falha {
    mensagem: String,
    /// Falta de acesso: vale tentar com o Git deste PC.
    acesso: bool,
}

fn comando_clone(url: &str, destino: &Path, token: Option<&str>, silencioso: bool) -> Command {
    let mut c = git();
    c.env("GIT_TERMINAL_PROMPT", "0").env("LC_ALL", "C").env("GIT_ALLOW_PROTOCOL", "https:ssh");
    // Rastros do Git poderiam escrever cabeçalhos de login na saída de erro.
    for v in ["GIT_TRACE", "GIT_TRACE_CURL", "GIT_CURL_VERBOSE", "GIT_TRACE_REDACT", "GIT_TRACE_PACKET", VAR_TOKEN] {
        c.env_remove(v);
    }
    if token.is_some() || silencioso {
        c.env("GIT_ASKPASS", "").env("GCM_INTERACTIVE", "never");
    }
    if let Some(t) = token {
        c.env(VAR_TOKEN, t).env_remove("GIT_SSL_NO_VERIFY");
        // O valor vazio descarta os helpers do PC, que guardariam o token depois do uso.
        // `-c` antes de `clone` vale só para este processo; não vai para o .git/config.
        c.args(["-c", "http.sslVerify=true", "-c", "http.https://github.com/.sslVerify=true", "-c", "credential.helper=", "-c"])
            .arg(format!("credential.helper={HELPER}"));
    }
    c.args(["clone", "--"]).arg(url).arg(destino);
    c
}

fn traduzir(erro: &str, com_token: bool, github: Option<&(String, String)>) -> Falha {
    let s = erro.to_lowercase();
    let tem = |ps: &[&str]| ps.iter().any(|p| s.contains(p));
    let acesso = |mensagem: String| Falha { mensagem, acesso: true };
    let outra = |mensagem: &str| Falha { mensagem: mensagem.into(), acesso: false };
    let dono = github.map_or("dona do repositório", |g| g.0.as_str());

    if tem(&["oauth app access restrictions"]) {
        return acesso(format!("A organização {dono} bloqueia apps não aprovados. Um administrador precisa liberar o Horlux em Settings > Third-party access, no GitHub."));
    }
    if tem(&["saml"]) {
        return acesso(format!("A organização {dono} exige login único (SSO). Entre no SSO dela pelo navegador, depois saia e entre de novo no GitHub pelo Horlux."));
    }
    if tem(&["could not resolve host", "failed to connect", "couldn't connect", "connection timed out", "network is unreachable", "could not resolve hostname"]) {
        return outra("Não consegui falar com o servidor do repositório. Confira a internet e tente de novo.");
    }
    if tem(&["no space left", "not enough space"]) {
        return outra("Faltou espaço em disco para baixar o projeto.");
    }
    if tem(&["filename too long"]) {
        return outra("O Windows recusou caminhos longos deste repositório. Rode `git config --global core.longpaths true` e tente de novo.");
    }
    let login = tem(&["authentication failed", "invalid username or", "bad credentials"]);
    let negado = tem(&["repository not found", "not found", "error: 403", "permission denied", "access denied", "could not read username", "could not read password", "host key verification failed"])
        || (s.contains("permission to") && s.contains("denied"));
    if login || negado {
        return acesso(match github {
            Some(_) if !com_token => "Você não está com o login do GitHub ativo no Horlux, e este repositório precisa dele. Saia, entre de novo e repita.".into(),
            Some(_) if login => "O GitHub recusou o seu login. Saia e entre de novo no Horlux.".into(),
            Some((d, r)) => format!("O seu login do GitHub não encontrou {d}/{r}. Confira o endereço e se a sua conta tem acesso. Se for de uma organização, um administrador pode precisar liberar o Horlux."),
            None => "O servidor recusou o acesso. Fora do GitHub, o Horlux usa o Git deste computador: confira o login ou a chave SSH dele.".into(),
        });
    }
    let fim: Vec<&str> = erro.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with("Cloning into")).collect();
    outra(&format!("Não consegui baixar o projeto: {}", fim[fim.len().saturating_sub(3)..].join(" ")))
}

/// Clona em `destino`, que não pode existir. Só aparece lá quando termina.
///
/// Repositório do GitHub usa o `token`; se faltar acesso, tenta com o login do
/// Git deste PC. Os outros servidores nunca veem o token.
pub fn clonar(e: &Endereco, destino: &Path, token: Option<&str>) -> Result<(), String> {
    clonar_com(e, destino, token, |_| {})
}

fn clonar_com(e: &Endereco, destino: &Path, token: Option<&str>, ajustar: impl Fn(&mut Command)) -> Result<(), String> {
    let raiz = destino.parent().ok_or("Pasta de destino inválida")?;
    std::fs::create_dir_all(raiz).map_err(|e| format!("Não consegui criar {}: {e}", raiz.display()))?;
    let gh = e.github();
    let token = token.map(str::trim).filter(|t| !t.is_empty() && gh.is_some() && !t.contains(char::is_whitespace));

    let tentar = |url: &str, token: Option<&str>, silencioso: bool| -> Result<(), Falha> {
        let fixa = |mensagem: String| Falha { mensagem, acesso: false };
        let tmp = Temporaria::criar(raiz).map_err(fixa)?;
        let mut c = comando_clone(url, tmp.caminho(), token, silencioso);
        ajustar(&mut c);
        let o = c.output().map_err(|e| {
            fixa(if e.kind() == ErrorKind::NotFound {
                "O Git não está instalado neste computador. Instale em https://git-scm.com/downloads e abra o Horlux de novo.".into()
            } else {
                format!("Não consegui rodar o Git: {e}")
            })
        })?;
        if !o.status.success() {
            let mut erro = String::from_utf8_lossy(&o.stderr).into_owned();
            if let Some(t) = token {
                erro = erro.replace(t, "***");
            }
            return Err(traduzir(&erro, token.is_some(), gh.as_ref()));
        }
        tmp.virar(destino).map_err(fixa)
    };

    match (&gh, token) {
        (Some((dono, repo)), Some(t)) => match tentar(&format!("https://github.com/{dono}/{repo}.git"), Some(t), true) {
            Err(f) if f.acesso => tentar(&e.base, None, true).map_err(|_| f.mensagem),
            r => r.map_err(|f| f.mensagem),
        },
        _ => tentar(&e.base, None, false).map_err(|f| f.mensagem),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    const TOKEN: &str = "gho_SEGREDO123";

    struct Pasta(PathBuf);
    impl Pasta {
        fn nova() -> Self {
            let mut n = [0u8; 8];
            getrandom::fill(&mut n).unwrap();
            let p = std::env::temp_dir().join(format!("horlux-repo-{:016x}", u64::from_le_bytes(n)));
            std::fs::create_dir_all(&p).unwrap();
            Self(p)
        }
    }
    impl Drop for Pasta {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.0).ok();
        }
    }

    fn rodar(dir: &Path, args: &[&str]) {
        let o = git().arg("-C").arg(dir).args(["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false"]).args(args).output().unwrap();
        assert!(o.status.success(), "{args:?}: {}", String::from_utf8_lossy(&o.stderr));
    }

    /// Repositório com `backend/main.go` e `solta/` (sem versionar).
    fn repo(dir: &Path, origem: &str) {
        std::fs::create_dir_all(dir.join("backend")).unwrap();
        std::fs::create_dir_all(dir.join("solta")).unwrap();
        std::fs::write(dir.join("backend/main.go"), "package main").unwrap();
        rodar(dir, &["init", "-q"]);
        rodar(dir, &["add", "."]);
        rodar(dir, &["commit", "-qm", "x"]);
        rodar(dir, &["remote", "add", "origin", origem]);
    }

    fn limpa(u: &str) -> Option<String> {
        limpar_url(u).ok()
    }

    #[test]
    fn credenciais_saem_da_url() {
        for (de, para) in [
            ("https://pedro:gho_x@github.com/o/r.git", "https://github.com/o/r.git"),
            ("https://gho_x@github.com/o/r", "https://github.com/o/r"),
            ("https://a:b@c@gitlab.com:8443/g/s/r.git?private_token=x", "https://gitlab.com:8443/g/s/r.git"),
            ("ssh://git:senha@host.com:2222/o/r", "ssh://git@host.com:2222/o/r"),
            ("git@github.com:o/r.git", "git@github.com:o/r.git"),
            ("https://u:p@github.com/o/r#backend/api", "https://github.com/o/r#backend/api"),
        ] {
            assert_eq!(limpa(de).as_deref(), Some(para), "{de}");
        }
        // Na dúvida, recusa em vez de guardar um pedaço da senha, e não a repete no erro.
        for r in ["https://u:SEG/REDO@github.com/o/r", "https://u:SEG#REDO@github.com/o/r", "https://SEG/REDO@github.com/o/r", "https://SEG#REDO@github.com/o/r"] {
            let e = limpar_url(r).unwrap_err();
            assert!(!e.contains("SEG") && !e.contains("REDO"), "{r}: {e}");
        }
    }

    #[test]
    fn subpasta_vai_e_volta_e_nao_sai_do_repositorio() {
        let e = Endereco { base: "https://github.com/o/r.git".into(), sub: Some("apps/meu 100%20 app".into()) };
        assert_eq!(Endereco::ler(&e.to_string()).unwrap(), e);
        assert_eq!(Endereco::ler("https://github.com/o/r#").unwrap().sub, None);
        for r in ["../x", "a/../../x", "a//b", "./a", "C:/x", "a\\b", ".git/hooks"] {
            assert!(limpar_url(&format!("https://github.com/o/r#{r}")).is_err(), "{r}");
        }
    }

    #[test]
    fn github_por_https_ou_ssh_e_o_mesmo() {
        let ler = |u: &str| Endereco::ler(u).unwrap();
        let a = ler("https://github.com/Dono/Repo.git#backend");
        for u in ["git@github.com:dono/repo.git", "ssh://git@github.com/dono/repo", "ssh://git@ssh.github.com:443/dono/repo.git", "https://www.github.com/dono/repo/"] {
            assert!(a.mesmo_repositorio(&ler(u)), "{u}");
            assert!(ler(u).github().is_some(), "{u}");
        }
        for u in ["https://github.com.mau.com/dono/repo", "https://gitlab.com/dono/repo", "https://github.com:8443/dono/repo"] {
            assert!(ler(u).github().is_none(), "{u}");
            assert!(!a.mesmo_repositorio(&ler(u)), "{u}");
        }
        assert!(limpar_url("https://github.com/o/r/tree/main/backend").is_err());
    }

    #[test]
    fn descobre_o_endereco_e_a_subpasta() {
        let t = Pasta::nova();
        repo(&t.0, "https://pedro:gho_x@github.com/o/ticket.git");
        assert_eq!(descobrir(&t.0).unwrap().to_string(), "https://github.com/o/ticket.git");
        assert_eq!(descobrir(&t.0.join("backend")).unwrap().to_string(), "https://github.com/o/ticket.git#backend");
        assert!(descobrir(&t.0.join("solta")).is_none());
        assert!(descobrir(&t.0.join("nao-existe")).is_none());
        for origem in ["/tmp/x", "git@github-trabalho:o/r.git"] {
            rodar(&t.0, &["remote", "set-url", "origin", origem]);
            assert!(descobrir(&t.0).is_none(), "{origem}");
        }
    }

    /// Pergunta ao Git de verdade a senha de um host, com a configuração do clone.
    fn senha_para(host: &str, protocolo: &str) -> String {
        let clone = comando_clone("https://github.com/o/r.git", Path::new("/x"), Some(TOKEN), true);
        let args: Vec<_> = clone.get_args().take_while(|a| *a != "clone").map(|a| a.to_owned()).collect();
        let mut c = Command::new("git");
        for (k, v) in clone.get_envs() {
            match v {
                Some(v) => c.env(k, v),
                None => c.env_remove(k),
            };
        }
        let mut f = c.args(args).args(["credential", "fill"]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        f.stdin.take().unwrap().write_all(format!("protocol={protocolo}\nhost={host}\n\n").as_bytes()).unwrap();
        String::from_utf8_lossy(&f.wait_with_output().unwrap().stdout).into_owned()
    }

    #[test]
    fn token_so_vai_para_o_github_por_https() {
        assert!(senha_para("github.com", "https").contains(TOKEN));
        for (h, p) in [("github.com", "http"), ("github.com.mau.com", "https"), ("gitlab.com", "https"), ("github.com:8443", "https")] {
            assert!(!senha_para(h, p).contains(TOKEN), "{p}://{h}");
        }
    }

    #[test]
    fn token_nao_vira_argumento_nem_fica_no_ambiente_sem_login() {
        let c = comando_clone("https://github.com/o/r.git", Path::new("/x"), Some(TOKEN), true);
        assert!(!c.get_args().any(|a| a.to_string_lossy().contains(TOKEN)));
        let c = comando_clone("https://gitlab.com/o/r.git", Path::new("/x"), None, false);
        assert!(c.get_envs().any(|(k, v)| k == VAR_TOKEN && v.is_none()));
    }

    fn contem(dir: &Path, texto: &str) -> bool {
        std::fs::read_dir(dir).unwrap().flatten().any(|e| {
            let p = e.path();
            if p.is_dir() { contem(&p, texto) } else { String::from_utf8_lossy(&std::fs::read(&p).unwrap()).contains(texto) }
        })
    }

    /// Troca o github.com por uma pasta local, sem rede.
    fn github_local(origem: &Path) -> impl Fn(&mut Command) {
        let chave = format!("url.file://{}.insteadOf", origem.display());
        move |c| {
            c.env("GIT_ALLOW_PROTOCOL", "file")
                .env("GIT_CONFIG_COUNT", "1")
                .env("GIT_CONFIG_KEY_0", &chave)
                .env("GIT_CONFIG_VALUE_0", "https://github.com/o/r.git");
        }
    }

    #[test]
    #[cfg(unix)]
    fn clone_nao_deixa_o_token_em_lugar_nenhum() {
        let t = Pasta::nova();
        let origem = t.0.join("origem");
        std::fs::create_dir(&origem).unwrap();
        repo(&origem, "https://github.com/o/r.git");
        let destino = t.0.join("raiz/r");
        // Guardado como SSH: com o token vira HTTPS.
        let e = Endereco::ler("git@github.com:o/r.git#backend").unwrap();
        clonar_com(&e, &destino, Some(TOKEN), github_local(&origem)).unwrap();
        assert!(destino.join("backend/main.go").is_file());
        assert!(e_clone_de(&destino, &e) && !e_clone_de(&destino.join("backend"), &e));
        assert!(!contem(&destino, TOKEN));
        assert!(!std::fs::read_to_string(destino.join(".git/config")).unwrap().contains("credential"));
        assert_eq!(std::fs::read_dir(t.0.join("raiz")).unwrap().count(), 1);
    }

    #[test]
    #[cfg(unix)]
    fn falha_nao_deixa_pasta_nem_apaga_o_que_ja_existia() {
        let t = Pasta::nova();
        let raiz = t.0.join("raiz");
        std::fs::create_dir_all(raiz.join("minha")).unwrap();
        let e = Endereco::ler("https://github.com/o/r.git").unwrap();
        let erro = clonar_com(&e, &raiz.join("r"), Some(TOKEN), github_local(&t.0.join("nao-existe"))).unwrap_err();
        assert!(!erro.contains(TOKEN));
        let ficou: Vec<_> = std::fs::read_dir(&raiz).unwrap().flatten().map(|e| e.file_name()).collect();
        assert_eq!(ficou, ["minha"]);

        // Destino ocupado: o que já estava lá fica intacto.
        let origem = t.0.join("origem");
        std::fs::create_dir(&origem).unwrap();
        repo(&origem, "https://github.com/o/r.git");
        std::fs::write(raiz.join("minha/a.txt"), "a").unwrap();
        assert!(clonar_com(&e, &raiz.join("minha"), Some(TOKEN), github_local(&origem)).is_err());
        assert_eq!(std::fs::read_dir(raiz.join("minha")).unwrap().count(), 1);
        assert_eq!(std::fs::read_dir(&raiz).unwrap().count(), 1);
    }

    /// Contra o github.com, com um token falso e sem a configuração deste PC:
    /// `cargo test github_de_verdade -- --ignored`.
    #[test]
    #[ignore]
    #[cfg(unix)]
    fn github_de_verdade() {
        let t = Pasta::nova();
        let isolado = |c: &mut Command| {
            c.env("GIT_CONFIG_GLOBAL", "/dev/null").env("GIT_CONFIG_SYSTEM", "/dev/null");
        };
        let ler = |u: &str| Endereco::ler(u).unwrap();
        clonar_com(&ler("https://github.com/octocat/Hello-World"), &t.0.join("publico"), Some(TOKEN), isolado).unwrap();
        assert!(!contem(&t.0, TOKEN));
        let privado = ler("https://github.com/octocat/repositorio-que-nao-existe-horlux");
        let com = clonar_com(&privado, &t.0.join("p"), Some(TOKEN), isolado).unwrap_err();
        assert!(com.contains("recusou o seu login"), "{com}");
        let sem = clonar_com(&privado, &t.0.join("p"), None, isolado).unwrap_err();
        assert!(sem.contains("Você não está com o login"), "{sem}");
        assert_eq!(std::fs::read_dir(&t.0).unwrap().count(), 1);
    }

    #[test]
    fn falhas_comuns_sao_explicadas() {
        let gh = ("Loja".to_string(), "r".to_string());
        let t = |s: &str, token: bool| traduzir(s, token, Some(&gh)).mensagem;
        assert!(t("remote: The `Loja` organization has enabled OAuth App access restrictions\nfatal: error: 403", true).contains("administrador"));
        assert!(t("remote: Repository not found.", true).contains("Loja/r"));
        assert!(t("fatal: could not read Username for 'https://github.com': terminal prompts disabled", false).contains("login"));
        assert!(t("fatal: Authentication failed for 'https://github.com/x'", true).contains("recusou"));
        assert!(!traduzir("fatal: Could not resolve host: github.com", true, Some(&gh)).acesso);
        assert!(traduzir("git@x: Permission denied (publickey).", false, None).mensagem.contains("chave SSH"));
        assert!(t("Cloning into 'x'...\nfatal: estranho", true).ends_with("fatal: estranho"));
    }
}
