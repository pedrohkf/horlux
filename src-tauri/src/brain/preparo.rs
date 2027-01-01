//! O que falta para usar um projeto recém-baixado: dependências e `.env`.
//! Só detecta; instalar roda scripts do projeto, então quem decide é a pessoa.

use std::io::ErrorKind;
use std::path::Path;
use std::process::{Command, Stdio};

use serde::Serialize;

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Preparo {
    pub pasta: String,
    /// Comando que instala as dependências, se houver o que instalar.
    pub instalar: Option<String>,
    /// Há `.env.example` e não há `.env`.
    pub falta_env: bool,
}

/// O arquivo de trava diz qual gerenciador o projeto usa. O primeiro que existir vale.
const NODE: &[(&str, &str)] = &[
    ("pnpm-lock.yaml", "pnpm install --frozen-lockfile"),
    ("yarn.lock", "yarn install"),
    ("bun.lock", "bun install --frozen-lockfile"),
    ("bun.lockb", "bun install --frozen-lockfile"),
    ("package-lock.json", "npm ci"),
    ("npm-shrinkwrap.json", "npm ci"),
    ("package.json", "npm install"),
];

fn comando(pasta: &Path) -> Option<&'static str> {
    let tem = |a: &str| pasta.join(a).is_file();
    if tem("package.json") {
        return NODE.iter().find(|(a, _)| tem(a) && !pasta.join("node_modules").exists()).map(|(_, c)| *c);
    }
    [("go.mod", "go mod download"), ("Cargo.toml", "cargo fetch")].iter().find(|(a, _)| tem(a)).map(|(_, c)| *c)
}

pub fn verificar(pasta: &Path) -> Preparo {
    Preparo {
        pasta: pasta.to_string_lossy().into_owned(),
        instalar: comando(pasta).map(String::from),
        falta_env: pasta.join(".env.example").is_file() && !pasta.join(".env").exists(),
    }
}

/// Roda o comando detectado agora, desde que ainda seja o que a pessoa aprovou.
pub fn instalar(pasta: &Path, aprovado: &str) -> Result<(), String> {
    let linha = comando(pasta).filter(|c| *c == aprovado).ok_or("O projeto mudou desde a pergunta. Confira e tente de novo.")?;
    let mut partes = linha.split(' ');
    let programa = partes.next().unwrap_or_default();
    // No Windows, npm, pnpm e yarn são arquivos .cmd: precisam do cmd.exe.
    let mut c = if cfg!(windows) {
        let mut c = Command::new("cmd");
        c.args(["/C", programa]);
        c
    } else {
        Command::new(programa)
    };
    super::repositorio::sem_console(&mut c);
    let o = c.args(partes).current_dir(pasta).stdin(Stdio::null()).output().map_err(|e| {
        if e.kind() == ErrorKind::NotFound {
            format!("Não achei o `{programa}` neste computador. Instale e tente de novo.")
        } else {
            format!("Não consegui rodar `{linha}`: {e}")
        }
    })?;
    if o.status.success() {
        return Ok(());
    }
    let saida = if o.stderr.is_empty() { &o.stdout } else { &o.stderr };
    let texto = String::from_utf8_lossy(saida);
    let linhas: Vec<&str> = texto.lines().filter(|l| !l.trim().is_empty()).collect();
    Err(format!("`{linha}` falhou:\n{}", linhas[linhas.len().saturating_sub(12)..].join("\n")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detecta_o_gerenciador_e_o_env() {
        let d = std::env::temp_dir().join(format!("horlux-preparo-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let cria = |a: &str| std::fs::write(d.join(a), "").unwrap();
        assert_eq!((comando(&d), verificar(&d).falta_env), (None, false));
        cria("go.mod");
        assert_eq!(comando(&d), Some("go mod download"));
        cria("package.json");
        assert_eq!(comando(&d), Some("npm install"));
        cria("package-lock.json");
        cria(".env.example");
        assert_eq!((comando(&d), verificar(&d).falta_env), (Some("npm ci"), true));
        assert!(instalar(&d, "npm install").is_err(), "só roda o que foi aprovado");
        cria(".env");
        std::fs::create_dir(d.join("node_modules")).unwrap();
        assert_eq!((comando(&d), verificar(&d).falta_env), (None, false));
        std::fs::remove_dir_all(&d).ok();
    }
}
