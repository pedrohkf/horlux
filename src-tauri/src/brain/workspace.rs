//! Pasta dos projetos: cada PC tem uma raiz do Horlux e o projeto de um agente
//! mora em `<raiz>/<repositório>` (dois agentes do mesmo repositório dividem a
//! pasta) ou, sem repositório, em `<raiz>/<projeto>`. O banco (sincronizado) guarda só o nome do
//! projeto e o endereço do repositório; o caminho completo nunca depende do
//! sistema do outro PC. O código em si viaja pelo Git, não pela nuvem.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::Serialize;

use super::db::{Agent, Brain, BrainError, NewAgent};
use super::preparo::{self, Preparo};
use super::repositorio::{self, Endereco};

/// Raiz deste PC: `HORLUX_PROJETOS`, ou a primeira linha de
/// `~/.horlux/projetos-raiz.txt`, ou `~/Horlux/projetos`.
pub fn raiz() -> Result<PathBuf, String> {
    if let Some(p) = std::env::var_os("HORLUX_PROJETOS") {
        return Ok(PathBuf::from(p));
    }
    let base = directories::BaseDirs::new().ok_or("Não foi possível achar a pasta pessoal")?;
    let home = base.home_dir();
    if let Ok(t) = std::fs::read_to_string(home.join(".horlux").join("projetos-raiz.txt")) {
        let l = t.lines().next().unwrap_or("").trim();
        if !l.is_empty() {
            return Ok(PathBuf::from(l));
        }
    }
    Ok(home.join("Horlux").join("projetos"))
}

/// O nome do projeto vira nome de pasta: nada de separadores, `..` ou `-` no início.
pub fn nome_pasta(projeto: &str) -> Result<&str, String> {
    let p = projeto.trim();
    let ruim = p.is_empty()
        || p == "."
        || p == ".."
        || p.starts_with('-')
        || p.chars().any(|c| matches!(c, '/' | '\\' | ':' | '\0') || c.is_control());
    if ruim {
        return Err(format!("O nome do projeto '{projeto}' não serve como nome de pasta"));
    }
    Ok(p)
}

/// Só endereços que o `git clone` trata como repositório remoto de verdade:
/// nada de caminhos locais, `ext::` ou valores que o git leria como opção.
pub fn url_valida(url: &str) -> Result<&str, String> {
    let u = url.trim();
    let ok = (u.starts_with("https://") || u.starts_with("ssh://") || u.starts_with("git@"))
        && !u.chars().any(|c| c.is_whitespace() || c.is_control());
    if ok {
        Ok(u)
    } else {
        Err("Use o endereço do repositório no formato https://..., ssh://... ou git@...".into())
    }
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Resolucao {
    /// Pasta que existe neste PC, se houver.
    pub pasta: Option<String>,
    /// De onde veio: "banco" (pasta antiga do agente que existe aqui) ou "raiz".
    pub origem: Option<String>,
    /// Onde o projeto ficaria na raiz deste PC.
    pub destino: Option<String>,
    pub repo_url: Option<String>,
}

/// A pasta do agente dentro do clone. `None` se não existir ou se um link levar para fora dele.
fn pasta_no_clone(clone: &Path, sub: Option<&str>) -> Option<PathBuf> {
    let Some(sub) = sub else { return clone.is_dir().then(|| clone.to_path_buf()) };
    let p = clone.join(sub);
    let dentro = p.canonicalize().ok()?.starts_with(clone.canonicalize().ok()?);
    (dentro && p.is_dir()).then_some(p)
}

/// Onde o clone deste repositório está ou deve ficar: `<raiz>/<repo>`, ou
/// `<raiz>/<dono>-<repo>` se o nome já for de outra coisa. O `bool` diz se já está lá.
fn lugar_do_clone(e: &Endereco, raiz: &Path) -> Result<(PathBuf, bool), String> {
    let (repo, dono) = e.nomes().ok_or("O endereço do repositório não tem um nome")?;
    let mut opcoes = vec![raiz.join(nome_pasta(&repo)?)];
    if let Some(d) = dono {
        opcoes.push(raiz.join(nome_pasta(&format!("{d}-{repo}"))?));
    }
    if let Some(p) = opcoes.iter().find(|p| repositorio::e_clone_de(p, e)) {
        return Ok((p.clone(), true));
    }
    opcoes
        .iter()
        .find(|p| !p.exists())
        .map(|p| (p.clone(), false))
        .ok_or_else(|| format!("A pasta {} já existe e é de outro projeto", opcoes[0].display()))
}

pub fn resolver_em(a: &Agent, raiz: &Path) -> Resolucao {
    let texto = |p: PathBuf| p.to_string_lossy().into_owned();
    let montar = |pasta: Option<String>, origem: &str, destino: Option<PathBuf>| Resolucao {
        origem: pasta.is_some().then(|| origem.to_string()),
        pasta,
        destino: destino.map(texto),
        repo_url: a.repo_url.clone(),
    };
    let do_projeto = nome_pasta(&a.project).ok().map(|n| raiz.join(n));
    if let Some(f) = a.folder.as_deref().filter(|f| Path::new(f).is_dir()) {
        return montar(Some(f.to_string()), "banco", do_projeto);
    }
    let endereco = a.repo_url.as_deref().and_then(|u| Endereco::ler(u).ok());
    let sub = endereco.as_ref().and_then(|e| e.sub.as_deref());
    let lugar = endereco.as_ref().and_then(|e| lugar_do_clone(e, raiz).ok());
    if let Some((clone, true)) = &lugar {
        if let Some(p) = pasta_no_clone(clone, sub) {
            return montar(Some(texto(p.clone())), "raiz", Some(p));
        }
    }
    // Baixado por uma versão anterior, ou posto à mão, com o nome do projeto.
    if let Some(p) = do_projeto.as_ref().and_then(|d| pasta_no_clone(d, sub)) {
        return montar(Some(texto(p.clone())), "raiz", Some(p));
    }
    let destino = match lugar {
        Some((clone, _)) => Some(sub.map_or(clone.clone(), |s| clone.join(s))),
        None => do_projeto,
    };
    montar(None, "raiz", destino)
}

/// Completa o endereço dos agentes cuja pasta existe neste PC. Nunca troca um já preenchido.
pub fn descobrir_repositorios(b: &Brain, raiz: &Path) -> Result<usize, BrainError> {
    let mut n = 0;
    for a in b.list_agents()?.iter().filter(|a| a.repo_url.as_deref().is_none_or(|u| u.trim().is_empty())) {
        let achado = resolver_em(a, raiz).pasta.and_then(|p| repositorio::descobrir(Path::new(&p)));
        if let Some(e) = achado {
            n += usize::from(b.fill_agent_repo(&a.id, &e.to_string())?);
        }
    }
    Ok(n)
}

/// Ao abrir o app, sem atrasar a janela.
pub fn descobrir_em_segundo_plano() {
    std::thread::spawn(|| {
        let r = raiz().and_then(|r| Brain::open_default().and_then(|b| descobrir_repositorios(&b, &r)).map_err(|e| e.to_string()));
        if let Err(e) = r {
            eprintln!("projeto: não procurou os repositórios: {e}");
        }
    });
}

/// Cria o agente já com o endereço do repositório da pasta dele.
pub fn criar_agente(b: &Brain, mut n: NewAgent) -> Result<Agent, BrainError> {
    if n.repo_url.as_deref().is_none_or(|u| u.trim().is_empty()) {
        let pasta = n.folder.as_deref().map(str::trim).filter(|f| !f.is_empty());
        n.repo_url = pasta.and_then(|p| repositorio::descobrir(Path::new(p))).map(|e| e.to_string());
    }
    b.create_agent(&n)
}

fn achar(b: &Brain, id: &str) -> Result<Agent, String> {
    b.list_agents()
        .map_err(|e| e.to_string())?
        .into_iter()
        .find(|a| a.id == id)
        .ok_or_else(|| format!("Agente '{id}' não existe"))
}

async fn em_segundo_plano<T: Send + 'static>(f: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())?
}

fn resolver(id: &str) -> Result<Resolucao, String> {
    let b = Brain::open_default().map_err(|e| e.to_string())?;
    Ok(resolver_em(&achar(&b, id)?, &raiz()?))
}

fn pasta_do_agente(id: &str) -> Result<PathBuf, String> {
    resolver(id)?.pasta.map(PathBuf::from).ok_or_else(|| "O projeto não está neste computador".into())
}

#[tauri::command]
pub async fn projeto_resolver(id: String) -> Result<Resolucao, String> {
    em_segundo_plano(move || resolver(&id)).await
}

/// Baixa o repositório do agente para a raiz deste PC, com o login do GitHub do
/// Horlux. Com `url`, guarda o endereço no agente antes (vale para todos os PCs).
#[tauri::command]
pub async fn projeto_baixar(app: tauri::AppHandle, id: String, url: Option<String>) -> Result<Resolucao, String> {
    em_segundo_plano(move || {
        let b = Brain::open_default().map_err(|e| e.to_string())?;
        baixar(&b, &id, url.as_deref(), &raiz()?, |e, destino| {
            let token = e.github().and_then(|_| crate::auth::load_token(&app));
            repositorio::clonar(e, destino, token.as_deref())
        })
    })
    .await
}

fn baixar(
    b: &Brain,
    id: &str,
    url: Option<&str>,
    raiz: &Path,
    clonar: impl FnOnce(&Endereco, &Path) -> Result<(), String>,
) -> Result<Resolucao, String> {
    // Um por vez: dois agentes do mesmo repositório não clonam em dobro.
    static UM_POR_VEZ: Mutex<()> = Mutex::new(());
    let _vez = UM_POR_VEZ.lock().unwrap_or_else(|e| e.into_inner());

    let mut a = achar(b, id)?;
    if let Some(u) = url.filter(|u| !u.trim().is_empty()) {
        let novo = Endereco::ler(u)?;
        let atual = a.repo_url.as_deref().and_then(|u| Endereco::ler(u).ok());
        // O mesmo repositório digitado sem a subpasta não a apaga.
        if !(novo.sub.is_none() && atual.is_some_and(|x| x.mesmo_repositorio(&novo))) {
            b.set_agent_repo(id, Some(&novo.to_string())).map_err(|e| e.to_string())?;
            a.repo_url = Some(novo.to_string());
        }
    }
    let atual = resolver_em(&a, raiz);
    if atual.pasta.is_some() {
        return Ok(atual);
    }
    let e = Endereco::ler(a.repo_url.as_deref().ok_or("Este agente ainda não tem o endereço do repositório.")?)?;
    let (clone, pronto) = lugar_do_clone(&e, raiz)?;
    if !pronto {
        clonar(&e, &clone)?;
    }
    let r = resolver_em(&a, raiz);
    match (&r.pasta, &e.sub) {
        (None, Some(s)) => Err(format!("O repositório está em {}, mas não tem a pasta {s}. Se ela mudou de nome, use /baixar com o endereço certo.", clone.display())),
        (None, None) => Err(format!("Baixei, mas não achei o projeto em {}", clone.display())),
        _ => Ok(r),
    }
}

/// Dependências e `.env` que faltam no projeto do agente.
#[tauri::command]
pub async fn projeto_preparo(id: String) -> Result<Preparo, String> {
    em_segundo_plano(move || Ok(preparo::verificar(&pasta_do_agente(&id)?))).await
}

/// Instala as dependências com o `comando` que a pessoa viu e aprovou.
#[tauri::command]
pub async fn projeto_instalar(id: String, comando: String) -> Result<(), String> {
    em_segundo_plano(move || preparo::instalar(&pasta_do_agente(&id)?, &comando)).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn agente(project: &str, folder: Option<&str>) -> Agent {
        Agent {
            id: "a".into(),
            name: "A".into(),
            project: project.into(),
            engine: "claude-code".into(),
            shape: "circulo".into(),
            color: "#000000".into(),
            folder: folder.map(Into::into),
            repo_url: None,
            instructions: String::new(),
            auto_mode: false,
            pinned: false,
            created_at: String::new(),
            skills: None,
            team: None,
        }
    }

    #[test]
    fn nome_recusa_caminhos() {
        assert!(nome_pasta("front-end-loja").is_ok());
        for r in ["", "..", ".", "a/b", "a\\b", "-x", "C:x"] {
            assert!(nome_pasta(r).is_err(), "{r}");
        }
    }

    #[test]
    fn url_so_remota() {
        assert!(url_valida("https://github.com/o/r.git").is_ok());
        assert!(url_valida("git@github.com:o/r.git").is_ok());
        for r in ["/tmp/x", "-oProxy=x", "ext::sh -c x", "file:///x", "https://a b"] {
            assert!(url_valida(r).is_err(), "{r}");
        }
    }

    #[test]
    fn resolve_pela_raiz_quando_a_pasta_do_banco_nao_existe() {
        let raiz = std::env::temp_dir().join(format!("horlux-ws-{}", std::process::id()));
        std::fs::create_dir_all(raiz.join("proj")).unwrap();
        let r = resolver_em(&agente("proj", Some("C:\\Users\\x\\proj")), &raiz);
        assert_eq!(r.origem.as_deref(), Some("raiz"));
        let r = resolver_em(&agente("outro", None), &raiz);
        assert!(r.pasta.is_none() && r.destino.is_some());
        let r = resolver_em(&agente("outro", Some(raiz.to_str().unwrap())), &raiz);
        assert_eq!(r.origem.as_deref(), Some("banco"));
        std::fs::remove_dir_all(&raiz).ok();
    }

    struct Lugar(PathBuf);
    impl Lugar {
        fn novo(nome: &str) -> Self {
            let p = std::env::temp_dir().join(format!("horlux-ws-{nome}-{}", std::process::id()));
            std::fs::remove_dir_all(&p).ok();
            std::fs::create_dir_all(p.join("raiz")).unwrap();
            Self(p)
        }
        fn banco(&self) -> Brain {
            Brain::open(&self.0.join("brain.db")).unwrap()
        }
        fn raiz(&self) -> PathBuf {
            self.0.join("raiz")
        }
    }
    impl Drop for Lugar {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.0).ok();
        }
    }

    fn git(dir: &Path, args: &[&str]) {
        let o = std::process::Command::new("git").arg("-C").arg(dir).args(["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false"]).args(args).output().unwrap();
        assert!(o.status.success(), "{args:?}: {}", String::from_utf8_lossy(&o.stderr));
    }

    /// Faz as vezes do clone: um repositório com `backend/`.
    fn clone_falso(dir: &Path, origem: &str) {
        std::fs::create_dir_all(dir.join("backend")).unwrap();
        std::fs::write(dir.join("backend/main.go"), "package main").unwrap();
        git(dir, &["init", "-q"]);
        git(dir, &["add", "."]);
        git(dir, &["commit", "-qm", "x"]);
        git(dir, &["remote", "add", "origin", origem]);
    }

    fn novo(name: &str, project: &str, folder: Option<&Path>, repo: Option<&str>) -> NewAgent {
        NewAgent {
            name: name.into(),
            project: project.into(),
            engine: "claude-code".into(),
            folder: folder.map(|f| f.to_string_lossy().into_owned()),
            repo_url: repo.map(Into::into),
            ..Default::default()
        }
    }

    fn url_de(b: &Brain, id: &str) -> Option<String> {
        achar(b, id).unwrap().repo_url
    }

    #[test]
    fn descobre_para_quem_ja_existe_e_para_quem_e_criado() {
        let l = Lugar::novo("descobre");
        let b = l.banco();
        let ticket = l.0.join("ticket");
        clone_falso(&ticket, "https://eu:gho_x@github.com/o/ticket.git");
        let backend = ticket.join("backend");
        b.create_agent(&novo("Scot", "golang", Some(&backend), None)).unwrap();
        b.create_agent(&novo("Fixo", "ticket", Some(&ticket), Some("https://github.com/outro/repo"))).unwrap();
        b.create_agent(&novo("Longe", "x", Some(Path::new("C:\\x")), None)).unwrap();
        assert_eq!(descobrir_repositorios(&b, &l.raiz()).unwrap(), 1);
        assert_eq!(url_de(&b, "scot").as_deref(), Some("https://github.com/o/ticket.git#backend"));
        assert_eq!(url_de(&b, "fixo").as_deref(), Some("https://github.com/outro/repo"));
        assert_eq!(url_de(&b, "longe"), None);
        assert_eq!(descobrir_repositorios(&b, &l.raiz()).unwrap(), 0);

        let n = criar_agente(&b, novo("Novo", "ticket", Some(&ticket), None)).unwrap();
        assert_eq!(n.repo_url.as_deref(), Some("https://github.com/o/ticket.git"));
        assert!(!b.fill_agent_repo("novo", "https://github.com/x/y").unwrap());
    }

    #[test]
    fn baixa_uma_vez_so_e_abre_a_subpasta() {
        let l = Lugar::novo("baixa");
        let (b, raiz) = (l.banco(), l.raiz());
        let url = "https://github.com/o/ticket.git";
        b.create_agent(&novo("Scot", "golang", Some(Path::new("/nao/existe")), Some(&format!("{url}#backend")))).unwrap();
        b.create_agent(&novo("Designer", "design", None, None)).unwrap();

        let r = baixar(&b, "scot", None, &raiz, |e, d| {
            assert_eq!((e.base.as_str(), d), (url, raiz.join("ticket").as_path()));
            clone_falso(d, url);
            Ok(())
        })
        .unwrap();
        assert_eq!(r.pasta, Some(raiz.join("ticket").join("backend").to_string_lossy().into_owned()));

        // Outro agente, mesmo repositório por SSH: usa o clone que já está lá.
        let r = baixar(&b, "designer", Some("git@github.com:o/ticket.git"), &raiz, |_, _| panic!("clonou de novo")).unwrap();
        assert_eq!(r.pasta, Some(raiz.join("ticket").to_string_lossy().into_owned()));

        // Endereço repetido sem a subpasta não a perde.
        baixar(&b, "scot", Some(url), &raiz, |_, _| panic!("clonou de novo")).unwrap();
        assert_eq!(url_de(&b, "scot"), Some(format!("{url}#backend")));
    }

    #[test]
    fn nome_ocupado_por_outro_repositorio_nao_e_usado() {
        let l = Lugar::novo("ocupado");
        let (b, raiz) = (l.banco(), l.raiz());
        std::fs::create_dir(raiz.join("api")).unwrap();
        clone_falso(&raiz.join("api"), "https://github.com/outro/api");
        b.create_agent(&novo("A", "loja", None, Some("https://github.com/o/api#sumiu"))).unwrap();
        let erro = baixar(&b, "a", None, &raiz, |e, d| {
            assert_eq!(d, raiz.join("o-api"));
            clone_falso(d, &e.base);
            Ok(())
        })
        .unwrap_err();
        assert!(erro.contains("sumiu"), "{erro}");
    }

    #[test]
    fn banco_nao_guarda_credencial() {
        let l = Lugar::novo("credencial");
        let b = l.banco();
        let a = b.create_agent(&novo("A", "x", None, Some("https://eu:gho_x@github.com/o/r"))).unwrap();
        assert_eq!(a.repo_url.as_deref(), Some("https://github.com/o/r"));
        b.set_agent_repo("a", Some("https://gho_y@github.com/o/s")).unwrap();
        assert_eq!(url_de(&b, "a").as_deref(), Some("https://github.com/o/s"));
    }
}
