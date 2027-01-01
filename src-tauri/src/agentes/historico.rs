//! Histórico das conversas com os pets, em SQLite (`conversas.db`, na pasta de
//! dados do app). Só acrescenta: cada resposta concluída vira um lote de
//! `INSERT`s, sem regravar o resto. O cérebro (`brain.db`) é outro banco, de
//! propósito: aqui é registro bruto, lá é conhecimento curado.

use std::collections::HashMap;
use std::path::PathBuf;

use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

const MAX_LOTE: usize = 500;
const MAX_TEXTO: usize = 1_000_000;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MensagemSalva {
    pub id: String,
    pub pet_id: String,
    /// "texto" ou "atividade".
    pub tipo: String,
    /// "usuario" ou o id do pet. Vazio nas atividades.
    pub de: String,
    pub texto: String,
    pub em: String,
}

#[derive(Debug, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Historico {
    pub mensagens: Vec<MensagemSalva>,
    pub sessoes: HashMap<String, String>,
}

pub fn abrir(caminho: &std::path::Path) -> rusqlite::Result<Connection> {
    let conn = Connection::open(caminho)?;
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         CREATE TABLE IF NOT EXISTS mensagens (
             seq    INTEGER PRIMARY KEY AUTOINCREMENT,
             id     TEXT NOT NULL UNIQUE,
             pet_id TEXT NOT NULL,
             tipo   TEXT NOT NULL,
             de     TEXT NOT NULL,
             texto  TEXT NOT NULL,
             em     TEXT NOT NULL
         );
         CREATE INDEX IF NOT EXISTS idx_mensagens_pet ON mensagens (pet_id, seq);
         CREATE TABLE IF NOT EXISTS sessoes (
             pet_id TEXT PRIMARY KEY,
             sessao TEXT NOT NULL
         );",
    )?;
    conn.execute_batch(crate::sincronia::ESQUEMA_LOCAL)?;
    crate::sincronia::instalar(&conn, &crate::sincronia::CONVERSAS)?;
    Ok(conn)
}

/// Grava o lote de uma vez. `INSERT OR IGNORE` no id: regravar não duplica.
pub fn gravar(
    conn: &mut Connection,
    pet_id: &str,
    mensagens: &[MensagemSalva],
    sessao: Option<&str>,
) -> rusqlite::Result<()> {
    let tx = conn.transaction()?;
    {
        let mut ins = tx.prepare(
            "INSERT OR IGNORE INTO mensagens (id, pet_id, tipo, de, texto, em) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        )?;
        for m in mensagens {
            ins.execute(params![m.id, pet_id, m.tipo, m.de, m.texto, m.em])?;
        }
    }
    if let Some(s) = sessao {
        tx.execute(
            "INSERT INTO sessoes (pet_id, sessao) VALUES (?1, ?2)
             ON CONFLICT(pet_id) DO UPDATE SET sessao = excluded.sessao",
            params![pet_id, s],
        )?;
    }
    tx.commit()
}

/// As últimas `limite` mensagens de cada pet, em ordem cronológica. Pela hora
/// (UTC) e não por `seq`: as de outro PC podem chegar depois.
pub fn carregar(conn: &Connection, limite: u32) -> rusqlite::Result<Historico> {
    let mut h = Historico::default();
    let mut q = conn.prepare(
        "SELECT id, pet_id, tipo, de, texto, em FROM (
             SELECT *, ROW_NUMBER() OVER (PARTITION BY pet_id ORDER BY em DESC, seq DESC) AS n FROM mensagens
         ) WHERE n <= ?1 ORDER BY em, seq",
    )?;
    let linhas = q.query_map(params![limite], |r| {
        Ok(MensagemSalva { id: r.get(0)?, pet_id: r.get(1)?, tipo: r.get(2)?, de: r.get(3)?, texto: r.get(4)?, em: r.get(5)? })
    })?;
    for l in linhas {
        h.mensagens.push(l?);
    }
    let mut s = conn.prepare("SELECT pet_id, sessao FROM sessoes")?;
    for l in s.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
        let (p, ses) = l?;
        h.sessoes.insert(p, ses);
    }
    Ok(h)
}

/// Apaga a conversa do pet e esquece a sessão do Claude Code, então a
/// próxima mensagem começa do zero.
pub fn limpar(conn: &mut Connection, pet_id: &str) -> rusqlite::Result<()> {
    let tx = conn.transaction()?;
    tx.execute("DELETE FROM mensagens WHERE pet_id = ?1", params![pet_id])?;
    tx.execute("DELETE FROM sessoes WHERE pet_id = ?1", params![pet_id])?;
    tx.commit()
}

fn caminho(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir.join("conversas.db"))
}

fn conexao(app: &AppHandle) -> Result<Connection, String> {
    abrir(&caminho(app)?).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn historico_carregar(app: AppHandle, limite: Option<u32>) -> Result<Historico, String> {
    carregar(&conexao(&app)?, limite.unwrap_or(100).min(1000)).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn historico_gravar(
    app: AppHandle,
    pet_id: String,
    mensagens: Vec<MensagemSalva>,
    sessao: Option<String>,
) -> Result<(), String> {
    if mensagens.len() > MAX_LOTE {
        return Err("Lote grande demais".into());
    }
    if mensagens.iter().any(|m| m.texto.len() > MAX_TEXTO || !matches!(m.tipo.as_str(), "texto" | "atividade")) {
        return Err("Mensagem inválida".into());
    }
    let mensagens: Vec<MensagemSalva> = mensagens.into_iter().map(|m| MensagemSalva { pet_id: pet_id.clone(), ..m }).collect();
    gravar(&mut conexao(&app)?, &pet_id, &mensagens, sessao.as_deref()).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn historico_limpar(app: AppHandle, pet_id: String) -> Result<(), String> {
    limpar(&mut conexao(&app)?, &pet_id).map_err(|e| e.to_string())?;
    // Os anexos enviados ao agente também saem do disco.
    if pet_id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        let _ = std::fs::remove_dir_all(super::pasta_anexos(&app, &pet_id)?);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn msg(id: &str, texto: &str) -> MensagemSalva {
        MensagemSalva { id: id.into(), pet_id: "orion".into(), tipo: "texto".into(), de: "usuario".into(), texto: texto.into(), em: "2026-11-08T10:00:00Z".into() }
    }

    fn banco() -> Connection {
        abrir(std::path::Path::new(":memory:")).unwrap()
    }

    #[test]
    fn grava_e_carrega_em_ordem_com_a_sessao() {
        let mut c = banco();
        gravar(&mut c, "orion", &[msg("a", "um"), msg("b", "dois")], Some("sess-1")).unwrap();
        let h = carregar(&c, 100).unwrap();
        assert_eq!(h.mensagens.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["a", "b"]);
        assert_eq!(h.sessoes.get("orion").map(String::as_str), Some("sess-1"));
    }

    #[test]
    fn regravar_o_mesmo_id_nao_duplica() {
        let mut c = banco();
        gravar(&mut c, "orion", &[msg("a", "um")], None).unwrap();
        gravar(&mut c, "orion", &[msg("a", "um")], None).unwrap();
        assert_eq!(carregar(&c, 100).unwrap().mensagens.len(), 1);
    }

    #[test]
    fn limite_pega_as_ultimas_de_cada_pet() {
        let mut c = banco();
        gravar(&mut c, "orion", &[msg("a", "1"), msg("b", "2"), msg("c", "3")], None).unwrap();
        let h = carregar(&c, 2).unwrap();
        assert_eq!(h.mensagens.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["b", "c"]);
    }

    #[test]
    fn limpar_apaga_mensagens_e_sessao_so_daquele_pet() {
        let mut c = banco();
        gravar(&mut c, "orion", &[msg("a", "1")], Some("s")).unwrap();
        let mut outra = msg("z", "x");
        outra.pet_id = "bolt".into();
        gravar(&mut c, "bolt", &[outra], Some("t")).unwrap();
        limpar(&mut c, "orion").unwrap();
        let h = carregar(&c, 100).unwrap();
        assert_eq!(h.mensagens.len(), 1);
        assert!(!h.sessoes.contains_key("orion") && h.sessoes.contains_key("bolt"));
    }
}
