//! Aprovação do usuário para o que o agente quer fazer além de ler.
//!
//! O Claude Code, rodando sem terminal, pergunta antes de cada ferramenta que
//! não está liberada chamando uma ferramenta MCP combinada
//! (`--permission-prompt-tool`). Aqui essa ferramenta é o próprio Horlux em
//! modo `aprovacao` (ver `cliente`), que repassa o pedido por uma porta local
//! ao app (`servidor`). O app mostra o pedido na conversa e devolve a decisão.
//!
//! A porta só escuta em 127.0.0.1 e exige um token aleatório, que o app entrega
//! apenas ao processo que ele mesmo inicia. Sem resposta em 10 minutos, ou se o
//! agente parar, o pedido é negado.

use std::collections::HashMap;
use std::io::{BufRead, Write};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{oneshot, Mutex, OnceCell};

use super::{curto, relativo, AgentesState, Canal};

const ESPERA_MAX: Duration = Duration::from_secs(600);
const MAX_PEDIDO: u64 = 1024 * 1024;
/// Nome do servidor MCP que o Claude Code enxerga (`mcp__aprovacao__aprovar`).
pub const SERVIDOR: &str = "aprovacao";
pub const FERRAMENTA: &str = "mcp__aprovacao__aprovar";
/// Decidir se uma tarefa está pronta é da pessoa: o modo automático não vale aqui,
/// senão o agente aprovaria o próprio trabalho.
pub const SO_PESSOA: &str = "mcp__horlux__work_approve";

/// Desfazer uma tarefa mexe em vários arquivos de uma vez: também é só da pessoa.
const DESFAZER: &str = "mcp__horlux__team_undo";

#[derive(Default)]
pub struct Aprovacoes {
    /// Modo automático: libera tudo sem perguntar (menos a própria ferramenta de aprovação).
    auto: std::sync::atomic::AtomicBool,
    servidor: OnceCell<(u16, String)>,
    pendentes: Mutex<HashMap<String, Pendente>>,
}

struct Pendente {
    pet_id: String,
    tx: oneshot::Sender<bool>,
}

/// O que o agente quer fazer, como a interface mostra (evento `pet:aprovacao`).
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PedidoAprovacao {
    pub id: String,
    pub pet_id: String,
    /// Num time, quem pede.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub autor: Option<String>,
    pub ferramenta: String,
    /// Frase curta: "Rodar um comando", "Editar src/a.rs"...
    pub resumo: String,
    /// O comando, o conteúdo ou a troca, para o usuário conferir.
    pub detalhe: Option<String>,
    /// O modo automático não responde este.
    pub so_pessoa: bool,
}

/// O modo automático não vale para decidir uma tarefa nem para o agente de dados, que fala com um
/// banco de verdade.
fn so_pessoa(ferramenta: &str, autor: Option<&str>) -> bool {
    ferramenta == SO_PESSOA || ferramenta == DESFAZER || (ferramenta == "Bash" && autor.is_some_and(|a| a.ends_with("--dados")))
}

#[derive(Deserialize)]
struct Pedido {
    token: String,
    pet: String,
    #[serde(default)]
    autor: String,
    #[serde(default)]
    pasta: String,
    #[serde(default)]
    tool_name: String,
    /// Em vez de uma permissão, uma pergunta ao Leitor (`leitura::receber`).
    #[serde(default)]
    pergunta: Option<String>,
    /// Com a pergunta: as páginas em que o Leitor procura. Sem elas, ele lê o código.
    #[serde(default)]
    urls: Vec<String>,
    /// Com a pergunta: as buscas que o Leitor faz na web.
    #[serde(default)]
    buscas: Vec<String>,
    #[serde(default)]
    input: Value,
}

// ---------------------------------------------------------------------
// Texto do pedido e resposta ao Claude Code (puro, testável)
// ---------------------------------------------------------------------

fn cabeca(s: &str, max: usize) -> String {
    if s.chars().count() > max {
        format!("{}…", s.chars().take(max).collect::<String>())
    } else {
        s.to_string()
    }
}

/// Título e detalhe do pedido, em português.
pub fn descrever_pedido(ferramenta: &str, entrada: &Value, pasta: &str) -> (String, Option<String>) {
    let campo = |k: &str| entrada[k].as_str().unwrap_or("");
    let arquivo = relativo(campo("file_path"), pasta);
    match ferramenta {
        "Bash" => {
            let mut d = cabeca(campo("command"), 2000);
            if let Some(c) = crate::brain::ferramentas::codigo_do_comando(campo("command")) {
                d.push_str(&format!("\n\n{}", cabeca(&c, 20_000)));
            }
            ("Rodar um comando".into(), Some(d))
        }
        "Write" => (format!("Escrever em {arquivo}"), Some(cabeca(campo("content"), 1200))),
        "Edit" => (
            format!("Editar {arquivo}"),
            Some(format!("- {}\n+ {}", cabeca(campo("old_string"), 600), cabeca(campo("new_string"), 600))),
        ),
        "MultiEdit" | "NotebookEdit" => (format!("Editar {arquivo}"), None),
        "WebFetch" => (format!("Abrir {}", curto(campo("url"), 80)), None),
        "WebSearch" => (format!("Pesquisar na web: {}", curto(campo("query"), 80)), None),
        "mcp__horlux__evidence_save" => {
            let itens = entrada["items"].as_array().map_or(&[][..], Vec::as_slice);
            // O link inteiro: é ele que sai deste PC.
            let l: String = itens.iter().map(|i| format!("{}\n  {}\n", i["url"].as_str().unwrap_or("?"), curto(i["claim"].as_str().unwrap_or(""), 160))).collect();
            (format!("Abrir as páginas e conferir {} provas", itens.len()), Some(cabeca(&l, 6000)).filter(|l| !l.is_empty()))
        }
        "mcp__horlux__web_read" => {
            let urls: Vec<&str> = entrada["urls"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
            (format!("Abrir {} páginas para o Leitor", urls.len()), Some(cabeca(&format!("Procura: {}\n\n{}", curto(campo("question"), 400), urls.join("\n")), 6000)))
        }
        "mcp__horlux__ref_save" => {
            let imagens: String = entrada["images"].as_array().into_iter().flatten().filter_map(Value::as_str).map(|i| format!("Imagem: {i}\n")).collect();
            (format!("Guardar a referência {}", curto(campo("name"), 60)), Some(format!("Para: {}\n{imagens}{}", entrada["project"].as_str().unwrap_or("o projeto deste agente"), cabeca(campo("content"), 1200))))
        }
        "Task" | "Agent" => ("Chamar um subagente".into(), Some(cabeca(campo("prompt"), 600))),
        outro => (format!("Usar {outro}"), Some(cabeca(&entrada.to_string(), 600))),
    }
}

/// O que a pessoa vê ao decidir uma tarefa vem do banco, não do que o agente diz dela.
fn descrever_decisao(entrada: &Value) -> (String, Option<String>) {
    let verbo = match entrada["decision"].as_str() {
        Some("approve") => "Aprovar como pronta",
        Some("reject") => "Devolver",
        Some("cancel") => "Cancelar",
        _ => "Decidir",
    };
    let tarefa = entrada["id"].as_i64().and_then(|id| crate::brain::Brain::open_default().ok()?.work_item(id).ok());
    let Some(w) = tarefa else { return (format!("{verbo}: tarefa não encontrada"), None) };
    let nota = entrada["note"].as_str().map(|n| format!("\nMotivo: {n}")).unwrap_or_default();
    let (resumo, detalhe) = descrever_tarefa(verbo, &w, &nota);
    (resumo, Some(detalhe))
}

/// Os arquivos vêm do git, não do agente.
fn descrever_desfazer(entrada: &Value, pasta: &str) -> (String, Option<String>) {
    let id = entrada["id"].as_i64().unwrap_or(0);
    let titulo = crate::brain::Brain::open_default().ok().and_then(|b| b.work_item(id).ok()).map(|w| curto(&w.title, 80)).unwrap_or_default();
    let detalhe = match super::pontos::o_que_volta(std::path::Path::new(pasta), id) {
        Ok(l) => format!("Voltam ao que eram antes da tarefa:\n{}", l.join("\n")),
        Err(e) => e,
    };
    (format!("Desfazer a T{id} {titulo}"), Some(cabeca(&detalhe, 2000)))
}

pub fn descrever_tarefa(verbo: &str, w: &crate::brain::trabalho::WorkItem, nota: &str) -> (String, String) {
    let corpo = if w.progress.is_empty() { format!("O que fazer: {}", w.description) } else { format!("Andamento: {}", w.progress) };
    (
        format!("{verbo}: T{} {}", w.id, curto(&w.title, 80)),
        cabeca(&format!("Situação: {}\nPronta quando:\n{}\n{corpo}{nota}", w.status, w.acceptance), 1500),
    )
}

/// A resposta que o Claude Code espera da ferramenta de aprovação.
pub fn decisao(permitir: bool, entrada: &Value) -> Value {
    if permitir {
        json!({ "behavior": "allow", "updatedInput": entrada })
    } else {
        json!({ "behavior": "deny", "message": "O usuário negou este pedido no Horlux." })
    }
}

fn token_aleatorio() -> Result<String, String> {
    let mut b = [0u8; 24];
    getrandom::fill(&mut b).map_err(|e| format!("Sem fonte de aleatoriedade: {e}"))?;
    Ok(b.iter().map(|x| format!("{x:02x}")).collect())
}

// ---------------------------------------------------------------------
// Lado do app: porta local que recebe os pedidos
// ---------------------------------------------------------------------

/// Sobe a porta local na primeira vez e devolve (porta, token).
pub async fn garantir(app: &AppHandle) -> Result<(u16, String), String> {
    let estado = app.state::<AgentesState>();
    let (porta, token) = estado
        .aprovacoes
        .servidor
        .get_or_try_init(|| async {
            let ouvinte = TcpListener::bind(("127.0.0.1", 0)).await.map_err(|e| e.to_string())?;
            let porta = ouvinte.local_addr().map_err(|e| e.to_string())?.port();
            let token = token_aleatorio()?;
            let (app2, token2) = (app.clone(), token.clone());
            tauri::async_runtime::spawn(async move {
                loop {
                    let Ok((conexao, _)) = ouvinte.accept().await else { continue };
                    let (a, t) = (app2.clone(), token2.clone());
                    tauri::async_runtime::spawn(async move {
                        let _ = atender(a, conexao, t).await;
                    });
                }
            });
            Ok::<_, String>((porta, token))
        })
        .await?;
    Ok((*porta, token.clone()))
}

static PROXIMO: AtomicU64 = AtomicU64::new(1);

async fn atender(app: AppHandle, conexao: TcpStream, token: String) -> Result<(), String> {
    let (leitura, mut escrita) = conexao.into_split();
    let mut linhas = BufReader::new(leitura.take(MAX_PEDIDO)).lines();
    let linha = linhas.next_line().await.map_err(|e| e.to_string())?.ok_or("conexão vazia")?;
    let pedido: Pedido = serde_json::from_str(&linha).map_err(|e| e.to_string())?;
    if pedido.token != token {
        return Err("token inválido".into());
    }

    if let Some(p) = pedido.pergunta {
        let r = super::time::leitura::receber(&app, &pedido.pet, &pedido.autor, super::time::leitura::Material { urls: pedido.urls, buscas: pedido.buscas }, p).await;
        return escrita.write_all(format!("{}\n", json!({ "resposta": r })).as_bytes()).await.map_err(|e| e.to_string());
    }

    let estado = app.state::<AgentesState>();
    let ativo = estado.ativos.lock().await.contains_key(&pedido.pet);
    // Só quem está respondendo agora pode pedir, e a própria ferramenta de aprovação não.
    let permitido_perguntar = ativo && !pedido.tool_name.starts_with(&format!("mcp__{SERVIDOR}__"));

    let autor = Some(pedido.autor.as_str()).filter(|a| !a.is_empty());
    // O Mercado abre páginas pelo Leitor. Sem a trava, a instrução vira só conselho.
    if ativo && ["WebFetch", "WebSearch"].contains(&pedido.tool_name.as_str()) && autor.and_then(|a| a.rsplit_once("--")).is_some_and(|(_, p)| super::time::leitura::manda_paginas(p)) {
        let url = pedido.input["url"].as_str().unwrap_or("");
        if pedido.tool_name == "WebSearch" {
            let r = if estado.leituras.busca_liberada(&pedido.pet, &pedido.autor) {
                decisao(true, &pedido.input)
            } else {
                json!({ "behavior": "deny", "message": "Quem busca é o Leitor: mande com web_find, junto com as outras buscas que você quer fazer. O WebSearch só é liberado se ele não conseguir." })
            };
            return escrita.write_all(format!("{r}\n").as_bytes()).await.map_err(|e| e.to_string());
        }
        if !estado.leituras.liberada(url) {
            let nao = json!({ "behavior": "deny", "message": "Mande esta página ao Leitor com web_read, junto com as outras que você quer abrir. O WebFetch só é liberado para a página que ele não conseguir ler." });
            return escrita.write_all(format!("{nao}\n").as_bytes()).await.map_err(|e| e.to_string());
        }
    }
    let resposta = if !permitido_perguntar {
        false
    } else if estado.aprovacoes.auto.load(Ordering::Relaxed) && !so_pessoa(&pedido.tool_name, autor) {
        true
    } else {
        let (resumo, detalhe) = if pedido.tool_name == SO_PESSOA {
            descrever_decisao(&pedido.input)
        } else if pedido.tool_name == DESFAZER {
            let (entrada, pasta) = (pedido.input.clone(), pedido.pasta.clone());
            tauri::async_runtime::spawn_blocking(move || descrever_desfazer(&entrada, &pasta)).await.map_err(|e| e.to_string())?
        } else {
            descrever_pedido(&pedido.tool_name, &pedido.input, &pedido.pasta)
        };
        let canal = Canal { tela: &pedido.pet, agente: &pedido.pet, autor, saida_base: 0, mudo: false };
        let cai = async {
            tokio::select! {
                _ = tokio::time::sleep(ESPERA_MAX) => {}
                // O Claude Code encerrou (Parar, erro): a conexão fecha e o pedido cai.
                _ = linhas.next_line() => {}
            }
        };
        perguntar(&app, &canal, &pedido.tool_name, resumo, detalhe, cai).await
    };

    let corpo = decisao(resposta, &pedido.input).to_string();
    escrita.write_all(format!("{corpo}\n").as_bytes()).await.map_err(|e| e.to_string())
}

/// Mostra o pedido na conversa e espera a pessoa. `cai`: quando desistir, o que conta como não.
pub async fn perguntar(
    app: &AppHandle,
    canal: &Canal<'_>,
    ferramenta: &str,
    resumo: String,
    detalhe: Option<String>,
    cai: impl std::future::Future<Output = ()>,
) -> bool {
    let estado = app.state::<AgentesState>();
    let id = format!("ap-{}", PROXIMO.fetch_add(1, Ordering::Relaxed));
    let (tx, rx) = oneshot::channel();
    estado.aprovacoes.pendentes.lock().await.insert(id.clone(), Pendente { pet_id: canal.tela.into(), tx });
    let _ = app.emit(
        "pet:aprovacao",
        PedidoAprovacao {
            id: id.clone(),
            pet_id: canal.tela.into(),
            autor: canal.autor.map(Into::into),
            ferramenta: ferramenta.into(),
            resumo,
            detalhe,
            so_pessoa: so_pessoa(ferramenta, canal.autor),
        },
    );
    let escolha = tokio::select! {
        r = rx => r.unwrap_or(false),
        _ = cai => false,
    };
    estado.aprovacoes.pendentes.lock().await.remove(&id);
    escolha
}

/// Nega os pedidos que ainda esperam resposta deste agente (parou ou terminou).
pub async fn cancelar_do_pet(app: &AppHandle, pet_id: &str) {
    let estado = app.state::<AgentesState>();
    let mut pendentes = estado.aprovacoes.pendentes.lock().await;
    pendentes.retain(|_, p| p.pet_id != pet_id); // soltar o `tx` faz o pedido virar "negado"
}

/// Liga ou desliga o modo automático (vale para todos os agentes).
#[tauri::command]
pub fn aprovacao_modo_auto(state: State<'_, AgentesState>, ligado: bool) {
    state.aprovacoes.auto.store(ligado, Ordering::Relaxed);
}

#[tauri::command]
pub async fn aprovacao_responder(state: State<'_, AgentesState>, id: String, permitir: bool) -> Result<(), String> {
    let pendente = state.aprovacoes.pendentes.lock().await.remove(&id).ok_or("Este pedido já foi resolvido")?;
    let _ = pendente.tx.send(permitir);
    Ok(())
}

// ---------------------------------------------------------------------
// Lado do Claude Code: `horlux aprovacao`, um servidor MCP mínimo (stdio)
// ---------------------------------------------------------------------

/// As ferramentas `code_ask`, `web_find` e `web_read`: levam a pergunta ao app, que chama o Leitor.
pub fn perguntar_ao_leitor(pergunta: &str, urls: &[&str], buscas: &[&str]) -> Result<String, String> {
    let sem_app = || "O Leitor não está disponível. Siga sem ele.".to_string();
    let var = |n: &str| std::env::var(n).map_err(|_| sem_app());
    let mut conexao = std::net::TcpStream::connect(var("HORLUX_APROVACAO_ENDERECO")?).map_err(|_| sem_app())?;
    let pedido = json!({ "token": var("HORLUX_APROVACAO_TOKEN")?, "pet": var("HORLUX_PET")?, "autor": var("HORLUX_AUTOR")?, "pergunta": pergunta, "urls": urls, "buscas": buscas });
    writeln!(conexao, "{pedido}").map_err(|_| sem_app())?;
    let mut linha = String::new();
    std::io::BufReader::new(conexao).read_line(&mut linha).map_err(|_| sem_app())?;
    let r: Value = serde_json::from_str(&linha).map_err(|_| sem_app())?;
    r["resposta"].as_str().map(Into::into).ok_or_else(sem_app)
}

/// Pergunta ao app e devolve o texto da decisão. Sem app ouvindo, nega.
fn perguntar_ao_app(args: &Value) -> String {
    let negar = || decisao(false, &Value::Null).to_string();
    let (Ok(endereco), Ok(token), Ok(pet), Ok(pasta)) = (
        std::env::var("HORLUX_APROVACAO_ENDERECO"),
        std::env::var("HORLUX_APROVACAO_TOKEN"),
        std::env::var("HORLUX_PET"),
        std::env::var("HORLUX_PASTA"),
    ) else {
        return negar();
    };
    let Ok(mut conexao) = std::net::TcpStream::connect(&endereco) else { return negar() };
    let pedido = json!({
        "token": token, "pet": pet, "pasta": pasta, "autor": std::env::var("HORLUX_AUTOR").unwrap_or_default(),
        "tool_name": args["tool_name"], "input": args["input"],
    });
    if writeln!(conexao, "{pedido}").is_err() {
        return negar();
    }
    let mut resposta = String::new();
    match std::io::BufReader::new(conexao).read_line(&mut resposta) {
        Ok(n) if n > 0 => resposta.trim().to_string(),
        _ => negar(),
    }
}

fn tratar(msg: &Value) -> Option<Value> {
    let id = msg.get("id")?.clone();
    let params = msg.get("params").cloned().unwrap_or(Value::Null);
    let resultado = match msg.get("method").and_then(Value::as_str).unwrap_or("") {
        "initialize" => json!({
            "protocolVersion": params.get("protocolVersion").and_then(Value::as_str).unwrap_or("2025-06-18"),
            "capabilities": { "tools": {} },
            "serverInfo": { "name": "horlux-aprovacao", "version": env!("CARGO_PKG_VERSION") },
        }),
        "tools/list" => json!({ "tools": [{
            "name": "aprovar",
            "description": "Uso interno do Horlux: pergunta ao usuário se uma ferramenta pode rodar. Não chame.",
            "inputSchema": { "type": "object", "properties": {
                "tool_name": { "type": "string" }, "input": { "type": "object" }, "tool_use_id": { "type": "string" }
            }, "required": ["tool_name", "input"] },
        }] }),
        "tools/call" => json!({ "content": [{ "type": "text", "text": perguntar_ao_app(&params["arguments"]) }] }),
        "ping" => json!({}),
        _ => return Some(json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32601, "message": "método desconhecido" } })),
    };
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": resultado }))
}

/// `horlux aprovacao`: fala MCP por stdin/stdout com o Claude Code.
pub fn cliente() {
    let mut saida = std::io::stdout().lock();
    for linha in std::io::stdin().lock().lines() {
        let Ok(linha) = linha else { break };
        let Ok(msg) = serde_json::from_str::<Value>(&linha) else { continue };
        if let Some(r) = tratar(&msg) {
            if writeln!(saida, "{r}").and_then(|_| saida.flush()).is_err() {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn permitir_devolve_a_entrada_original_e_negar_traz_mensagem() {
        let entrada = json!({ "command": "ls" });
        assert_eq!(decisao(true, &entrada), json!({ "behavior": "allow", "updatedInput": { "command": "ls" } }));
        let n = decisao(false, &entrada);
        assert_eq!(n["behavior"], "deny");
        assert!(n["message"].as_str().unwrap().contains("negou"));
    }

    #[test]
    fn descreve_comando_arquivo_e_edicao() {
        let (t, d) = descrever_pedido("Bash", &json!({ "command": "rm -rf x" }), "/p");
        assert_eq!((t.as_str(), d.as_deref()), ("Rodar um comando", Some("rm -rf x")));
        let (t, _) = descrever_pedido("Write", &json!({ "file_path": "/p/src/a.rs", "content": "x" }), "/p");
        assert_eq!(t, "Escrever em src/a.rs");
        let (t, d) = descrever_pedido("Edit", &json!({ "file_path": "/p/a", "old_string": "um", "new_string": "dois" }), "/p");
        assert_eq!((t.as_str(), d.as_deref()), ("Editar a", Some("- um\n+ dois")));
        let (t, _) = descrever_pedido("Coisa", &json!({}), "/p");
        assert_eq!(t, "Usar Coisa");
    }

    #[test]
    fn detalhe_longo_e_cortado() {
        let (_, d) = descrever_pedido("Bash", &json!({ "command": "a".repeat(5000) }), "/p");
        assert!(d.unwrap().chars().count() <= 2001);
    }

    #[test]
    fn token_tem_48_hex_e_muda() {
        let (a, b) = (token_aleatorio().unwrap(), token_aleatorio().unwrap());
        assert_eq!(a.len(), 48);
        assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(a, b);
    }

    #[test]
    fn servidor_mcp_lista_a_ferramenta_e_ignora_notificacoes() {
        let r = tratar(&json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" })).unwrap();
        assert_eq!(r["result"]["tools"][0]["name"], "aprovar");
        assert!(tratar(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).is_none());
    }

    #[test]
    fn sem_o_app_ouvindo_a_resposta_e_negar() {
        // Sem as variáveis de ambiente o cliente não tem a quem perguntar.
        let r: Value = serde_json::from_str(&perguntar_ao_app(&json!({ "tool_name": "Bash", "input": {} }))).unwrap();
        assert_eq!(r["behavior"], "deny");
    }
}
