//! Repositórios que a pessoa alcança no GitHub, para escolher em vez de digitar
//! o endereço. Vêm do login do Horlux e, se houver, do GitHub CLI deste PC, que
//! enxerga organizações que ainda não aprovaram o Horlux.

use std::collections::HashSet;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use super::db::{Agent, Brain};
use super::repositorio::{sem_console, Endereco};

const VALIDADE: Duration = Duration::from_secs(300);
const POR_PAGINA: usize = 100;
const MAX_PAGINAS: usize = 30;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Repo {
    /// `dono/nome`.
    #[serde(rename(deserialize = "full_name"))]
    pub nome: String,
    #[serde(rename(deserialize = "private"))]
    pub privado: bool,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct Catalogo {
    /// Os mais parecidos com o projeto do agente primeiro; depois, os mexidos há menos tempo.
    pub repos: Vec<Repo>,
    /// O único com o mesmo nome do projeto, se houver.
    pub sugerido: Option<String>,
}

fn partes(s: &str) -> Vec<String> {
    s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|p| !p.is_empty()).map(String::from).collect()
}

fn organizar(mut repos: Vec<Repo>, nomes: &[String]) -> Catalogo {
    let nomes: Vec<Vec<String>> = nomes.iter().map(|n| partes(n)).filter(|p| !p.is_empty()).collect();
    let do_repo = |r: &Repo| partes(r.nome.rsplit('/').next().unwrap_or_default());
    let iguais: Vec<&Repo> = repos.iter().filter(|r| nomes.iter().any(|n| n.concat() == do_repo(r).concat())).collect();
    let sugerido = match iguais[..] {
        [r] => Some(r.nome.clone()),
        _ => None, // nenhum, ou o mesmo nome em donos diferentes: a pessoa escolhe
    };
    repos.sort_by_cached_key(|r| {
        let p = do_repo(r);
        let igual = nomes.iter().any(|n| n.concat() == p.concat());
        let comuns = nomes.iter().map(|n| p.iter().filter(|x| n.contains(x)).count()).max().unwrap_or(0);
        std::cmp::Reverse((igual, comuns))
    });
    Catalogo { repos, sugerido }
}

/// Junta as fontes sem repetir, e só com nomes que viram um endereço válido.
fn juntar(fontes: impl IntoIterator<Item = Vec<Repo>>) -> Vec<Repo> {
    let mut vistos = HashSet::new();
    fontes
        .into_iter()
        .flatten()
        .filter(|r| Endereco::ler(&format!("https://github.com/{}", r.nome)).is_ok_and(|e| e.github().is_some() && e.sub.is_none()))
        .filter(|r| vistos.insert(r.nome.to_lowercase()))
        .collect()
}

fn pelo_login(token: &str) -> Result<Vec<Repo>, String> {
    let rede = |_| "Não consegui falar com o GitHub. Confira a internet e tente de novo.".to_string();
    let http = reqwest::blocking::Client::builder().user_agent("horlux").timeout(Duration::from_secs(20)).build().map_err(rede)?;
    let mut todos = vec![];
    for pagina in 1..=MAX_PAGINAS {
        let r = http
            .get(format!("https://api.github.com/user/repos?per_page={POR_PAGINA}&sort=pushed&page={pagina}"))
            .bearer_auth(token)
            .header("Accept", "application/vnd.github+json")
            .send()
            .map_err(rede)?;
        match r.status().as_u16() {
            200 => {}
            401 => return Err("O GitHub recusou o seu login. Saia e entre de novo no Horlux.".into()),
            s => return Err(format!("O GitHub não devolveu os repositórios (erro {s}). Tente de novo daqui a pouco.")),
        }
        let lote: Vec<Repo> = r.json().map_err(rede)?;
        let fim = lote.len() < POR_PAGINA;
        todos.extend(lote);
        if fim {
            break;
        }
    }
    Ok(todos)
}

/// Pelo GitHub CLI, se estiver instalado e logado. O token dele não passa por aqui.
fn pelo_gh() -> Option<Vec<Repo>> {
    let mut c = Command::new("gh");
    sem_console(&mut c);
    let o = c
        .args(["api", "--hostname", "github.com", "--paginate", &format!("user/repos?per_page={POR_PAGINA}&sort=pushed")])
        .args(["--jq", ".[] | {full_name, private}"])
        .env("GH_PROMPT_DISABLED", "1")
        .stdin(Stdio::null())
        .output()
        .ok()
        .filter(|o| o.status.success())?;
    Some(String::from_utf8_lossy(&o.stdout).lines().filter_map(|l| serde_json::from_str(l).ok()).collect())
}

fn todos(token: Option<String>) -> Result<Vec<Repo>, String> {
    static GUARDADO: Mutex<Option<(Instant, Vec<Repo>)>> = Mutex::new(None);
    let mut g = GUARDADO.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, r)) = g.as_ref().filter(|(quando, _)| quando.elapsed() < VALIDADE) {
        return Ok(r.clone());
    }
    let gh = std::thread::spawn(pelo_gh);
    let login = token.map_or_else(|| Err("Entre no GitHub pelo Horlux para ver os seus repositórios.".to_string()), |t| pelo_login(&t));
    let gh = gh.join().ok().flatten();
    let repos = match (login, gh) {
        (Err(e), None) => return Err(e),
        (login, gh) => juntar([login.unwrap_or_default(), gh.unwrap_or_default()]),
    };
    *g = Some((Instant::now(), repos.clone()));
    Ok(repos)
}

/// O projeto e o nome da pasta, que pode ser de outro sistema (`C:\...\nome`).
fn nomes_do_agente(a: &Agent) -> Vec<String> {
    let pasta = a.folder.as_deref().and_then(|f| f.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next());
    std::iter::once(a.project.as_str()).chain(pasta).map(String::from).collect()
}

/// Repositórios da pessoa; com `id`, ordenados pela semelhança com o projeto do agente.
#[tauri::command]
pub async fn repositorios_listar(app: tauri::AppHandle, id: Option<String>) -> Result<Catalogo, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let nomes = match id {
            Some(id) => {
                let agentes = Brain::open_default().and_then(|b| b.list_agents()).map_err(|e| e.to_string())?;
                agentes.iter().find(|a| a.id == id).map(nomes_do_agente).unwrap_or_default()
            }
            None => vec![],
        };
        Ok(organizar(todos(crate::auth::load_token(&app))?, &nomes))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repos(nomes: &[&str]) -> Vec<Repo> {
        nomes.iter().map(|n| Repo { nome: n.to_string(), privado: true }).collect()
    }

    #[test]
    fn acha_o_repositorio_apesar_de_tracos_e_maiusculas() {
        let c = organizar(repos(&["x/outro", "Loja/app-loja-painel", "Loja/front_end_LOJA_PAINEL"]), &["front-end-loja-painel".into()]);
        assert_eq!(c.sugerido.as_deref(), Some("Loja/front_end_LOJA_PAINEL"));
        assert_eq!(c.repos[0].nome, "Loja/front_end_LOJA_PAINEL");
        assert_eq!(c.repos[1].nome, "Loja/app-loja-painel");
    }

    #[test]
    fn na_duvida_nao_sugere_mas_poe_os_parecidos_na_frente() {
        let c = organizar(repos(&["a/recente", "a/ticket", "b/ticket"]), &["ticket".into()]);
        assert_eq!((c.sugerido, c.repos[0].nome.as_str()), (None, "a/ticket"));
        let c = organizar(repos(&["a/recente", "a/tibia-360"]), &["tibia-xbox360-port".into()]);
        assert_eq!((c.sugerido, c.repos[0].nome.as_str()), (None, "a/tibia-360"));
        let c = organizar(repos(&["a/recente", "a/antigo"]), &[]);
        assert_eq!((c.sugerido, c.repos[0].nome.as_str()), (None, "a/recente"));
    }

    #[test]
    fn junta_sem_repetir_e_recusa_nome_estranho() {
        let r = juntar([repos(&["a/x", "a/y"]), repos(&["A/X", "a/z", "a/../b", "a/b#c", "sozinho"])]);
        assert_eq!(r, repos(&["a/x", "a/y", "a/z"]));
    }

    #[test]
    fn le_a_resposta_do_github_e_a_pasta_do_windows() {
        let r: Repo = serde_json::from_str(r#"{"full_name":"a/x","private":true,"id":1}"#).unwrap();
        assert_eq!(serde_json::to_string(&r).unwrap(), r#"{"nome":"a/x","privado":true}"#);
        let a = Agent {
            id: "m".into(), name: "M".into(), project: "jogo".into(), engine: String::new(), shape: String::new(), color: String::new(),
            folder: Some("D:\\MeusJogos\\tibia-360\\".into()), repo_url: None, instructions: String::new(), auto_mode: false, pinned: false, created_at: String::new(), skills: None, team: None,
        };
        assert_eq!(nomes_do_agente(&a), ["jogo", "tibia-360"]);
    }
}
