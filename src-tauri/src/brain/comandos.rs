//! Comandos Tauri do cérebro, chamados pela interface.

use super::db::{Agent, Brain, GraphQuery, GraphView, Memory, NewAgent, Overview, ReviewItem};

#[tauri::command]
pub fn brain_graph(query: GraphQuery) -> Result<GraphView, String> {
    Brain::open_default()
        .and_then(|b| b.graph_view(&query))
        .map_err(|e| e.to_string())
}

/// Títulos das notas, para a pesquisa.
#[tauri::command]
pub fn brain_titles() -> Result<Vec<(i64, String)>, String> {
    Brain::open_default()
        .and_then(|b| b.titles())
        .map_err(|e| e.to_string())
}

/// Números do cérebro para a aba "Visão geral".
#[tauri::command]
pub fn brain_overview() -> Result<Overview, String> {
    Brain::open_default().and_then(|b| b.overview()).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn brain_memory(id: i64) -> Result<Option<Memory>, String> {
    Brain::open_default()
        .and_then(|b| b.read(id))
        .map_err(|e| e.to_string())
}

/// Lista os agentes ativos. Na primeira vez (tabela vazia) cria o Orion, que
/// trabalha na pasta deste projeto.
#[tauri::command]
pub fn agents_list() -> Result<Vec<Agent>, String> {
    let b = Brain::open_default().map_err(|e| e.to_string())?;
    let pasta = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map(|p| p.to_string_lossy().into_owned());
    b.seed_first_agent(&NewAgent {
        name: "Orion".into(),
        project: "horlux".into(),
        engine: "claude-code".into(),
        shape: Some("triangulo".into()),
        color: Some("#ff5a4d".into()),
        folder: pasta,
        pinned: true,
        ..Default::default()
    })
    .map_err(|e| e.to_string())?;
    b.list_agents().map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn agents_create(agent: NewAgent, template: Option<String>) -> Result<Agent, String> {
    let agent = match template.as_deref() {
        Some(id) => super::modelos::aplicar(id, agent)?,
        None => agent,
    };
    Brain::open_default()
        .and_then(|b| super::workspace::criar_agente(&b, agent))
        .map_err(|e| e.to_string())
}

/// `skills` vazio (`null`): o agente usa todas as instaladas.
#[tauri::command]
pub fn agents_set_skills(id: String, skills: Option<Vec<String>>) -> Result<(), String> {
    Brain::open_default()
        .and_then(|b| b.set_agent_skills(&id, skills.as_deref()))
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn agents_archive(id: String) -> Result<(), String> {
    Brain::open_default()
        .and_then(|b| b.archive_agent(&id))
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn agents_templates() -> Vec<super::modelos::Modelo> {
    super::modelos::MODELOS.to_vec()
}

/// Memórias que pedem uma pessoa: marcadas para conferir ou contestadas.
#[tauri::command]
pub fn brain_review_queue() -> Result<Vec<ReviewItem>, String> {
    Brain::open_default().and_then(|b| b.review_queue(None)).map_err(|e| e.to_string())
}

/// `decision`: "CONFIRM" (continua valendo) ou "INVALIDATE" (não vale mais).
#[tauri::command]
pub fn brain_review_resolve(id: i64, decision: String, note: Option<String>) -> Result<(), String> {
    Brain::open_default()
        .and_then(|b| b.review_memory(id, &decision, note.as_deref()))
        .map_err(|e| e.to_string())
}

/// Referências de design da pasta de refs (memórias `ref:*` do projeto `design`).
#[tauri::command]
pub fn refs_list() -> Result<Vec<super::refs::DesignRef>, String> {
    let b = Brain::open_default().map_err(|e| e.to_string())?;
    let mut refs = b.list_design_refs().map_err(|e| e.to_string())?;
    // O escopo guarda o projeto simplificado; a tela usa o nome que está nos agentes.
    let agentes = b.list_agents().map_err(|e| e.to_string())?;
    for p in refs.iter_mut().filter_map(|r| r.projeto.as_mut()) {
        if let Some(a) = agentes.iter().find(|a| super::db::slug(&a.project) == *p) {
            *p = a.project.clone();
        }
    }
    Ok(refs)
}

/// Passa a ref para um projeto, ou para todos (`projeto` vazio).
#[tauri::command]
pub fn refs_mover(id: i64, projeto: Option<String>) -> Result<(), String> {
    Brain::open_default().and_then(|b| b.mover_ref(id, projeto.as_deref())).map_err(|e| e.to_string())
}

/// `origem`: de onde veio (nome do arquivo .md), vira a fonte declarada.
/// `imagens`: gravadas em `~/.horlux/refs/<nome>-<momento>/` e listadas na ref.
#[tauri::command]
pub fn refs_save(
    nome: String,
    projeto: Option<String>,
    conteudo: String,
    origem: Option<String>,
    imagens: Option<Vec<super::refs::ImagemEntrada>>,
) -> Result<i64, String> {
    use super::refs;
    let imagens = imagens.unwrap_or_default();
    let gravadas = if imagens.is_empty() {
        vec![]
    } else {
        let agora = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_millis());
        let dir = refs::pasta_refs().map_err(|e| e.to_string())?.join(format!("{}-{agora}", super::db::slug(&nome)));
        refs::gravar_imagens(&dir, &imagens)?
    };
    Brain::open_default()
        .and_then(|b| b.save_design_ref(&nome, projeto.as_deref(), &conteudo, origem.as_deref(), &gravadas))
        .map_err(|e| e.to_string())
}

/// Miniatura de uma imagem (de uma ref ou recém-arrastada) como data URL.
/// Só extensões de imagem e no máximo 10 MB.
#[tauri::command]
pub fn refs_imagem(caminho: String) -> Result<String, String> {
    use base64::Engine;
    let p = std::path::Path::new(&caminho);
    if !super::refs::e_imagem(p) {
        return Err(format!("Não é uma imagem: {caminho}"));
    }
    let tamanho = std::fs::metadata(p).map_err(|e| format!("Não achei {caminho}: {e}"))?.len();
    if tamanho > super::refs::MAX_IMAGEM_BYTES {
        return Err(format!("Imagem grande demais: {caminho}"));
    }
    let bytes = std::fs::read(p).map_err(|e| e.to_string())?;
    let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("png").to_lowercase();
    let mime = match ext.as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        _ => "image/png",
    };
    Ok(format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)))
}

#[tauri::command]
pub fn refs_remove(id: i64) -> Result<(), String> {
    Brain::open_default().and_then(|b| b.remove_design_ref(id)).map_err(|e| e.to_string())
}

/// Lê um .md/.txt arrastado para a pasta de refs. No Linux o WebKit entrega o
/// arraste do gerenciador de arquivos como caminhos (`file://`), não como
/// arquivos, então a leitura acontece aqui. Só texto, e no máximo 512 KB.
#[tauri::command]
pub fn refs_ler_arquivo(caminho: String) -> Result<(String, String), String> {
    let p = std::path::PathBuf::from(&caminho);
    let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    if !matches!(ext.as_str(), "md" | "markdown" | "txt") {
        return Err(format!("Só arquivos .md ou .txt (veio: {caminho})"));
    }
    let tamanho = std::fs::metadata(&p).map_err(|e| format!("Não consegui abrir {caminho}: {e}"))?.len();
    if tamanho > 512 * 1024 {
        return Err(format!("Arquivo grande demais (máx. 512 KB): {caminho}"));
    }
    let conteudo = std::fs::read_to_string(&p).map_err(|e| format!("Não consegui ler {caminho} como texto: {e}"))?;
    let nome = p.file_name().and_then(|n| n.to_str()).unwrap_or("referencia.md").to_string();
    Ok((nome, conteudo))
}
