//! Referências de design: a "pasta de refs" da interface.
//!
//! Uma ref é uma memória comum do cérebro (projeto `design`, tipo `CONVENTION`,
//! escopo `ref:<nome>`), então o agente Designer a acha com `search` e ela
//! aparece no grafo. Salvar de novo com o mesmo nome substitui a anterior sem
//! apagá-la. Ref de um projeto só usa o escopo `ref:<projeto>:<nome>`, e a busca
//! dos agentes de outros projetos não a mostra. Remover a marca como inválida (continua legível pelo id).
//!
//! Imagens: os arquivos ficam em `~/.horlux/refs/<nome>-<momento>/` e a memória
//! lista os caminhos numa seção própria, para o agente abrir com `Read`.

use std::path::{Path, PathBuf};

use rusqlite::params;
use serde::{Deserialize, Serialize};

use super::db::{slug, Brain, BrainError, NewMemory};

pub const PROJETO: &str = "design";
pub const PREFIXO_TITULO: &str = "Ref de design: ";
const SECAO_IMAGENS: &str = "## Imagens de referência";
pub const EXT_IMAGEM: &[&str] = &["png", "jpg", "jpeg", "webp", "gif"];
pub const MAX_IMAGENS: usize = 12;
pub const MAX_IMAGEM_BYTES: u64 = 10 * 1024 * 1024;

/// Pasta das imagens das refs, ao lado do banco do cérebro.
pub fn pasta_refs() -> Result<PathBuf, BrainError> {
    let db = super::db::default_path()?;
    Ok(db.parent().map(Path::to_path_buf).unwrap_or_default().join("refs"))
}

/// Começo do escopo das refs de um projeto. O projeto `design` é o do Designer,
/// que atende todos: não tem refs próprias e vê todas.
pub fn prefixo_do_projeto(projeto: &str) -> Option<String> {
    let p = slug(projeto);
    (!p.is_empty() && p != PROJETO).then(|| format!("ref:{p}:"))
}

fn escopo_da_ref(nome: &str, projeto: Option<&str>) -> String {
    let prefixo = projeto.and_then(prefixo_do_projeto).unwrap_or_else(|| "ref:".into());
    format!("{prefixo}{}", slug(nome))
}

pub fn e_imagem(p: &Path) -> bool {
    p.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| EXT_IMAGEM.contains(&e.to_lowercase().as_str()))
}

/// Uma imagem vinda da interface: ou o conteúdo em base64 (botão de importar),
/// ou o caminho no disco (arquivo arrastado para a janela).
#[derive(Debug, Deserialize)]
pub struct ImagemEntrada {
    pub nome: String,
    pub dados: Option<String>,
    pub caminho: Option<String>,
}

fn nome_seguro(nome: &str) -> String {
    let limpo: String = nome
        .chars()
        .map(|c| if c.is_alphanumeric() || matches!(c, '.' | '-' | '_') { c } else { '_' })
        .take(80)
        .collect();
    let limpo = limpo.trim_start_matches('.').to_string();
    if limpo.is_empty() { "imagem.png".into() } else { limpo }
}

/// Copia as imagens para `dir` e devolve os caminhos gravados.
pub fn gravar_imagens(dir: &Path, imagens: &[ImagemEntrada]) -> Result<Vec<PathBuf>, String> {
    use base64::Engine;
    if imagens.is_empty() {
        return Ok(vec![]);
    }
    if imagens.len() > MAX_IMAGENS {
        return Err(format!("No máximo {MAX_IMAGENS} imagens por referência"));
    }
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let mut gravadas = Vec::new();
    for (i, img) in imagens.iter().enumerate() {
        let nome = nome_seguro(&img.nome);
        if !e_imagem(Path::new(&nome)) {
            return Err(format!("'{}' não é uma imagem (use {})", img.nome, EXT_IMAGEM.join(", ")));
        }
        let bytes = match (&img.dados, &img.caminho) {
            (Some(d), _) => base64::engine::general_purpose::STANDARD
                .decode(d.trim())
                .map_err(|_| format!("A imagem '{}' está corrompida", img.nome))?,
            (None, Some(c)) => std::fs::read(c).map_err(|e| format!("Não consegui ler {c}: {e}"))?,
            (None, None) => return Err(format!("A imagem '{}' veio sem conteúdo", img.nome)),
        };
        if bytes.len() as u64 > MAX_IMAGEM_BYTES {
            return Err(format!("A imagem '{}' passa de 10 MB", img.nome));
        }
        let destino = dir.join(format!("{}-{nome}", i + 1));
        std::fs::write(&destino, bytes).map_err(|e| e.to_string())?;
        gravadas.push(destino);
    }
    Ok(gravadas)
}

/// A ref pode ter sido salva em outro PC (até em outro sistema): troca o começo
/// dos caminhos das imagens pela pasta de refs daqui.
pub fn caminhos_deste_pc(conteudo: &str) -> String {
    let Ok(raiz) = pasta_refs() else { return conteudo.to_string() };
    let trocar = |l: &str| -> Option<String> {
        let c = l.strip_prefix("- ")?.trim();
        let i = c.replace('\\', "/").find("/.horlux/refs/")?;
        let partes: Vec<&str> = c[i + "/.horlux/refs/".len()..].split(['/', '\\']).collect();
        if partes.iter().any(|p| matches!(*p, "" | "." | "..")) {
            return None;
        }
        let p = partes.iter().fold(raiz.clone(), |p, x| p.join(x));
        Some(format!("- {}", p.display()))
    };
    let Some(i) = conteudo.find(SECAO_IMAGENS) else { return conteudo.to_string() };
    let secao: Vec<String> = conteudo[i..].split('\n').map(|l| trocar(l).unwrap_or_else(|| l.to_string())).collect();
    format!("{}{}", &conteudo[..i], secao.join("\n"))
}

/// Caminhos listados na seção de imagens do conteúdo de uma ref.
fn imagens_do_conteudo(conteudo: &str) -> Vec<String> {
    let Some(i) = conteudo.find(SECAO_IMAGENS) else { return vec![] };
    conteudo[i + SECAO_IMAGENS.len()..]
        .lines()
        .take_while(|l| !l.starts_with("## "))
        .filter_map(|l| l.strip_prefix("- "))
        .map(|c| c.trim().to_string())
        .filter(|c| e_imagem(Path::new(c)))
        .collect()
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DesignRef {
    pub id: i64,
    /// Nome que a pessoa deu ("Apple").
    pub nome: String,
    /// Escopo no cérebro (`ref:apple` ou `ref:acena:apple`).
    pub escopo: String,
    /// Projeto dono, como no escopo. Vazio: vale para todos.
    pub projeto: Option<String>,
    pub resumo: String,
    pub conteudo: String,
    pub atualizada_em: String,
    /// Vezes que um agente buscou ou leu a ref.
    pub acessos: i64,
    /// Caminhos das imagens da ref, no disco.
    pub imagens: Vec<String>,
}

pub struct RefDoAgente<'a> {
    pub nome: &'a str,
    /// Vazio: vale para todos.
    pub projeto: Option<&'a str>,
    pub conteudo: &'a str,
    pub resumo: Option<&'a str>,
    pub origem: Option<&'a str>,
    /// Caminhos no disco.
    pub imagens: Vec<String>,
    pub agente: Option<&'a str>,
}

impl Brain {
    /// Refs ativas, da mais recente para a mais antiga.
    pub fn list_design_refs(&self) -> Result<Vec<DesignRef>, BrainError> {
        let mut st = self.conn.prepare(
            "SELECT id, title, scope, summary, content, updated_at, access_count
             FROM memories
             WHERE project = ?1 AND scope LIKE 'ref:%' AND status = 'ACTIVE'
             ORDER BY updated_at DESC, id DESC",
        )?;
        let refs = st
            .query_map(params![PROJETO], |r| {
                let titulo: String = r.get(1)?;
                let escopo: String = r.get(2)?;
                let conteudo = caminhos_deste_pc(&r.get::<_, String>(4)?);
                Ok(DesignRef {
                    imagens: imagens_do_conteudo(&conteudo),
                    id: r.get(0)?,
                    nome: titulo.strip_prefix(PREFIXO_TITULO).unwrap_or(&titulo).to_string(),
                    projeto: escopo.strip_prefix("ref:").and_then(|e| e.split_once(':')).map(|(p, _)| p.to_string()),
                    escopo,
                    resumo: r.get(3)?,
                    conteudo,
                    atualizada_em: r.get(5)?,
                    acessos: r.get(6)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(refs)
    }

    /// Salva uma ref. Se já houver uma ativa com o mesmo nome, a nova a substitui.
    /// `imagens`: caminhos já gravados (ver [`gravar_imagens`]); entram numa seção própria do conteúdo.
    /// `projeto`: vazio vale para todos.
    pub fn save_design_ref(&self, nome: &str, projeto: Option<&str>, conteudo: &str, origem: Option<&str>, imagens: &[PathBuf]) -> Result<i64, BrainError> {
        self.gravar_ref(nome, &escopo_da_ref(nome, projeto), conteudo, None, origem, imagens, None)
    }

    /// Ref escrita por um agente. O texto substitui o anterior; as imagens já
    /// guardadas continuam e as novas são copiadas para dentro de `raiz`.
    pub fn save_ref_do_agente(&self, raiz: &Path, r: &RefDoAgente) -> Result<i64, BrainError> {
        let base = slug(r.nome);
        if base.is_empty() || r.conteudo.trim().is_empty() {
            return Err(BrainError::msg("A referência precisa de nome e de anotações"));
        }
        let escopo = escopo_da_ref(r.nome, r.projeto);
        let mut imagens: Vec<PathBuf> = self
            .list_design_refs()?
            .into_iter()
            .find(|x| x.escopo == escopo)
            .map(|x| x.imagens.into_iter().map(PathBuf::from).collect())
            .unwrap_or_default();
        // Imagem que já está na ref não entra de novo.
        let novas: Vec<ImagemEntrada> = r
            .imagens
            .iter()
            .filter(|c| !imagens.iter().any(|i| i == Path::new(c)))
            .map(|c| ImagemEntrada {
                nome: Path::new(c).file_name().and_then(|n| n.to_str()).unwrap_or_default().into(),
                dados: None,
                caminho: Some(c.clone()),
            })
            .collect();
        if imagens.len() + novas.len() > MAX_IMAGENS {
            return Err(BrainError::msg(format!("No máximo {MAX_IMAGENS} imagens por referência")));
        }
        let agora = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
        imagens.extend(gravar_imagens(&raiz.join(format!("{base}-{agora}")), &novas).map_err(BrainError::msg)?);
        // A lista de imagens é do app: a que vier no texto sairia repetida.
        let texto = r.conteudo.split(SECAO_IMAGENS).next().unwrap_or_default();
        self.gravar_ref(r.nome, &escopo, texto, r.resumo, r.origem, &imagens, r.agente)
    }

    /// Passa a ref para outro projeto, ou para todos.
    pub fn mover_ref(&self, id: i64, projeto: Option<&str>) -> Result<(), BrainError> {
        let refs = self.list_design_refs()?;
        let r = refs.iter().find(|r| r.id == id).ok_or_else(|| BrainError::msg("Essa referência não está mais na pasta"))?;
        let escopo = escopo_da_ref(&r.nome, projeto);
        if escopo == r.escopo {
            return Ok(());
        }
        if refs.iter().any(|x| x.escopo == escopo) {
            return Err(BrainError::msg(format!("Já existe uma referência \"{}\" nesse destino", r.nome)));
        }
        self.conn.execute("UPDATE memories SET scope = ?1, updated_at = datetime('now') WHERE id = ?2", params![escopo, id])?;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn gravar_ref(&self, nome: &str, escopo: &str, conteudo: &str, resumo: Option<&str>, origem: Option<&str>, imagens: &[PathBuf], agente: Option<&str>) -> Result<i64, BrainError> {
        let nome = nome.trim();
        let base = slug(nome);
        if base.is_empty() {
            return Err(BrainError::msg("A referência precisa de um nome com letras ou números"));
        }
        if conteudo.trim().is_empty() && imagens.is_empty() {
            return Err(BrainError::msg("A referência está vazia: escreva um texto ou adicione imagens"));
        }
        let mut corpo = conteudo.trim().to_string();
        if !imagens.is_empty() {
            let lista: Vec<String> = imagens.iter().map(|p| format!("- {}", p.display())).collect();
            let uso = if corpo.is_empty() {
                "Ainda sem anotações: abra as imagens com Read uma vez e anote estrutura, espaçamento, cores, tipografia, raios e componentes. Se tiver `ref_save`, salve com o mesmo nome."
            } else {
                "Trabalhe pelas anotações acima. Abra uma imagem com Read só se faltar algo que muda o resultado."
            };
            corpo = format!(
                "{corpo}\n\n{SECAO_IMAGENS}\n\n{uso}\n\n{}",
                lista.join("\n")
            )
            .trim_start()
            .to_string();
        }
        let anterior: Option<i64> = self
            .conn
            .query_row(
                "SELECT id FROM memories WHERE project = ?1 AND scope = ?2 AND status = 'ACTIVE' ORDER BY id DESC LIMIT 1",
                params![PROJETO, escopo],
                |r| r.get(0),
            )
            .ok();
        let titulo = format!("{PREFIXO_TITULO}{nome}");
        let resumo = resumo.map(str::to_string).unwrap_or_else(|| format!("Referência de design \"{nome}\" para as telas desse assunto."));
        self.save(&NewMemory {
            project: PROJETO,
            scope: escopo,
            kind: "CONVENTION",
            title: &titulo,
            summary: Some(&resumo),
            content: &corpo,
            sources: origem.unwrap_or(""),
            commit_ref: None,
            supersedes: anterior,
            agent: agente,
            priority: Some(4),
        })
    }

    /// Tira a ref da pasta: vira `INVALIDATED`, sai das buscas, mas não é apagada.
    pub fn remove_design_ref(&self, id: i64) -> Result<(), BrainError> {
        let e_ref: bool = self
            .conn
            .query_row(
                "SELECT 1 FROM memories WHERE id = ?1 AND project = ?2 AND scope LIKE 'ref:%'",
                params![id, PROJETO],
                |_| Ok(true),
            )
            .unwrap_or(false);
        if !e_ref {
            return Err(BrainError::msg(format!("A memória #{id} não é uma referência de design")));
        }
        self.log_status_change(id, super::db::STATUS_INVALIDATED, "Removida da pasta de referências", None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn brain() -> Brain {
        static N: AtomicUsize = AtomicUsize::new(0);
        let p = std::env::temp_dir().join(format!(
            "horlux-refs-{}-{}.db",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = std::fs::remove_file(&p);
        Brain::open(&p).unwrap()
    }

    #[test]
    fn salvar_listar_substituir_e_remover() {
        let b = brain();
        let a = b.save_design_ref("Apple", None, "# Apple\nCorpo 17px", Some("apple.md"), &[]).unwrap();
        let l = b.list_design_refs().unwrap();
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].nome, "Apple");
        assert_eq!(l[0].escopo, "ref:apple");

        // Mesmo nome: a nova substitui, a lista continua com uma só.
        let a2 = b.save_design_ref("apple", None, "# Apple v2", None, &[]).unwrap();
        let l = b.list_design_refs().unwrap();
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].id, a2);
        assert_eq!(b.read(a).unwrap().unwrap().status, "SUPERSEDED");

        b.remove_design_ref(a2).unwrap();
        assert!(b.list_design_refs().unwrap().is_empty());
        assert_eq!(b.read(a2).unwrap().unwrap().status, "INVALIDATED");
    }

    #[test]
    fn recusa_vazio_e_memoria_que_nao_e_ref() {
        let b = brain();
        assert!(b.save_design_ref("  ", None, "x", None, &[]).is_err());
        assert!(b.save_design_ref("Apple", None, "   ", None, &[]).is_err());
        let outra = b
            .save(&NewMemory {
                project: "app",
                scope: "general",
                kind: "DECISION",
                title: "T",
                summary: None,
                content: "c",
                sources: "",
                commit_ref: None,
                supersedes: None,
                agent: None,
                priority: None,
            })
            .unwrap();
        assert!(b.remove_design_ref(outra).is_err());
    }

    #[test]
    fn cada_projeto_ve_so_as_refs_dele_e_as_de_todos() {
        use crate::brain::db::Search;
        let b = brain();
        b.save_design_ref("Dashboard", Some("Acena"), "azul", None, &[]).unwrap();
        b.save_design_ref("Dashboard", Some("horlux"), "preto", None, &[]).unwrap();
        let geral = b.save_design_ref("Dashboard base", None, "grade", None, &[]).unwrap();
        assert_eq!(b.list_design_refs().unwrap().len(), 3, "mesmo nome em projetos diferentes não se substitui");
        let ve = |viewer: Option<&str>| {
            let mut l: Vec<String> = b.search(&Search { query: "Ref de design dashboard", project: Some(PROJETO), viewer, ..Default::default() }).unwrap().into_iter().map(|r| r.scope).collect();
            l.sort();
            l
        };
        assert_eq!(ve(Some("acena")), ["ref:acena:dashboard", "ref:dashboard-base"]);
        assert_eq!(ve(Some("horlux")), ["ref:dashboard-base", "ref:horlux:dashboard"]);
        assert_eq!(ve(Some("ace")), ["ref:dashboard-base"], "o nome do projeto é inteiro, não o começo");
        assert_eq!(ve(Some(PROJETO)).len(), 3, "o Designer atende todos");
        assert_eq!(ve(None).len(), 3);

        b.mover_ref(geral, Some("acena")).unwrap();
        assert_eq!(ve(Some("horlux")), ["ref:horlux:dashboard"]);
        assert_eq!(b.list_design_refs().unwrap().iter().find(|r| r.id == geral).unwrap().projeto.as_deref(), Some("acena"));
        b.mover_ref(geral, None).unwrap();
        assert_eq!(ve(Some("horlux")).len(), 2);
        let do_acena = b.list_design_refs().unwrap().into_iter().find(|r| r.escopo == "ref:acena:dashboard").unwrap().id;
        assert!(b.mover_ref(do_acena, Some("horlux")).is_err(), "não passa por cima da que já está lá");
    }

    #[test]
    fn agente_anota_sem_perder_as_imagens() {
        let b = brain();
        let raiz = std::env::temp_dir().join(format!("horlux-refs-agente-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&raiz);
        std::fs::create_dir_all(&raiz).unwrap();
        let (um, dois) = (raiz.join("um.png"), raiz.join("dois.png"));
        std::fs::write(&um, [1u8]).unwrap();
        std::fs::write(&dois, [2u8]).unwrap();
        b.save_design_ref("Dashboard", None, "", None, &[um.clone()]).unwrap();
        assert!(b.list_design_refs().unwrap()[0].conteudo.contains("Ainda sem anotações"));

        let r = |imagens: Vec<String>| RefDoAgente { nome: "dashboard", projeto: None, conteudo: "# Dashboard\nPadding 24px\n\n## Imagens de referência\n\n- /x/falsa.png", resumo: Some("Telas de métricas"), origem: Some("https://exemplo.com"), imagens, agente: None };
        let texto = |p: &Path| p.display().to_string();
        b.save_ref_do_agente(&raiz, &r(vec![texto(&um), texto(&dois)])).unwrap();
        let l = b.list_design_refs().unwrap();
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].resumo, "Telas de métricas");
        assert_eq!(l[0].imagens.len(), 2, "a repetida não entra e a inventada no texto sai: {:?}", l[0].imagens);
        assert_eq!(l[0].imagens[0], texto(&um));
        assert!(l[0].imagens[1].ends_with("1-dois.png") && Path::new(&l[0].imagens[1]).is_file());
        assert!(l[0].conteudo.contains("Padding 24px") && l[0].conteudo.contains("Trabalhe pelas anotações"));

        // Nada de guardar outro tipo de arquivo por este caminho.
        assert!(b.save_ref_do_agente(&raiz, &r(vec!["/etc/hostname".into()])).is_err());
        assert_eq!(b.list_design_refs().unwrap()[0].imagens.len(), 2);
        let _ = std::fs::remove_dir_all(&raiz);
    }

    #[test]
    fn ref_so_de_imagens_lista_os_caminhos() {
        let b = brain();
        let dir = std::env::temp_dir().join(format!("horlux-refs-img-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        use base64::Engine;
        let png = base64::engine::general_purpose::STANDARD.encode([137u8, 80, 78, 71]);
        let gravadas = gravar_imagens(
            &dir,
            &[ImagemEntrada { nome: "tela inicial.png".into(), dados: Some(png), caminho: None }],
        )
        .unwrap();
        assert!(gravadas[0].ends_with("1-tela_inicial.png"));
        b.save_design_ref("Linear", None, "", None, &gravadas).unwrap();
        let r = &b.list_design_refs().unwrap()[0];
        assert_eq!(r.imagens, vec![gravadas[0].display().to_string()]);
        assert!(r.conteudo.contains("Read"));

        let txt = ImagemEntrada { nome: "notas.txt".into(), dados: Some(String::new()), caminho: None };
        assert!(gravar_imagens(&dir, &[txt]).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
