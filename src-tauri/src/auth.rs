//! Login do GitHub via OAuth Device Flow.
//!
//! Porte direto da lógica que vivia em `src/main/auth.ts` no app Electron:
//! mesmo client id, mesmos escopos, mesmo fluxo de polling. O que muda é a
//! forma de guardar o token (chaveiro nativo do SO via `keyring`, com
//! fallback para arquivo 0600 — equivalente ao `safeStorage` do Electron) e
//! a forma de falar com a UI (eventos/commands do Tauri no lugar de IPC).

use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_clipboard_manager::ClipboardExt;
use tokio::sync::Mutex;

const CLIENT_ID: &str = "Ov23liRxg4Ls6u9Xi1IE";
const SCOPES: &str = "repo read:org";
const KEYRING_SERVICE: &str = "horlux";
const KEYRING_ACCOUNT: &str = "github-token";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceCodeInfo {
    pub user_code: String,
    pub verification_uri: String,
    /// `true` quando o código já foi colocado na área de transferência.
    pub copied: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GithubUser {
    pub login: String,
    pub name: Option<String>,
    pub avatar_url: String,
}

#[derive(Debug, thiserror::Error)]
pub enum AuthError {
    #[error("{0}")]
    Message(String),
    #[error(transparent)]
    Http(#[from] reqwest::Error),
}

// Tauri exige que erros de command sejam serializáveis.
impl Serialize for AuthError {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(&self.to_string())
    }
}

impl AuthError {
    fn msg(s: impl Into<String>) -> Self {
        AuthError::Message(s.into())
    }
}

/// Estado compartilhado: login em cache (repassado aos agentes) e um "cancelador" do login em
/// andamento, caso o usuário feche a janela de device code.
#[derive(Default)]
pub struct AuthState {
    pub cached_login: Mutex<Option<String>>,
    pub current_login: Mutex<Option<Arc<tokio::sync::Notify>>>,
}

// ---------------------------------------------------------------------
// Armazenamento do token
// ---------------------------------------------------------------------

fn token_file(app: &AppHandle) -> std::io::Result<std::path::PathBuf> {
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|e| std::io::Error::other(e.to_string()))?
        .join("auth");
    std::fs::create_dir_all(&dir)?;
    Ok(dir.join("token"))
}

/// Último usuário confirmado pelo GitHub. Com ele o app abre logado mesmo
/// sem rede. Não guarda segredo: o token fica no chaveiro ou em `token`.
fn perfil_file(app: &AppHandle) -> std::io::Result<std::path::PathBuf> {
    Ok(token_file(app)?.with_file_name("perfil.json"))
}

fn salvar_perfil(app: &AppHandle, user: &GithubUser) {
    let gravar = || -> std::io::Result<()> { std::fs::write(perfil_file(app)?, serde_json::to_vec(user)?) };
    if let Err(e) = gravar() {
        eprintln!("auth: não gravou o perfil ({e})");
    }
}

fn ler_perfil(app: &AppHandle) -> Option<GithubUser> {
    serde_json::from_slice(&std::fs::read(perfil_file(app).ok()?).ok()?).ok()
}

fn apagar_perfil(app: &AppHandle) {
    if let Ok(path) = perfil_file(app) {
        let _ = std::fs::remove_file(path);
    }
}

fn save_token(app: &AppHandle, token: &str) -> std::io::Result<()> {
    // Primeira tentativa: chaveiro nativo do SO (Keychain / Credential
    // Manager / Secret Service no Linux). Só vale se der para ler de volta:
    // há backends que aceitam a gravação e não devolvem o valor depois.
    match keyring::Entry::new(KEYRING_SERVICE, KEYRING_ACCOUNT) {
        Ok(entry) => match entry.set_password(token) {
            Ok(()) => match entry.get_password() {
                Ok(lido) if lido == token => return Ok(()),
                Ok(_) => eprintln!("auth: chaveiro devolveu outro valor, usando arquivo"),
                Err(e) => eprintln!("auth: chaveiro gravou mas não leu de volta ({e}), usando arquivo"),
            },
            Err(e) => eprintln!("auth: chaveiro indisponível ({e}), usando arquivo"),
        },
        Err(e) => eprintln!("auth: não abriu o chaveiro ({e}), usando arquivo"),
    }
    // Sem chaveiro disponível (comum em Linux headless): grava em arquivo
    // com permissão 0600, igual ao fallback `raw:` do app original.
    let path = token_file(app)?;
    std::fs::write(&path, token)?;
    restrict_permissions(&path)?;
    Ok(())
}

pub fn load_token(app: &AppHandle) -> Option<String> {
    if let Ok(entry) = keyring::Entry::new(KEYRING_SERVICE, KEYRING_ACCOUNT) {
        if let Ok(pass) = entry.get_password() {
            return Some(pass);
        }
    }
    let path = token_file(app).ok()?;
    match std::fs::read_to_string(&path) {
        Ok(t) if !t.trim().is_empty() => Some(t.trim().to_string()),
        Ok(_) => None,
        Err(e) => {
            if e.kind() != std::io::ErrorKind::NotFound {
                eprintln!("auth: não leu {} ({e})", path.display());
            }
            None
        }
    }
}

fn clear_token(app: &AppHandle) {
    if let Ok(entry) = keyring::Entry::new(KEYRING_SERVICE, KEYRING_ACCOUNT) {
        let _ = entry.delete_credential();
    }
    if let Ok(path) = token_file(app) {
        let _ = std::fs::remove_file(path);
    }
}

#[cfg(unix)]
fn restrict_permissions(path: &std::path::Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
}

#[cfg(not(unix))]
fn restrict_permissions(_path: &std::path::Path) -> std::io::Result<()> {
    Ok(())
}

// ---------------------------------------------------------------------
// Chamadas à API do GitHub
// ---------------------------------------------------------------------

#[derive(Deserialize)]
struct DeviceCodeResponse {
    device_code: Option<String>,
    user_code: Option<String>,
    verification_uri: Option<String>,
    interval: Option<u64>,
    expires_in: Option<u64>,
    error_description: Option<String>,
}

#[derive(Deserialize)]
struct AccessTokenResponse {
    access_token: Option<String>,
    error: Option<String>,
}

#[derive(Deserialize)]
struct GithubApiUser {
    login: String,
    name: Option<String>,
    avatar_url: String,
}

fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent("horlux")
        .build()
        .expect("failed to build http client")
}

/// O que o GitHub disse sobre o token. Só `Recusado` pede um login novo: falta
/// de rede, limite de uso e erro do servidor não dizem nada sobre o token.
#[derive(Debug, PartialEq)]
enum Resposta {
    Aceito,
    Recusado,
    Indisponivel,
}

fn classificar(status: reqwest::StatusCode) -> Resposta {
    if status.is_success() {
        Resposta::Aceito
    } else if status == reqwest::StatusCode::UNAUTHORIZED {
        Resposta::Recusado
    } else {
        Resposta::Indisponivel
    }
}

/// `Ok(None)`: o GitHub recusou o token. `Err`: não deu para saber.
async fn fetch_user(token: &str) -> Result<Option<GithubUser>, AuthError> {
    let res = client()
        .get("https://api.github.com/user")
        .bearer_auth(token)
        .header("Accept", "application/vnd.github+json")
        .timeout(Duration::from_secs(8))
        .send()
        .await?;
    match classificar(res.status()) {
        Resposta::Aceito => {}
        Resposta::Recusado => return Ok(None),
        Resposta::Indisponivel => {
            return Err(AuthError::msg(format!("O GitHub respondeu {}", res.status())))
        }
    }
    let u: GithubApiUser = res.json().await?;
    Ok(Some(GithubUser {
        login: u.login,
        name: u.name,
        avatar_url: u.avatar_url,
    }))
}

async fn run_login(app: AppHandle, state: State<'_, AuthState>) -> Result<GithubUser, AuthError> {
    // Cancela um login anterior em andamento, se houver.
    let notify = Arc::new(tokio::sync::Notify::new());
    {
        let mut current = state.current_login.lock().await;
        if let Some(prev) = current.take() {
            prev.notify_waiters();
        }
        *current = Some(notify.clone());
    }

    let code: DeviceCodeResponse = client()
        .post("https://github.com/login/device/code")
        .header("Accept", "application/json")
        .json(&serde_json::json!({ "client_id": CLIENT_ID, "scope": SCOPES }))
        .send()
        .await?
        .json()
        .await?;

    let (device_code, user_code, verification_uri) =
        match (code.device_code, code.user_code, code.verification_uri) {
            (Some(d), Some(u), Some(v)) => (d, u, v),
            _ => {
                return Err(AuthError::msg(
                    code.error_description
                        .unwrap_or_else(|| "Não foi possível iniciar o login no GitHub".into()),
                ))
            }
        };

    // Copia antes de abrir o navegador, para o código já estar colado
    // quando a página do GitHub aparecer.
    let copied = app.clipboard().write_text(user_code.clone()).is_ok();

    let info = DeviceCodeInfo {
        user_code,
        verification_uri: verification_uri.clone(),
        copied,
    };
    let _ = app.emit("auth:device-code", &info);
    let _ = tauri_plugin_opener::open_url(verification_uri, None::<&str>);

    let mut interval = Duration::from_secs(code.interval.unwrap_or(5));
    let deadline = Instant::now() + Duration::from_secs(code.expires_in.unwrap_or(900));

    while Instant::now() < deadline {
        tokio::select! {
            _ = tokio::time::sleep(interval) => {}
            _ = notify.notified() => {
                return Err(AuthError::msg("Login cancelado"));
            }
        }

        let body: AccessTokenResponse = client()
            .post("https://github.com/login/oauth/access_token")
            .header("Accept", "application/json")
            .json(&serde_json::json!({
                "client_id": CLIENT_ID,
                "device_code": device_code,
                "grant_type": "urn:ietf:params:oauth:grant-type:device_code",
            }))
            .send()
            .await?
            .json()
            .await?;

        if let Some(token) = body.access_token {
            let user = fetch_user(&token)
                .await?
                .ok_or_else(|| AuthError::msg("Não foi possível obter o usuário do GitHub"))?;
            save_token(&app, &token).map_err(|e| AuthError::msg(e.to_string()))?;
            salvar_perfil(&app, &user);
            *state.cached_login.lock().await = Some(user.login.clone());
            return Ok(user);
        }

        match body.error.as_deref() {
            Some("authorization_pending") | None => {}
            Some("slow_down") => interval += Duration::from_secs(5),
            Some("access_denied") => return Err(AuthError::msg("Autorização negada")),
            Some("expired_token") => {
                return Err(AuthError::msg("O código expirou, tente de novo"))
            }
            Some(other) => return Err(AuthError::msg(other.to_string())),
        }
    }

    Err(AuthError::msg("O código expirou, tente de novo"))
}

// ---------------------------------------------------------------------
// Commands expostos ao frontend (equivalente aos handlers `ipcMain.handle`)
// ---------------------------------------------------------------------

#[tauri::command]
pub async fn auth_get_user(
    app: AppHandle,
    state: State<'_, AuthState>,
) -> Result<Option<GithubUser>, AuthError> {
    let Some(token) = load_token(&app) else {
        return Ok(None);
    };
    let mut tentativa = 1;
    let user = loop {
        match fetch_user(&token).await {
            Ok(Some(u)) => {
                salvar_perfil(&app, &u);
                break u;
            }
            Ok(None) => {
                eprintln!("auth: o GitHub recusou o token salvo, é preciso entrar de novo");
                apagar_perfil(&app);
                return Ok(None);
            }
            Err(e) => {
                eprintln!("auth: não confirmou o login no GitHub ({e})");
                if let Some(u) = ler_perfil(&app) {
                    break u;
                }
                // Sem perfil guardado: ao ligar o PC, a rede pode demorar a subir.
                if tentativa == 3 {
                    return Err(AuthError::msg(
                        "Seu login está salvo, mas não consegui falar com o GitHub. Confira a internet e abra o app de novo.",
                    ));
                }
                tentativa += 1;
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
        }
    };
    *state.cached_login.lock().await = Some(user.login.clone());
    Ok(Some(user))
}

#[tauri::command]
pub async fn auth_login(
    app: AppHandle,
    state: State<'_, AuthState>,
) -> Result<GithubUser, AuthError> {
    run_login(app, state).await
}

#[tauri::command]
pub async fn auth_cancel(state: State<'_, AuthState>) -> Result<(), AuthError> {
    if let Some(notify) = state.current_login.lock().await.take() {
        notify.notify_waiters();
    }
    Ok(())
}

#[tauri::command]
pub async fn auth_logout(app: AppHandle, state: State<'_, AuthState>) -> Result<(), AuthError> {
    *state.cached_login.lock().await = None;
    clear_token(&app);
    apagar_perfil(&app);
    Ok(())
}

/// Login do GitHub de quem usa o app, para repassar aos agentes.
pub async fn github_login(state: &State<'_, AuthState>) -> Option<String> {
    state.cached_login.lock().await.clone()
}

#[cfg(test)]
mod tests {
    use super::{classificar, Resposta};
    use reqwest::StatusCode;

    #[test]
    fn so_token_recusado_pede_login_de_novo() {
        assert_eq!(classificar(StatusCode::OK), Resposta::Aceito);
        assert_eq!(classificar(StatusCode::UNAUTHORIZED), Resposta::Recusado);
        for s in [StatusCode::FORBIDDEN, StatusCode::TOO_MANY_REQUESTS, StatusCode::INTERNAL_SERVER_ERROR, StatusCode::BAD_GATEWAY] {
            assert_eq!(classificar(s), Resposta::Indisponivel, "{s}");
        }
    }

    /// Diagnóstico do chaveiro: grava, lê e apaga um valor falso numa conta
    /// de teste (nunca toca no token real). Rodar com
    /// `cargo test chaveiro -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn chaveiro_grava_e_le_de_volta() {
        let entry = keyring::Entry::new("horlux-diagnostico", "teste").unwrap();
        println!("set_password: {:?}", entry.set_password("valor-falso").map_err(|e| e.to_string()));
        println!("get_password: {:?}", entry.get_password().map_err(|e| e.to_string()));
        // Entrada nova, como num segundo processo.
        let outra = keyring::Entry::new("horlux-diagnostico", "teste").unwrap();
        println!("get (entrada nova): {:?}", outra.get_password().map_err(|e| e.to_string()));
        let _ = entry.delete_credential();
    }
}
