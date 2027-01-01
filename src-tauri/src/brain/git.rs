//! Leitura do Git para o harness (Etapa 5): commits de uma tarefa, branch e
//! arquivos alterados. Só lê, nunca escreve no repositório. Falha de git
//! (fora de um repositório, git ausente) vira "nada observado", nunca erro.

use std::path::Path;
use std::process::Command;

#[derive(Debug, Clone, PartialEq)]
pub struct GitCommit {
    pub hash: String,
    pub author: String,
    /// Data do autor, ISO 8601.
    pub date: String,
    pub subject: String,
    pub files: Vec<String>,
}

const MAX_COMMITS: usize = 200;
const MAX_FILES: usize = 200;

fn git(dir: &Path, args: &[&str]) -> Option<String> {
    Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
}

/// Aceita só hash hexadecimal ou `HEAD`: o valor vai para a linha de comando
/// e não pode ser lido pelo git como uma opção.
fn is_rev(r: &str) -> bool {
    r == "HEAD" || ((7..=40).contains(&r.len()) && r.chars().all(|c| c.is_ascii_hexdigit()))
}

/// Interpreta a saída de `git log --name-only` no formato usado em `commits_between`.
pub fn parse_log(out: &str) -> Vec<GitCommit> {
    out.split('\x1e')
        .filter(|r| !r.trim().is_empty())
        .filter_map(|record| {
            let mut lines = record.lines();
            let mut head = lines.next()?.split('\x1f');
            let hash = head.next()?.trim().to_string();
            if hash.is_empty() {
                return None;
            }
            Some(GitCommit {
                hash,
                author: head.next().unwrap_or("").to_string(),
                date: head.next().unwrap_or("").to_string(),
                subject: head.next().unwrap_or("").to_string(),
                files: lines.map(str::trim).filter(|l| !l.is_empty()).take(MAX_FILES).map(String::from).collect(),
            })
        })
        .take(MAX_COMMITS)
        .collect()
}

/// Commits em `from..to`, do mais antigo para o mais novo.
pub fn commits_between(dir: &Path, from: &str, to: &str) -> Vec<GitCommit> {
    if !is_rev(from) || !is_rev(to) || from == to {
        return vec![];
    }
    let range = format!("{from}..{to}");
    git(dir, &["log", "--reverse", "--name-only", "--format=%x1e%H%x1f%an%x1f%aI%x1f%s", &range])
        .map(|o| parse_log(&o))
        .unwrap_or_default()
}

pub fn current_branch(dir: &Path) -> Option<String> {
    git(dir, &["rev-parse", "--abbrev-ref", "HEAD"]).map(|b| b.trim().to_string()).filter(|b| !b.is_empty())
}

/// Interpreta `git status --porcelain -z`.
pub fn parse_status(out: &str) -> Vec<String> {
    let mut files = vec![];
    let mut it = out.split('\0');
    while let Some(entry) = it.next() {
        if entry.len() < 4 {
            continue;
        }
        let (xy, path) = entry.split_at(3);
        files.push(path.to_string());
        // Renomeação e cópia trazem o caminho de origem como entrada seguinte.
        if xy.starts_with(['R', 'C']) || xy[1..2].contains(['R', 'C']) {
            it.next();
        }
    }
    files.truncate(MAX_FILES);
    files
}

/// Arquivos com alteração ainda não commitada.
pub fn working_changes(dir: &Path) -> Vec<String> {
    git(dir, &["status", "--porcelain", "-z"]).map(|o| parse_status(&o)).unwrap_or_default()
}

/// Todos os arquivos que o ambiente viu mudar desde `start_commit`: os dos
/// commits da tarefa e os ainda sem commit.
pub fn observed_files(dir: &Path, start_commit: Option<&str>) -> Vec<String> {
    let mut files: Vec<String> = start_commit
        .map(|s| commits_between(dir, s, "HEAD").into_iter().flat_map(|c| c.files).collect())
        .unwrap_or_default();
    files.extend(working_changes(dir));
    files.sort();
    files.dedup();
    files
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_output_is_parsed_into_commits_with_files() {
        let out = "\x1eaaaaaaa\x1fAna\x1f2026-11-11T10:00:00-03:00\x1fadiciona login\n\nsrc/a.rs\nsrc/b.rs\n\x1ebbbbbbb\x1fBeto\x1f2026-11-11T11:00:00-03:00\x1fconserta\n\nREADME.md\n";
        let c = parse_log(out);
        assert_eq!(c.len(), 2);
        assert_eq!((c[0].hash.as_str(), c[0].author.as_str(), c[0].subject.as_str()), ("aaaaaaa", "Ana", "adiciona login"));
        assert_eq!(c[0].files, vec!["src/a.rs", "src/b.rs"]);
        assert_eq!(c[1].files, vec!["README.md"]);
        assert!(parse_log("").is_empty());
    }

    #[test]
    fn status_output_handles_renames_and_spaces() {
        let out = " M src/a.rs\0?? novo arquivo.txt\0R  novo.rs\0velho.rs\0";
        assert_eq!(parse_status(out), vec!["src/a.rs", "novo arquivo.txt", "novo.rs"]);
    }

    #[test]
    fn only_hashes_and_head_are_accepted_as_revisions() {
        assert!(is_rev("HEAD") && is_rev("b917d2b70e3a9d1cb726867cecac5fece9830010") && is_rev("b917d2b"));
        assert!(!is_rev("--output=/tmp/x") && !is_rev("main") && !is_rev("abc") && !is_rev(""));
        assert!(commits_between(Path::new("."), "--output=/tmp/x", "HEAD").is_empty());
    }

    #[test]
    fn this_repository_is_readable() {
        // Fora de um repositório (CI sem .git) tudo devolve vazio, sem erro.
        let _ = current_branch(Path::new("."));
        let _ = observed_files(Path::new("."), None);
    }
}
