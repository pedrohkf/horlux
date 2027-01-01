//! Conversa com agentes de IA de código. Hoje só o Claude Code: roda
//! `claude -p` como processo filho (o prompt entra pelo stdin) e lê a saída
//! em `stream-json`, traduzindo cada linha em poucos eventos simples para a
//! interface (`pet:evento`).
//!
//! Segurança: o agente só lê o projeto e consulta o cérebro sem perguntar.
//! Qualquer outra coisa (escrever, editar, rodar comandos) vira um pedido de
//! aprovação na conversa (`aprovacao`), e sem resposta é negada.
//!
//! Cada mensagem enviada é uma "tarefa" no cérebro: o app guarda o commit de
//! antes e o de depois, e os testes e builds que o agente rodou viram
//! verificações ligadas a ela (`observador`). Falha ao gravar nunca atrapalha a conversa.

pub mod aprovacao;
pub mod atividade;
pub mod cerebro;
pub mod historico;
pub mod observador;
pub mod pontos;
pub mod porteiro;
pub mod prova;
pub mod time;
#[cfg(test)]
mod time_real;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;
use tokio::sync::{oneshot, Mutex};

use crate::brain::metricas::{custo, Atividade};
use crate::brain::time::Consumo;

/// Só o que não altera nada: ler o projeto e consultar o cérebro.
/// Regras que o app dá a todo agente. Curtas de propósito: vão em toda sessão.
const INSTRUCOES_HARNESS: &str = "Cérebro do app (ferramentas mcp__horlux__*): antes de pesquisar algo, use search; depois de usar uma memória, use feedback. Ao terminar uma tarefa que mudou código ou tomou decisões, chame finish_task uma vez, com o resumo, os testes que você rodou (o comando exato) e as afirmações que valem lembrar. O app confere o relatório com o que ele observou: teste que ele não viu rodar não conta. Trabalho de mais de uma mensagem: assuma a tarefa com work_update (claim) antes de começar, grave progress e next_step antes de parar, e entregue com submit. Pendência vira tarefa em work_update, não memória.";

const FERRAMENTAS_LIBERADAS: &str = "Read Grep Glob mcp__horlux__search mcp__horlux__read mcp__horlux__feedback mcp__horlux__work mcp__horlux__work_update";
/// Num time o app cuida das tarefas: cada papel leva só o que usa.
const LIBERADAS_ORQUESTRADOR: &str = "Read Grep Glob mcp__horlux__search mcp__horlux__read mcp__horlux__feedback mcp__horlux__work mcp__horlux__team_plan mcp__horlux__doc_read mcp__horlux__code_ask";
const LIBERADAS_SOLO: &str = "Read Grep Glob WebSearch Skill mcp__horlux__search mcp__horlux__read mcp__horlux__feedback mcp__horlux__tool_save mcp__horlux__doc_read mcp__horlux__doc_write mcp__horlux__code_ask";
const LIBERADAS_EXECUTOR: &str = "Read Grep Glob mcp__horlux__search mcp__horlux__read mcp__horlux__feedback mcp__horlux__doc_read mcp__horlux__code_ask";
/// No terminal do Analista: pergunta, lê o projeto e grava o plano.
const LIBERADAS_ENTREVISTADOR: &str = "Read Grep Glob mcp__horlux__search mcp__horlux__read mcp__horlux__feedback mcp__horlux__doc_read mcp__horlux__doc_write mcp__horlux__code_ask";
const LIBERADAS_LEITOR: &str = "Read Grep Glob mcp__horlux__search mcp__horlux__read mcp__horlux__doc_read";
/// Só rascunho: regra vale depois do sim da pessoa.
const LIBERADAS_PAPELADA: &str = "mcp__horlux__raw_read mcp__horlux__doc_read mcp__horlux__rules_save mcp__horlux__facts_save";
/// Abrir uma página ainda pergunta: o endereço pode levar dados para fora.
const LIBERADAS_CONSULTOR: &str = "Read Grep Glob WebSearch mcp__horlux__search mcp__horlux__read mcp__horlux__feedback mcp__horlux__doc_read mcp__horlux__doc_write mcp__horlux__code_ask";
/// Conferir provas abre páginas da web, então pede permissão, como o WebFetch. Buscar é com o Leitor: o
/// WebSearch passa por `aprovacao`, que só o libera se ele falhar.
const LIBERADAS_MERCADO: &str = "Read Grep Glob Skill mcp__horlux__search mcp__horlux__read mcp__horlux__feedback mcp__horlux__doc_read mcp__horlux__doc_write mcp__horlux__code_ask mcp__horlux__web_find";
const LIBERADAS_DESIGNER: &str = "Read Grep Glob Skill mcp__horlux__search mcp__horlux__read mcp__horlux__feedback mcp__horlux__doc_read mcp__horlux__doc_write mcp__horlux__code_ask mcp__horlux__web_find";
const MAX_TEXTO: usize = 100_000;
const MAX_ANEXOS: usize = 10;
const MAX_ANEXO_BYTES: usize = 10 * 1024 * 1024;

#[derive(Default)]
pub struct AgentesState {
    /// Um sinal de parada por pet que está respondendo agora.
    ativos: Mutex<HashMap<String, oneshot::Sender<()>>>,
    /// Pedidos de aprovação esperando o usuário.
    aprovacoes: aprovacao::Aprovacoes,
    /// As perguntas ao Leitor.
    leituras: time::leitura::Leituras,
}

/// Quem está rodando, e portanto quais ferramentas e regras recebe.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Papel {
    /// Agente comum, que conversa direto com a pessoa.
    Sozinho,
    Orquestrador,
    /// Um agente no lugar do time: a entrega inteira numa conversa.
    Solo,
    Executor,
    /// PO e TL: leem, pesquisam e entregam um parecer.
    Consultor,
    /// Como o Consultor, com a skill de pesquisa e o caderno de provas.
    Mercado,
    /// Como o Consultor, com skills. Guardar uma ref pede permissão.
    Designer,
    /// QA: roda e lê, não escreve.
    Conferente,
    /// Dados: consulta o banco, só leitura.
    Dados,
    /// Analista e Leitor: só a papelada do cérebro. Sem ferramenta do Claude Code, a partida custa um terço.
    Papelada,
    /// Acha onde o pedido acontece, antes de um agente caro começar. Só lê.
    LeitorDeCodigo,
    /// O Leitor respondendo a um colega: só o código, porque quem pergunta pode não ter acesso aos documentos.
    LeitorDePergunta,
    /// O Leitor com o texto de páginas da web, que o app baixou. Sem ferramenta nenhuma: página de estranho não manda em nada.
    LeitorDePaginas,
    /// O Leitor buscando na web para o Mercado: só a busca.
    LeitorDeBuscas,
    /// O Analista no terminal dele: entrevista a pessoa e grava o plano.
    Entrevistador,
    /// O QA no terminal dele: responde à pessoa, sem o formato do veredito.
    Revisor,
}

/// De onde vêm os eventos e em que conversa aparecem.
#[derive(Clone, Copy)]
pub struct Canal<'a> {
    /// Id da conversa na interface.
    pub tela: &'a str,
    /// Id nos registros do cérebro.
    pub agente: &'a str,
    /// Num time, quem fala.
    pub autor: Option<&'a str>,
    /// Tokens de saída já gastos nesta mensagem por quem veio antes.
    pub saida_base: u64,
    /// O texto não vai para a conversa: ela sincroniza, e ali pode haver palavra do cliente.
    pub mudo: bool,
}

impl Canal<'_> {
    /// Quem fala é o dono da conversa: o terminal de uma função.
    fn terminal(&self) -> bool {
        self.autor == Some(self.tela)
    }

    /// O nome do que é só desta execução no disco. O mesmo membro pode trabalhar no time e em terminais ao mesmo tempo.
    fn pasta(&self) -> String {
        if self.tela.contains("--") { format!("{}--em--{}", self.tela, self.agente) } else { self.agente.to_string() }
    }
}

/// O sinal de Parar, que pode ser consultado mais de uma vez.
pub struct Parada {
    rx: oneshot::Receiver<()>,
    parou: bool,
}

impl Parada {
    pub fn nova(rx: oneshot::Receiver<()>) -> Self {
        Self { rx, parou: false }
    }

    pub async fn esperar(&mut self) {
        if !self.parou {
            let _ = (&mut self.rx).await;
            self.parou = true;
        }
    }

    pub fn parou(&mut self) -> bool {
        self.parou |= !matches!(self.rx.try_recv(), Err(oneshot::error::TryRecvError::Empty));
        self.parou
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(tag = "tipo", rename_all = "kebab-case", rename_all_fields = "camelCase")]
pub enum Evento {
    /// Pedaço de texto da resposta, em streaming.
    Texto { texto: String },
    /// O pet usou uma ferramenta (leu um arquivo, rodou um comando...).
    /// `chave` liga a atividade ao que ela devolveu (`Saida`).
    Atividade { texto: String, chave: Option<String> },
    /// O que a ferramenta devolveu: a saída do comando ou as linhas trocadas. Só vai para a tela.
    Saida { chave: String, texto: String },
    /// Tokens de saída gastos até agora neste turno (soma de todas as mensagens).
    Uso { saida: u64 },
    /// Tamanho atual do contexto da sessão (o que a próxima chamada vai reler).
    /// `janela` é o limite do modelo; só se sabe quando o turno termina.
    Contexto { usados: u64, janela: Option<u64> },
    /// Uso dos limites do plano (janelas de 5 horas e de 7 dias). É da conta, não do agente.
    Limites { cinco_horas: Option<Janela>, sete_dias: Option<Janela> },
    /// A resposta terminou. `erro` vem preenchido se o Claude Code falhou.
    Fim { sessao: Option<String>, erro: Option<String>, bloqueios: Vec<String> },
    /// Falha antes de haver resposta (não achou o `claude`, não iniciou...).
    Erro { mensagem: String },
}

/// Uma janela de limite do plano.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Janela {
    /// Fração usada, de 0 a 1.
    pub uso: f64,
    /// Quando a janela zera, em segundos desde 1970.
    pub reinicia_em: u64,
}

fn janela(v: &Value) -> Option<Janela> {
    Some(Janela { uso: v["utilization"].as_f64()?.clamp(0.0, 1.0), reinicia_em: v["resetsAt"].as_u64()? })
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct Envelope<'a> {
    pet_id: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    autor: Option<&'a str>,
    #[serde(flatten)]
    evento: &'a Evento,
}

fn emitir(app: &AppHandle, canal: &Canal, evento: &Evento) {
    if canal.mudo && matches!(evento, Evento::Texto { .. } | Evento::Saida { .. }) {
        return;
    }
    let _ = app.emit("pet:evento", Envelope { pet_id: canal.tela, autor: canal.autor, evento });
}

// ---------------------------------------------------------------------
// Tradução da saída do Claude Code
// ---------------------------------------------------------------------

fn curto(s: &str, max: usize) -> String {
    let s = s.trim().replace('\n', " ");
    if s.chars().count() > max {
        format!("{}…", s.chars().take(max).collect::<String>())
    } else {
        s
    }
}

/// Caminho relativo à pasta do projeto, quando está dentro dela.
fn relativo(p: &str, pasta: &str) -> String {
    p.strip_prefix(pasta).map(|r| r.trim_start_matches('/')).unwrap_or(p).to_string()
}

fn descrever(nome: &str, entrada: &Value, pasta: &str) -> String {
    let campo = |k: &str| entrada[k].as_str().unwrap_or("");
    let rel = |p: &str| relativo(p, pasta);
    match nome {
        "Read" => format!("Leu {}", rel(campo("file_path"))),
        "Write" => format!("Escreveu {}", rel(campo("file_path"))),
        "Edit" | "MultiEdit" | "NotebookEdit" => format!("Editou {}", rel(campo("file_path"))),
        "Bash" => format!("Rodou `{}`", curto(campo("command"), 70)),
        "Grep" => format!("Buscou \"{}\"", curto(campo("pattern"), 50)),
        "Glob" => format!("Listou {}", curto(campo("pattern"), 50)),
        "WebFetch" | "WebSearch" => "Pesquisou na web".into(),
        "Task" | "Agent" => "Chamou um subagente".into(),
        "Skill" => format!("Usou a skill {}", curto(campo("skill").trim_start_matches("horlux:"), 50)),
        "TodoWrite" => "Atualizou a lista de tarefas".into(),
        "StructuredOutput" => "Deu o veredito".into(),
        "mcp__horlux__save" => "Gravou no cérebro".into(),
        "mcp__horlux__ref_save" => format!("Guardou a referência {}", curto(campo("name"), 50)),
        "mcp__horlux__feedback" => "Avaliou uma memória".into(),
        "mcp__horlux__relate" => "Ligou duas memórias".into(),
        "mcp__horlux__finish_task" => "Entregou o relatório da tarefa".into(),
        "mcp__horlux__work" => "Viu as tarefas do projeto".into(),
        "mcp__horlux__work_update" => match campo("action") {
            "create" => format!("Criou a tarefa \"{}\"", curto(campo("title"), 60)),
            "create_goal" => format!("Criou o objetivo \"{}\"", curto(campo("title"), 60)),
            "claim" => format!("Assumiu a tarefa T{}", entrada["id"]),
            "submit" => format!("Entregou a tarefa T{}", entrada["id"]),
            _ => "Atualizou as tarefas do projeto".into(),
        },
        "mcp__horlux__team_plan" => match entrada["tasks"].as_array().map_or(0, Vec::len) {
            0 => "Chamou o time".into(),
            1 => "Planejou 1 tarefa".into(),
            n => format!("Planejou {n} tarefas"),
        },
        "mcp__horlux__team_undo" => format!("Pediu para desfazer a T{}", entrada["id"]),
        "mcp__horlux__work_approve" => format!("Pediu sua decisão sobre a tarefa T{}", entrada["id"]),
        "mcp__horlux__evidence_save" => format!("Levou {} provas para o app conferir", entrada["items"].as_array().map_or(0, Vec::len)),
        "mcp__horlux__raw_read" => format!("Leu o que o cliente disse (C{})", entrada["id"]),
        "mcp__horlux__facts_save" => format!("Separou {} fatos", entrada["facts"].as_array().map_or(0, Vec::len)),
        "mcp__horlux__rules_save" => format!(
            "Gravou {} regras e {} perguntas para o cliente",
            entrada["rules"].as_array().map_or(0, Vec::len),
            entrada["questions"].as_array().map_or(0, Vec::len)
        ),
        "mcp__horlux__code_ask" => format!("Perguntou ao Leitor: {}", curto(campo("question"), 160)),
        "mcp__horlux__web_find" => format!("Pediu {} buscas ao Leitor: {}", entrada["queries"].as_array().map_or(0, Vec::len), curto(campo("question"), 120)),
        "mcp__horlux__web_read" => format!("Mandou {} páginas para o Leitor: {}", entrada["urls"].as_array().map_or(0, Vec::len), curto(campo("question"), 120)),
        "mcp__horlux__doc_read" => format!("Leu o documento {}", curto(campo("name"), 40)),
        "mcp__horlux__report_save" => format!("Guardou na memória: {}", curto(campo("title"), 80)),
        "mcp__horlux__tool_save" => format!("Guardou a ferramenta: {}", curto(campo("name"), 80)),
        "mcp__horlux__doc_write" => "Escreveu o documento dele".into(),
        "mcp__horlux__create_agent" => format!("Criou o agente {}", curto(campo("name"), 40)),
        "mcp__horlux__agent_templates" => "Viu os modelos de agente".into(),
        n if n.starts_with("mcp__horlux__") => {
            format!("Consultou o cérebro ({})", &n["mcp__horlux__".len()..])
        }
        n => format!("Usou {n}"),
    }
}

/// Tamanho máximo do que uma ferramenta manda para a tela.
const SAIDA_MAX: usize = 6000;

/// O que vale mostrar do resultado: a troca numa edição, a saída de um comando ou o erro.
/// O conteúdo dos arquivos lidos fica de fora.
fn devolveu(r: &Value, bloco: &Value) -> Option<String> {
    let sinal = |s: &str| s.lines().map(|l| format!("+{l}")).collect::<Vec<_>>();
    let (texto, do_fim) = if let Some(trechos) = r["structuredPatch"].as_array() {
        let linhas: Vec<String> = if trechos.is_empty() {
            sinal(r["content"].as_str().unwrap_or(""))
        } else {
            trechos.iter().flat_map(|t| t["lines"].as_array().into_iter().flatten()).filter_map(|l| l.as_str().map(String::from)).collect()
        };
        (linhas.join("\n"), false)
    } else if let Some(s) = r["stdout"].as_str() {
        (format!("{s}\n{}", r["stderr"].as_str().unwrap_or("")), true)
    } else if bloco["is_error"] == true {
        (observador::texto_do_resultado(&bloco["content"]), true)
    } else {
        return None;
    };
    let texto = texto.trim_matches('\n').trim_end();
    let n = texto.chars().count();
    match (n > SAIDA_MAX, do_fim) {
        _ if texto.is_empty() => None,
        (false, _) => Some(texto.into()),
        // Num comando o que importa costuma estar no fim.
        (true, true) => Some(format!("…\n{}", texto.chars().skip(n - SAIDA_MAX).collect::<String>())),
        (true, false) => Some(format!("{}\n…", texto.chars().take(SAIDA_MAX).collect::<String>())),
    }
}

/// Uma linha do `stream-json` vira zero ou mais eventos. O texto vem só dos
/// pedaços em streaming (`text_delta`); o bloco final do `assistant` repete o
/// mesmo texto e é ignorado, para não duplicar.
pub fn interpretar(linha: &str, pasta: &str) -> Vec<Evento> {
    let Ok(v) = serde_json::from_str::<Value>(linha) else {
        return vec![];
    };
    // Eventos de subagentes trazem `parent_tool_use_id`; ficam de fora.
    if v.get("parent_tool_use_id").is_some_and(|p| !p.is_null()) {
        return vec![];
    }
    match v["type"].as_str() {
        Some("stream_event") => {
            let e = &v["event"];
            if e["type"] == "content_block_delta" && e["delta"]["type"] == "text_delta" {
                if let Some(t) = e["delta"]["text"].as_str() {
                    return vec![Evento::Texto { texto: t.into() }];
                }
            }
            vec![]
        }
        Some("assistant") => v["message"]["content"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|b| b["type"] == "tool_use")
            .map(|b| Evento::Atividade {
                texto: descrever(b["name"].as_str().unwrap_or("?"), &b["input"], pasta),
                chave: b["id"].as_str().map(String::from),
            })
            .collect(),
        Some("user") => v["message"]["content"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|b| b["type"] == "tool_result")
            .filter_map(|b| {
                let texto = devolveu(&v["tool_use_result"], b)?;
                Some(Evento::Saida { chave: b["tool_use_id"].as_str()?.into(), texto })
            })
            .collect(),
        Some("rate_limit_event") => {
            let w = &v["rate_limit_info"]["unifiedWindows"];
            let (cinco_horas, sete_dias) = (janela(&w["five_hour"]), janela(&w["seven_day"]));
            if cinco_horas.is_none() && sete_dias.is_none() {
                return vec![];
            }
            vec![Evento::Limites { cinco_horas, sete_dias }]
        }
        Some("result") => {
            let erro = v["is_error"]
                .as_bool()
                .unwrap_or(false)
                .then(|| v["result"].as_str().unwrap_or("Erro desconhecido").to_string());
            let mut bloqueios: Vec<String> = v["permission_denials"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|d| d["tool_name"].as_str().map(String::from))
                .collect();
            bloqueios.dedup();
            vec![Evento::Fim {
                sessao: v["session_id"].as_str().map(String::from),
                erro,
                bloqueios,
            }]
        }
        _ => vec![],
    }
}

/// Modelo fora da tabela de preços: conta como o Opus, para o freio não deixar passar.
const PRECO_NA_DUVIDA: &str = "claude-opus-5-6";

/// O gasto de uma execução em milionésimos de dólar, a preço de tabela. Serve de freio: não vê os
/// resumos da conversa, que o Claude Code só informa no fim.
#[derive(Default)]
struct Peso {
    micros: u64,
    /// O Claude Code já começou outra chamada: as ferramentas da anterior terminaram.
    entre_chamadas: bool,
    sessao: Option<String>,
    /// Os tokens vistos até aqui: é o que sobra quando a execução é cortada e não chega o `result`.
    consumo: Consumo,
    modelo: Option<String>,
    /// O tamanho da conversa na última chamada.
    contexto: u64,
}

impl Peso {
    fn linha(&mut self, linha: &str) {
        self.entre_chamadas = false;
        let Ok(v) = serde_json::from_str::<Value>(linha) else { return };
        if let Some(s) = v["session_id"].as_str() {
            self.sessao = Some(s.into());
        }
        if v["type"] == "system" && v["subtype"] == "compact_boundary" {
            self.consumo.resumos += 1;
        }
        let e = &v["event"];
        let n = |u: &Value, k: &str| u[k].as_u64().unwrap_or(0);
        match e["type"].as_str() {
            Some("message_start") => {
                let u = &e["message"]["usage"];
                self.entre_chamadas = self.micros > 0;
                if self.modelo.is_none() {
                    self.modelo = e["message"]["model"].as_str().map(Into::into);
                }
                let c = do_usage(u);
                self.consumo.entrada += c.entrada;
                self.consumo.cache_gravado += c.cache_gravado;
                self.consumo.cache_lido += c.cache_lido;
                self.consumo.cache_5m += c.cache_5m;
                self.consumo.chamadas += 1;
                self.contexto = c.entrada + c.cache_gravado + c.cache_lido;
                self.consumo.pico = self.consumo.pico.max(self.contexto);
                self.pagar([c.entrada, c.cache_gravado, c.cache_lido, 0, c.cache_5m]);
            }
            Some("message_delta") => {
                let saida = n(&e["usage"], "output_tokens");
                self.consumo.saida += saida;
                self.pagar([0, 0, 0, saida, 0]);
            }
            _ => {}
        }
    }

    fn pagar(&mut self, tokens: [u64; 5]) {
        let t = tokens.map(|n| n as i64);
        let dolares = self.modelo.as_deref().and_then(|m| custo(m, t)).or_else(|| custo(PRECO_NA_DUVIDA, t)).unwrap_or(0.0);
        self.micros += (dolares * 1e6).round() as u64;
    }

    fn total(&self) -> u64 {
        self.micros
    }
}

/// Percebe quando o orquestrador entrega um plano para começar. Só vale depois
/// de a ferramenta responder sem erro: plano recusado não põe o time para rodar.
#[derive(Default)]
struct Partida {
    chamada: Option<(String, bool)>,
    iniciar: bool,
}

impl Partida {
    fn linha(&mut self, linha: &str) {
        let Ok(v) = serde_json::from_str::<Value>(linha) else { return };
        for b in v["message"]["content"].as_array().into_iter().flatten() {
            if b["type"] == "tool_use" && b["name"] == "mcp__horlux__team_plan" {
                self.chamada = b["id"].as_str().map(|id| (id.to_string(), b["input"]["start"] != json!(false)));
            } else if b["type"] == "tool_result" {
                if let Some((id, comecar)) = &self.chamada {
                    if b["tool_use_id"] == json!(id) && b["is_error"] != json!(true) {
                        self.iniciar = *comecar;
                    }
                }
            }
        }
    }
}

/// Os tokens de um bloco `usage` da API.
fn do_usage(u: &Value) -> Consumo {
    let n = |v: &Value| v.as_u64().unwrap_or(0);
    Consumo {
        entrada: n(&u["input_tokens"]),
        cache_gravado: n(&u["cache_creation_input_tokens"]),
        cache_lido: n(&u["cache_read_input_tokens"]),
        saida: n(&u["output_tokens"]),
        cache_5m: n(&u["cache_creation"]["ephemeral_5m_input_tokens"]),
        ..Default::default()
    }
}

/// O texto final e os tokens da rodada inteira, da linha `result`.
fn fechamento(linha: &str) -> Option<(String, Consumo)> {
    let v: Value = serde_json::from_str(linha).ok()?;
    if v["type"] != "result" {
        return None;
    }
    Some((v["result"].as_str().unwrap_or("").to_string(), do_usage(&v["usage"])))
}

/// O gasto da sessão inteira no modelo do agente, da linha `result`. Ao contrário de `usage`, conta
/// os resumos da conversa. Soma as rodadas anteriores da sessão: só serve para a primeira.
fn consumo_da_sessao(linha: &str, modelo: &str) -> Option<Consumo> {
    let v: Value = serde_json::from_str(linha).ok()?;
    let (_, u) = v["modelUsage"].as_object()?.iter().find(|(m, _)| m.starts_with(modelo))?;
    let n = |k: &str| u[k].as_u64();
    Some(Consumo {
        entrada: n("inputTokens")?,
        cache_gravado: n("cacheCreationInputTokens")?,
        cache_lido: n("cacheReadInputTokens")?,
        saida: n("outputTokens")?,
        cache_5m: n("cacheCreationEphemeral5mInputTokens").unwrap_or(0),
        ..Default::default()
    })
}

/// O formato fixo da resposta do QA: "aprovado com ressalvas" não cabe nele.
const FORMATO_VEREDITO: &str = r#"{"type":"object","properties":{"veredito":{"type":"string","enum":["APROVADO","REPROVADO","DUVIDA","BLOQUEADO"]},"tarefas":{"type":"array","items":{"type":"integer"},"description":"REPROVADO: números das tarefas que voltam (12 para T12)"},"relatorio":{"type":"string"}},"required":["veredito","tarefas","relatorio"],"additionalProperties":false}"#;

/// A resposta do QA em texto, com o veredito na frente, da linha `result`.
fn texto_do_veredito(linha: &str) -> Option<String> {
    let v: Value = serde_json::from_str(linha).ok()?;
    if v["type"] != "result" {
        return None;
    }
    let s = &v["structured_output"];
    let (qual, relatorio) = (s["veredito"].as_str()?, s["relatorio"].as_str()?.trim());
    Some(match qual {
        "DUVIDA" | "BLOQUEADO" => format!("{qual}: {relatorio}"),
        "REPROVADO" => {
            let ids: Vec<String> = s["tarefas"].as_array().into_iter().flatten().filter_map(|t| t.as_i64().map(|t| format!("T{t}"))).collect();
            format!("{}\n\n{relatorio}", format!("{qual} {}", ids.join(", ")).trim())
        }
        _ => format!("{qual}\n\n{relatorio}"),
    })
}

/// Conta os tokens de saída de um turno, como o contador do CLI. O valor real
/// (`usage.output_tokens`) só chega no fim de cada mensagem; enquanto ela
/// escreve, o contador usa uma estimativa (~4 caracteres por token) e troca
/// pelo real quando ele aparece. O `result` final traz o total exato.
#[derive(Default)]
pub struct Contagem {
    /// Mensagens já encerradas neste turno.
    base: u64,
    /// Valor informado pela API para a mensagem em curso.
    real: u64,
    /// Caracteres já recebidos da mensagem em curso (texto, raciocínio, ferramenta).
    chars: u64,
    ultimo: u64,
    /// Tamanho do contexto na última chamada à API.
    contexto: u64,
}

/// Entrada + cache + saída de um bloco `usage`: é o que ocupa a janela de contexto.
fn ocupacao(usage: &Value) -> Option<u64> {
    // Faltando algum campo, o valor seria enganoso; melhor não mudar nada.
    ["input_tokens", "cache_creation_input_tokens", "cache_read_input_tokens", "output_tokens"]
        .iter()
        .map(|k| usage[*k].as_u64())
        .sum()
}

impl Contagem {
    fn atual(&self) -> u64 {
        self.real.max(self.chars / 4)
    }

    /// Eventos de progresso que uma linha do stream provoca: o total de tokens
    /// de saída do turno (`Uso`) e o tamanho do contexto (`Contexto`).
    pub fn linha(&mut self, linha: &str) -> Vec<Evento> {
        let Ok(v) = serde_json::from_str::<Value>(linha) else {
            return vec![];
        };
        if v.get("parent_tool_use_id").is_some_and(|p| !p.is_null()) {
            return vec![];
        }
        let mut saida = vec![];
        let total = match v["type"].as_str() {
            Some("stream_event") => {
                let e = &v["event"];
                match e["type"].as_str() {
                    Some("message_start") => {
                        self.base += self.atual();
                        let u = &e["message"]["usage"];
                        self.real = u["output_tokens"].as_u64().unwrap_or(0);
                        self.chars = 0;
                        self.mudar_contexto(u, &mut saida);
                    }
                    Some("message_delta") => {
                        let Some(real) = e["usage"]["output_tokens"].as_u64() else { return saida };
                        self.real = real;
                        self.chars = 0;
                        self.mudar_contexto(&e["usage"], &mut saida);
                    }
                    Some("content_block_delta") => {
                        let d = &e["delta"];
                        let Some(texto) = d["text"].as_str().or(d["thinking"].as_str()).or(d["partial_json"].as_str())
                        else {
                            return saida;
                        };
                        self.chars += texto.chars().count() as u64;
                    }
                    _ => return saida,
                }
                Some(self.base + self.atual())
            }
            Some("result") => {
                let janela = v["modelUsage"]
                    .as_object()
                    .into_iter()
                    .flat_map(|m| m.values())
                    .filter_map(|m| m["contextWindow"].as_u64())
                    .max();
                if self.contexto > 0 || janela.is_some() {
                    saida.push(Evento::Contexto { usados: self.contexto, janela });
                }
                v["usage"]["output_tokens"].as_u64()
            }
            _ => None,
        };
        if let Some(t) = total.filter(|t| *t != self.ultimo) {
            self.ultimo = t;
            saida.insert(0, Evento::Uso { saida: t });
        }
        saida
    }

    fn mudar_contexto(&mut self, usage: &Value, saida: &mut Vec<Evento>) {
        if let Some(c) = ocupacao(usage).filter(|c| *c > 0 && *c != self.contexto) {
            self.contexto = c;
            saida.push(Evento::Contexto { usados: c, janela: None });
        }
    }
}

// ---------------------------------------------------------------------
// Processo do Claude Code
// ---------------------------------------------------------------------

/// Apps abertos pelo menu não herdam o PATH do terminal, então procura também
/// nos lugares onde o Claude Code costuma ser instalado.
fn achar_claude() -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    if let Some(b) = directories::BaseDirs::new() {
        let h = b.home_dir();
        dirs.extend([h.join(".local/bin"), h.join(".claude/local"), h.join(".npm-global/bin")]);
    }
    dirs.extend(["/usr/local/bin".into(), "/usr/bin".into()]);
    dirs.into_iter().map(|d| d.join("claude")).find(|c| c.is_file())
}

/// O próprio Horlux. Nos testes o executável em curso é o de testes, então vale o compilado ao lado.
fn horlux_exe() -> std::io::Result<PathBuf> {
    if cfg!(test) {
        return Ok(Path::new(env!("CARGO_MANIFEST_DIR")).join("target/debug/horlux"));
    }
    std::env::current_exe()
}

/// Entrega ao agente o cérebro e a ferramenta de aprovação: o próprio Horlux,
/// em modos `mcp` e `aprovacao`. A config vai para um arquivo só do usuário
/// (0600), porque o token da aprovação não pode aparecer na lista de processos.
fn config_mcp(pasta_dados: &Path, canal: &Canal, papel: Papel, projeto: &str, pasta: &str, porta: u16, token: &str) -> Result<PathBuf, String> {
    let pet_id = canal.agente;
    let exe = horlux_exe().map_err(|e| e.to_string())?;
    let exe = exe.to_string_lossy();
    // `alwaysLoad`: sem ele o Claude Code adia as ferramentas MCP e o agente só vê os nomes.
    // O projeto vai dito: um membro de time não está na lista de agentes, e a busca separa as refs por ele.
    let mut cerebro = json!({ "command": exe, "args": ["mcp"], "env": { "HORLUX_AGENTE": pet_id, "HORLUX_PROJETO": projeto }, "alwaysLoad": true });
    if papel != Papel::Sozinho {
        // No terminal, o Analista e o Leitor têm outras permissões que no time.
        cerebro["env"]["HORLUX_PAPEL"] = json!(match papel {
            Papel::Entrevistador => "entrevista",
            Papel::LeitorDeCodigo => crate::brain::time::CONTEXTO,
            Papel::LeitorDePergunta | Papel::LeitorDePaginas | Papel::LeitorDeBuscas => crate::brain::time::LEITURA,
            _ => pet_id.rsplit_once("--").map_or("", |(_, p)| p),
        });
        cerebro["env"]["HORLUX_PASTA"] = json!(pasta);
        if canal.terminal() {
            cerebro["env"]["HORLUX_TERMINAL"] = json!("1");
        }
    }
    // Só quem usa o Leitor precisa chegar ao app.
    if !ferramentas_travadas(papel).is_empty() {
        for (k, v) in [("HORLUX_APROVACAO_ENDERECO", format!("127.0.0.1:{porta}")), ("HORLUX_APROVACAO_TOKEN", token.into()), ("HORLUX_PET", canal.tela.into()), ("HORLUX_AUTOR", canal.autor.unwrap_or("").into())] {
            cerebro["env"][k] = json!(v);
        }
    }
    if let Some(db) = std::env::var_os("HORLUX_BRAIN_DB") {
        cerebro["env"]["HORLUX_BRAIN_DB"] = json!(db.to_string_lossy());
    }
    let aprovar = json!({
        "command": exe,
        "args": ["aprovacao"],
        "env": {
            "HORLUX_APROVACAO_ENDERECO": format!("127.0.0.1:{porta}"),
            "HORLUX_APROVACAO_TOKEN": token,
            "HORLUX_PET": canal.tela,
            "HORLUX_AUTOR": canal.autor.unwrap_or(""),
            "HORLUX_PASTA": pasta,
        },
    });
    let config = json!({ "mcpServers": { "horlux": cerebro, aprovacao::SERVIDOR: aprovar } });

    std::fs::create_dir_all(pasta_dados).map_err(|e| e.to_string())?;
    let arquivo = pasta_dados.join(format!("mcp-{}.json", canal.pasta()));
    let mut f = {
        let mut o = std::fs::OpenOptions::new();
        o.write(true).create(true).truncate(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
        o.open(&arquivo).map_err(|e| e.to_string())?
    };
    std::io::Write::write_all(&mut f, config.to_string().as_bytes()).map_err(|e| e.to_string())?;
    Ok(arquivo)
}

/// O comando passa por um shell. No Windows é o Git Bash, que aceita `/` nos caminhos.
fn comando_do_hook(exe: &str, modo: &str) -> String {
    let exe = if cfg!(windows) { exe.replace('\\', "/") } else { exe.to_string() };
    format!("'{}' {modo}", exe.replace('\'', r"'\''"))
}

/// As ferramentas em que quem usa o Leitor não despeja arquivo grande.
fn ferramentas_travadas(papel: Papel) -> &'static str {
    match papel {
        Papel::Orquestrador | Papel::Consultor | Papel::Mercado | Papel::Designer | Papel::Entrevistador => "Read|Grep",
        Papel::Conferente | Papel::Revisor | Papel::Executor | Papel::Solo => "Read|Grep|Bash",
        _ => "",
    }
}

/// Os hooks do porteiro: antes de cada leitura, e a cada mensagem, que zera a conta das linhas.
fn trava_do_leitor(papel: Papel, exe: &str) -> Option<[(&'static str, Value); 2]> {
    let (ferramentas, modo) = match papel {
        Papel::LeitorDePergunta => ("Read|Grep|Glob".to_string(), "porteiro leitor"),
        p => (ferramentas_travadas(p).to_string(), match p {
            Papel::Executor | Papel::Solo => "porteiro edita",
            Papel::Conferente | Papel::Revisor => "porteiro confere",
            _ => "porteiro",
        }),
    };
    if ferramentas.is_empty() || time::leitura::desligado() {
        return None;
    }
    let hook = |modo: &str| json!([{ "type": "command", "command": comando_do_hook(exe, modo), "timeout": 10 }]);
    Some([
        ("PreToolUse", json!([{ "matcher": format!("{ferramentas}|mcp__horlux__code_ask"), "hooks": hook(modo) }])),
        ("UserPromptSubmit", json!([{ "hooks": hook("porteiro mensagem") }])),
    ])
}

/// `LIMITES_DO_MEMBRO` e a trava do Leitor.
fn config_do_membro(papel: Papel, exe: &str) -> String {
    let mut c: Value = serde_json::from_str(LIMITES_DO_MEMBRO).unwrap_or_default();
    for (quando, hook) in trava_do_leitor(papel, exe).into_iter().flatten() {
        c["hooks"][quando] = hook;
    }
    c.to_string()
}

/// Configuração extra do Claude Code: o hook que abre a sessão nova (e a que
/// acabou de ser compactada) com o estado do trabalho. Ver `brain::trabalho::hook`.
fn config_hooks(exe: &str, papel: Papel) -> String {
    let comando = comando_do_hook(exe, "retomada");
    let mut c = json!({ "hooks": { "SessionStart": [{
        "matcher": "startup|clear|compact",
        "hooks": [{ "type": "command", "command": comando, "timeout": 10 }],
    }] } });
    for (quando, hook) in trava_do_leitor(papel, exe).into_iter().flatten() {
        c["hooks"][quando] = hook;
    }
    c.to_string()
}

// ---------------------------------------------------------------------
// Anexos
// ---------------------------------------------------------------------

/// Arquivo que o usuário anexou, em base64 (vem da interface).
#[derive(Debug, Deserialize)]
pub struct AnexoEntrada {
    nome: String,
    dados: String,
}

fn nome_seguro(nome: &str) -> String {
    let limpo: String = nome
        .chars()
        .map(|c| if c.is_alphanumeric() || matches!(c, '.' | '-' | '_') { c } else { '_' })
        .take(80)
        .collect();
    let limpo = limpo.trim_start_matches('.').to_string();
    if limpo.is_empty() { "arquivo".into() } else { limpo }
}

/// Grava os anexos em `dir` e devolve os caminhos, para o agente ler.
fn salvar_anexos(dir: &Path, anexos: &[AnexoEntrada]) -> Result<Vec<PathBuf>, String> {
    use base64::Engine;
    if anexos.len() > MAX_ANEXOS {
        return Err(format!("No máximo {MAX_ANEXOS} anexos por mensagem"));
    }
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let agora = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    let mut caminhos = Vec::new();
    for (i, a) in anexos.iter().enumerate() {
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(a.dados.trim())
            .map_err(|_| format!("O anexo '{}' está corrompido", a.nome))?;
        if bytes.len() > MAX_ANEXO_BYTES {
            return Err(format!("O anexo '{}' passa de {} MB", a.nome, MAX_ANEXO_BYTES / 1024 / 1024));
        }
        let destino = dir.join(format!("{agora}-{i}-{}", nome_seguro(&a.nome)));
        std::fs::write(&destino, bytes).map_err(|e| e.to_string())?;
        caminhos.push(destino);
    }
    Ok(caminhos)
}

fn texto_com_anexos(texto: &str, caminhos: &[PathBuf]) -> String {
    if caminhos.is_empty() {
        return texto.to_string();
    }
    let lista: Vec<String> = caminhos.iter().map(|c| format!("- {}", c.display())).collect();
    format!("{texto}\n\n[Arquivos anexados pelo usuário a esta mensagem. Leia-os com a ferramenta Read:]\n{}", lista.join("\n"))
}

pub(crate) fn pasta_anexos(app: &AppHandle, pet_id: &str) -> Result<PathBuf, String> {
    let base = app.path().app_data_dir().map_err(|e| e.to_string())?;
    Ok(base.join("anexos").join(pet_id))
}

// ---------------------------------------------------------------------
// Tarefas e verificações observadas (cérebro)
// ---------------------------------------------------------------------

/// Commit atual do projeto e se há alterações ainda sem commit. Fora de um repositório git: sem commit.
fn estado_git(pasta: &Path) -> (Option<String>, bool) {
    let git = |args: &[&str]| {
        std::process::Command::new("git")
            .arg("-C")
            .arg(pasta)
            .args(args)
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
    };
    let commit = git(&["rev-parse", "HEAD"]).filter(|c| !c.is_empty());
    let sujo = commit.is_some() && git(&["status", "--porcelain"]).is_some_and(|s| !s.is_empty());
    (commit, sujo)
}

/// Nome do projeto no cérebro: o que a interface mandou, ou o nome da pasta.
fn nome_do_projeto(projeto: Option<&str>, pasta: &Path) -> String {
    projeto
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(String::from)
        .or_else(|| pasta.file_name().map(|n| n.to_string_lossy().to_string()))
        .unwrap_or_else(|| "projeto".into())
}

/// Abre a tarefa no cérebro. `None` se o cérebro estiver indisponível: a conversa segue sem registro.
async fn abrir_tarefa(projeto: String, pet_id: String, sessao: Option<String>, pasta: PathBuf, pedido: String) -> Option<i64> {
    tauri::async_runtime::spawn_blocking(move || {
        let (commit, _) = estado_git(&pasta);
        crate::brain::db::Brain::open_default()
            .and_then(|b| {
                let id = b.start_task(&projeto, &pet_id, sessao.as_deref(), commit.as_deref())?;
                b.set_task_request(id, &pedido)?;
                Ok(id)
            })
            .map_err(|e| eprintln!("cérebro: não abriu a tarefa: {e}"))
            .ok()
    })
    .await
    .ok()
    .flatten()
}

/// Fecha a tarefa com o resultado da resposta e o commit de agora.
async fn fechar_tarefa(tarefa: i64, r: &Resultado, pasta: PathBuf) {
    let (consumo, modelo, atividade) = (r.consumo, r.modelo.clone(), r.atividade.clone());
    let (resultado, sessao) = match &r.fim {
        Evento::Fim { erro: None, sessao, .. } => ("DONE", sessao.clone()),
        Evento::Fim { erro: Some(e), sessao, .. } if e == "Interrompido" || e == TETO || e == CHEIO => ("STOPPED", sessao.clone()),
        _ => ("ERROR", None),
    };
    let erro = match &r.fim {
        Evento::Fim { erro: Some(e), .. } | Evento::Erro { mensagem: e } if resultado == "ERROR" => Some(e.clone()),
        _ => None,
    };
    let _ = tauri::async_runtime::spawn_blocking(move || {
        let (commit, _) = estado_git(&pasta);
        let r = crate::brain::db::Brain::open_default().and_then(|b| {
            b.finish_task(tarefa, resultado, sessao.as_deref(), commit.as_deref())?;
            if consumo != Consumo::default() {
                b.set_task_usage(tarefa, &consumo, modelo.as_deref())?;
                b.set_task_activity(tarefa, &atividade)?;
            }
            if let Some(e) = &erro {
                b.set_task_error(tarefa, e)?;
            }
            // Commits feitos durante a tarefa: o que o Git viu, não o que o agente conta.
            if let Some(inicio) = b.task(tarefa)?.and_then(|t| t.start_commit) {
                let commits = crate::brain::git::commits_between(&pasta, &inicio, "HEAD");
                b.add_task_commits(tarefa, crate::brain::git::current_branch(&pasta).as_deref(), &commits)?;
                // Fase 5: o que mudou nesta tarefa pode ter deixado memórias velhas.
                let mudados = crate::brain::git::observed_files(&pasta, Some(&inicio));
                let r = b.revalidate_task(tarefa, &mudados)?;
                if !(r.flagged.is_empty() && r.revalidated.is_empty() && r.disputed.is_empty()) {
                    eprintln!("cérebro: revalidação da tarefa {tarefa}: {r:?}");
                }
            }
            Ok(())
        });
        if let Err(e) = r {
            eprintln!("cérebro: não fechou a tarefa: {e}");
        }
    })
    .await;
}

/// Grava um teste, build ou lint que o agente rodou: a saída completa vai para
/// um arquivo (só do usuário) e o banco guarda a referência.
fn gravar_observacao(dados: PathBuf, tarefa: i64, projeto: &str, pet_id: &str, pasta: &Path, seq: u32, o: &observador::Observacao) {
    let (commit, sujo) = estado_git(pasta);
    let dir = dados.join("logs").join(tarefa.to_string());
    let arquivo = dir.join(format!("{seq}.txt"));
    let escrito = std::fs::create_dir_all(&dir).and_then(|_| {
        let mut op = std::fs::OpenOptions::new();
        op.write(true).create(true).truncate(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut op, 0o600);
        std::io::Write::write_all(&mut op.open(&arquivo)?, o.saida.as_bytes())
    });
    let referencia = escrito.is_ok().then(|| arquivo.to_string_lossy().to_string());
    let ambiente = format!("{}; {}", std::env::consts::OS, if sujo { "árvore com alterações" } else { "árvore limpa" });
    let r = crate::brain::db::Brain::open_default().and_then(|b| {
        b.add_verification(&crate::brain::db::NewVerification {
            project: projeto,
            commit_hash: commit.as_deref(),
            kind: o.tipo,
            command: &o.comando,
            environment: &ambiente,
            status: o.status,
            total_tests: o.total,
            passed_tests: o.aprovados,
            failed_tests: o.falhos,
            output_ref: referencia.as_deref(),
            executed_by: Some(pet_id),
            task_id: Some(tarefa),
        })
    });
    if let Err(e) = r {
        eprintln!("cérebro: não gravou a verificação: {e}");
    }
}

async fn preparar_config(app: &AppHandle, r: &Rodada<'_>, pasta: &str) -> Result<PathBuf, String> {
    let (porta, token) = aprovacao::garantir(app).await?;
    let dados = app.path().app_data_dir().map_err(|e| e.to_string())?;
    config_mcp(&dados, &r.canal, r.papel, r.projeto, pasta, porta, &token)
}

/// Uma execução do Claude Code: quem roda, onde e com o quê.
pub struct Rodada<'a> {
    pub canal: Canal<'a>,
    pub papel: Papel,
    pub claude: &'a Path,
    pub pasta: &'a Path,
    pub texto: &'a str,
    pub sessao: Option<&'a str>,
    pub anexos_dir: Option<&'a Path>,
    pub projeto: &'a str,
    pub tarefa: Option<i64>,
    /// Entra no prompt de sistema.
    pub prompt: String,
    pub pecas: Option<&'a [String]>,
    pub modelo: Option<&'a str>,
    /// Quanto ainda pode gastar (milionésimos de dólar, ver `Peso`) antes de parar com `TETO`.
    pub teto: Option<u64>,
    /// Tamanho da conversa, em tokens, em que ela para com `CHEIO`.
    pub contexto_max: Option<u64>,
}

/// O erro de quem parou por gasto. Quem chama pergunta à pessoa e retoma a sessão.
pub const TETO: &str = "teto de gasto";
/// O erro de quem parou porque a conversa cresceu. Quem chama grava o plano e abre outra.
pub const CHEIO: &str = "conversa cheia";
/// Nada na saída por este tempo: travou. Um comando ou uma permissão espera no máximo 10 minutos.
const SILENCIO_MAX: std::time::Duration = std::time::Duration::from_secs(30 * 60);
pub const SEM_SINAL: &str = "O agente ficou 30 minutos sem dar sinal";

pub struct Resultado {
    /// Evento final, que quem chama emite depois de liberar o pet.
    pub fim: Evento,
    /// A última mensagem do agente.
    pub resposta: String,
    pub consumo: Consumo,
    /// O que ele fez com as ferramentas.
    pub atividade: Atividade,
    pub modelo: Option<String>,
    /// O orquestrador entregou um plano para o time começar.
    pub iniciar: bool,
    /// O que o app viu ele rodar.
    pub conferencia: prova::Conferencia,
    /// O registro desta rodada no cérebro.
    pub tarefa: Option<i64>,
    pub peso: u64,
    /// A sessão, mesmo quando ela não terminou por bem.
    pub sessao_vista: Option<String>,
    /// O que as buscas devolveram, cru: só o Leitor de buscas usa, para conferir os links.
    pub buscado: String,
}

impl From<Evento> for Resultado {
    fn from(fim: Evento) -> Self {
        Self { fim, resposta: String::new(), consumo: Consumo::default(), atividade: Default::default(), modelo: None, iniciar: false, conferencia: Default::default(), tarefa: None, peso: 0, sessao_vista: None, buscado: String::new() }
    }
}

/// Os argumentos que mudam com o papel.
fn args_do_papel(papel: Papel) -> Vec<&'static str> {
    match papel {
        Papel::Sozinho => vec!["--allowedTools", FERRAMENTAS_LIBERADAS],
        // `--tools` deixa só estas: sem subagentes, e com partida mais leve. Os
        // servidores MCP da pessoa também ficam de fora, pelo mesmo motivo.
        Papel::Orquestrador => vec!["--allowedTools", LIBERADAS_ORQUESTRADOR, "--tools", "Read,Grep,Glob", "--strict-mcp-config"],
        Papel::Solo => vec!["--allowedTools", LIBERADAS_SOLO, "--tools", "Read,Grep,Glob,Edit,Write,Bash,Skill,WebSearch,WebFetch", "--strict-mcp-config"],
        Papel::Executor => vec!["--allowedTools", LIBERADAS_EXECUTOR, "--tools", "Read,Grep,Glob,Edit,Write,Bash,Skill", "--strict-mcp-config"],
        Papel::Consultor => vec!["--allowedTools", LIBERADAS_CONSULTOR, "--tools", "Read,Grep,Glob,WebSearch,WebFetch", "--strict-mcp-config"],
        Papel::Mercado => vec!["--allowedTools", LIBERADAS_MERCADO, "--tools", "Read,Grep,Glob,WebSearch,WebFetch,Skill", "--strict-mcp-config"],
        Papel::Designer => vec!["--allowedTools", LIBERADAS_DESIGNER, "--tools", "Read,Grep,Glob,WebSearch,WebFetch,Skill", "--strict-mcp-config"],
        Papel::Conferente | Papel::Revisor | Papel::Dados => vec!["--allowedTools", LIBERADAS_EXECUTOR, "--tools", "Read,Grep,Glob,Bash", "--strict-mcp-config"],
        Papel::Papelada => vec!["--allowedTools", LIBERADAS_PAPELADA, "--tools", "", "--strict-mcp-config"],
        Papel::Entrevistador => vec!["--allowedTools", LIBERADAS_ENTREVISTADOR, "--tools", "Read,Grep,Glob", "--strict-mcp-config"],
        Papel::LeitorDeCodigo => vec!["--allowedTools", LIBERADAS_LEITOR, "--tools", "Read,Grep,Glob", "--strict-mcp-config"],
        Papel::LeitorDePergunta => vec!["--allowedTools", "Read Grep Glob", "--tools", "Read,Grep,Glob", "--strict-mcp-config"],
        Papel::LeitorDePaginas => vec!["--tools", "", "--strict-mcp-config"],
        Papel::LeitorDeBuscas => vec!["--allowedTools", "WebSearch", "--tools", "WebSearch", "--strict-mcp-config"],
    }
}

/// Um membro do time vê só as skills do papel e as do projeto. As do Claude Code e as da conta
/// claude.ai somavam uns 6 mil tokens na partida, e voltavam a cada resumo da conversa.
const LIMITES_DO_MEMBRO: &str = r#"{"syncClaudeAiSkills":false,"syncClaudeAiPlugins":false}"#;
/// Quanto o Claude Code guarda da saída de um comando, em caracteres. Quando o comando falha, ele
/// mostra o começo e o fim do que guardou: guardando pouco, o erro no fim do teste some. Por isso
/// não se usa `bashOutputMaxChars` para economizar, que corta aqui também.
const SAIDA_GUARDADA: &str = "128000";
/// Em tokens, uns 16 mil caracteres. Leitura maior vem em páginas, a menos que o agente peça o
/// arquivo inteiro de propósito (`allow_large`); aí quem segura é o freio de gasto.
const LEITURA_MAX: &str = "8000";

/// Gravar o cache de 5 minutos custa 1,25 vez a entrada; o de 1 hora, que é o padrão no plano, 2 vezes.
/// Quem faz uma tarefa quase nunca para mais que isso. O Maestro fica com 1 hora: ele espera o time.
const CACHE_DO_MEMBRO: &str = "5m";

/// Quem recebe uma tarefa do Maestro.
fn e_membro(papel: Papel) -> bool {
    !matches!(papel, Papel::Sozinho | Papel::Orquestrador)
}

/// Roda uma rodada de conversa.
async fn executar(app: &AppHandle, r: Rodada<'_>, parada: &mut Parada) -> Resultado {
    let (canal, pasta, tarefa) = (r.canal, r.pasta, r.tarefa);
    let pasta_str = pasta.to_string_lossy().to_string();
    let config = match preparar_config(app, &r, &pasta_str).await {
        Ok(c) => c,
        Err(e) => return Evento::Erro { mensagem: format!("Não consegui preparar o agente: {e}") }.into(),
    };
    // O relatório é do terminal, seja qual for a função.
    let mut args: Vec<String> = args_do_papel(r.papel).into_iter().map(Into::into).collect();
    if canal.terminal() {
        args[1].push_str(" mcp__horlux__report_save mcp__horlux__tool_save mcp__horlux__read mcp__horlux__feedback");
    }
    let mut cmd = Command::new(r.claude);
    cmd.current_dir(pasta)
        .args([
            "-p",
            "--output-format",
            "stream-json",
            "--verbose",
            "--include-partial-messages",
            "--permission-mode",
            "default",
            "--permission-prompt-tool",
            aprovacao::FERRAMENTA,
        ])
        .args(args)
        .arg("--mcp-config")
        .arg(&config)
        // Lidos pelo hook da retomada, que o Claude Code inicia.
        .env("HORLUX_AGENTE", canal.agente)
        .env("HORLUX_PROJETO", r.projeto)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    if r.papel != Papel::Sozinho {
        cmd.env("CLAUDE_CODE_AUTO_COMPACT_WINDOW", time::janela(r.modelo).to_string());
        cmd.env("CLAUDE_CODE_FILE_READ_MAX_OUTPUT_TOKENS", LEITURA_MAX);
        cmd.env("BASH_MAX_OUTPUT_LENGTH", SAIDA_GUARDADA);
    }
    if r.papel == Papel::Conferente {
        cmd.args(["--json-schema", FORMATO_VEREDITO]);
    }
    if r.papel == Papel::Dados {
        // Segunda trava, além do prompt e da sua permissão: o Postgres recusa escrita nesta conexão.
        cmd.env("PGOPTIONS", "-c default_transaction_read_only=on");
    }
    // Quem recebe tarefa já a recebe inteira no pedido.
    if let (Ok(exe), true) = (horlux_exe(), matches!(r.papel, Papel::Sozinho | Papel::Orquestrador)) {
        cmd.arg("--settings").arg(config_hooks(&exe.to_string_lossy(), r.papel));
    }
    if e_membro(r.papel) {
        let exe = horlux_exe().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default();
        cmd.env("CLAUDE_CODE_DISABLE_BUNDLED_SKILLS", "1").arg("--settings").arg(config_do_membro(r.papel, &exe));
        // O agente único e os terminais conversam com a pessoa, que demora a responder: ficam com 1 hora.
        if r.papel != Papel::Solo && !canal.terminal() {
            cmd.env("CLAUDE_CODE_PROMPT_CACHE_TTL", CACHE_DO_MEMBRO);
        }
    }
    if let Some(s) = r.sessao {
        cmd.args(["--resume", s]);
    }
    if let Some(m) = r.modelo {
        cmd.args(["--model", m]);
    }
    if time::leitura::desligado() {
        cmd.args(["--disallowedTools", "mcp__horlux__code_ask,mcp__horlux__web_read,mcp__horlux__web_find"]);
    }
    cmd.arg("--append-system-prompt").arg(&r.prompt);
    if let Some(dir) = r.anexos_dir {
        cmd.arg("--add-dir").arg(dir);
    }
    // Imagens das referências de design: o agente as abre com Read.
    if let Some(dir) = crate::brain::refs::pasta_refs().ok().filter(|d| d.is_dir()) {
        cmd.arg("--add-dir").arg(dir);
    }
    match crate::skills::plugin_do_agente(&canal.pasta(), r.pecas) {
        Ok(Some(dir)) => {
            cmd.arg("--plugin-dir").arg(dir);
        }
        Ok(None) => {}
        Err(mensagem) => return Evento::Erro { mensagem }.into(),
    }

    let mut filho = match cmd.spawn() {
        Ok(f) => f,
        Err(e) => return Evento::Erro { mensagem: format!("Não consegui iniciar o Claude Code: {e}") }.into(),
    };

    // O prompt vai pelo stdin: não vira argumento, então não pode ser lido como opção.
    if let Some(mut stdin) = filho.stdin.take() {
        let _ = stdin.write_all(r.texto.as_bytes()).await;
    }

    let stderr = filho.stderr.take();
    let erros = tauri::async_runtime::spawn(async move {
        let mut buf = String::new();
        if let Some(mut s) = stderr {
            let _ = s.read_to_string(&mut buf).await;
        }
        let inicio = buf.char_indices().rev().nth(600).map_or(0, |(i, _)| i);
        buf[inicio..].trim().to_string()
    });

    let Some(stdout) = filho.stdout.take() else {
        return Evento::Erro { mensagem: "Não consegui ler a saída do Claude Code".into() }.into();
    };
    let mut linhas = BufReader::new(stdout).lines();
    let mut final_: Option<Evento> = None;
    let mut contagem = Contagem::default();
    let mut observador = observador::Observador::default();
    let mut vigia = atividade::Vigia::novo(pasta);
    let mut seq = 0u32;
    let mut partida = Partida::default();
    let mut fechou: Option<(String, Consumo)> = None;
    let mut gravando = vec![];
    let mut peso = Peso::default();
    let mut cortado: Option<&str> = None;
    let mut buscado = String::new();
    let dados = app.path().app_data_dir().ok();

    loop {
        tokio::select! {
            linha = linhas.next_line() => match linha {
                Ok(Some(l)) => {
                    partida.linha(&l);
                    peso.linha(&l);
                    vigia.linha(&l);
                    if r.papel == Papel::LeitorDeBuscas && l.contains("tool_result") {
                        buscado.push_str(&l);
                        buscado.push('\n');
                    }
                    // Só entre uma chamada e outra: no meio, uma edição poderia ficar pela metade.
                    if peso.entre_chamadas && r.teto.is_some_and(|t| peso.total() >= t) {
                        cortado = Some(TETO);
                        break;
                    }
                    if peso.entre_chamadas && r.contexto_max.is_some_and(|m| peso.contexto >= m) {
                        cortado = Some(CHEIO);
                        break;
                    }
                    if let Some(mut f) = fechamento(&l) {
                        if let (None, Some(m)) = (r.sessao, &peso.modelo) {
                            f.1 = consumo_da_sessao(&l, m).unwrap_or(f.1);
                        }
                        fechou = Some(f);
                    }
                    if let Some(t) = texto_do_veredito(&l).filter(|_| r.papel == Papel::Conferente) {
                        // Ele chega pronto, não em pedaços: sem isto a conversa não mostraria o parecer.
                        emitir(app, &canal, &Evento::Texto { texto: t.clone() });
                        if let Some(f) = &mut fechou {
                            f.0 = t;
                        }
                    }
                    for e in contagem.linha(&l) {
                        let e = match e {
                            Evento::Uso { saida } => Evento::Uso { saida: saida + canal.saida_base },
                            // Num time o limite que vale é o do app, não o do modelo.
                            Evento::Contexto { usados, janela } if r.papel != Papel::Sozinho => {
                                Evento::Contexto { usados, janela: janela.map(|j| j.min(time::janela(r.modelo))) }
                            }
                            e => e,
                        };
                        emitir(app, &canal, &e);
                    }
                    // Teste, build ou lint que o agente rodou vira verificação da tarefa (em segundo plano).
                    for o in observador.linha(&l) {
                        if let (Some(t), Some(d)) = (tarefa, dados.clone()) {
                            seq += 1;
                            let (projeto, pet, pasta, n) = (r.projeto.to_string(), canal.agente.to_string(), pasta.to_path_buf(), seq);
                            gravando.push(tauri::async_runtime::spawn_blocking(move || gravar_observacao(d, t, &projeto, &pet, &pasta, n, &o)));
                        }
                    }
                    for e in interpretar(&l, &pasta_str) {
                        if matches!(e, Evento::Fim { .. }) { final_ = Some(e) } else { emitir(app, &canal, &e) }
                    }
                }
                _ => break,
            },
            _ = tokio::time::sleep(SILENCIO_MAX), if r.papel != Papel::Sozinho => {
                cortado = Some(SEM_SINAL);
                break;
            }
            _ = parada.esperar() => {
                let _ = filho.kill().await;
                let fim = Evento::Fim { sessao: None, erro: Some("Interrompido".into()), bloqueios: vec![] };
                return Resultado { consumo: peso.consumo, atividade: vigia.fechar(), modelo: peso.modelo, ..fim.into() };
            }
        }
    }

    if cortado.is_some() {
        let _ = filho.kill().await;
    }
    let status = filho.wait().await.ok();
    let stderr_final = erros.await.unwrap_or_default();
    // A prova de uma tarefa é lida logo depois: precisa já estar no banco.
    for g in gravando {
        let _ = g.await;
    }
    let (resposta, consumo) = fechou.unwrap_or_else(|| (String::new(), peso.consumo));
    let Consumo { chamadas, resumos, pico, .. } = peso.consumo;
    let consumo = Consumo { chamadas, resumos, pico, ..consumo };
    let fim = match final_ {
        _ if cortado.is_some() => Evento::Fim { sessao: peso.sessao.clone(), erro: cortado.map(Into::into), bloqueios: vec![] },
        Some(e) => e,
        None => {
            let codigo = status.and_then(|s| s.code()).map_or("?".into(), |c| c.to_string());
            let detalhe = if stderr_final.is_empty() { String::new() } else { format!(": {stderr_final}") };
            Evento::Erro { mensagem: format!("O Claude Code encerrou sem responder (código {codigo}){detalhe}") }
        }
    };
    Resultado { fim, resposta, consumo, atividade: vigia.fechar(), iniciar: partida.iniciar, conferencia: observador.conferencia, tarefa, peso: peso.total(), modelo: peso.modelo, sessao_vista: peso.sessao, buscado }
}

// ---------------------------------------------------------------------
// Comandos para a interface
// ---------------------------------------------------------------------

/// A sessão do Claude Code está neste computador? Na dúvida (pasta ilegível), sim.
fn sessao_existe(sessao: &str) -> bool {
    let base = std::env::var_os("CLAUDE_CONFIG_DIR")
        .map(PathBuf::from)
        .or_else(|| directories::BaseDirs::new().map(|b| b.home_dir().join(".claude")));
    let Some(Ok(projetos)) = base.map(|b| std::fs::read_dir(b.join("projects"))) else { return true };
    let arquivo = format!("{sessao}.jsonl");
    projetos.flatten().any(|p| p.path().join(&arquivo).is_file())
}

#[tauri::command]
pub async fn pet_enviar(
    app: AppHandle,
    state: State<'_, AgentesState>,
    pet_id: String,
    pasta: String,
    texto: String,
    sessao: Option<String>,
    anexos: Option<Vec<AnexoEntrada>>,
    projeto: Option<String>,
    // Num time: `true` chama o time completo. Sem dizer, um agente só faz a entrega.
    time_completo: Option<bool>,
) -> Result<(), String> {
    if pet_id.is_empty() || pet_id.len() > 64 || !pet_id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return Err("Agente inválido".into());
    }
    if texto.trim().is_empty() {
        return Err("A mensagem está vazia".into());
    }
    if texto.len() > MAX_TEXTO {
        return Err("A mensagem é grande demais".into());
    }
    if let Some(s) = &sessao {
        if s.len() > 64 || !s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
            return Err("Sessão inválida".into());
        }
    }
    // O histórico viaja entre os PCs, a sessão não: sem ela aqui, começa outra.
    let sessao = sessao.filter(|s| sessao_existe(s));
    let pasta = std::fs::canonicalize(&pasta).map_err(|_| format!("A pasta '{pasta}' não existe"))?;
    if !pasta.is_dir() {
        return Err("O caminho do projeto não é uma pasta".into());
    }
    let claude = achar_claude()
        .ok_or("Não encontrei o Claude Code ('claude') neste computador. Instale-o e tente de novo.")?;

    // Lido do banco aqui no Rust: a interface não manda (nem adultera) as instruções, as skills e o time.
    let agentes = crate::brain::Brain::open_default().ok().and_then(|b| b.list_agents().ok()).unwrap_or_default();
    // `time--front` é o terminal de uma função; o resto é a conversa de um agente.
    let terminal = time::terminal::do_id(&agentes, &pet_id).map(|(a, papel)| (a.clone(), papel));
    if pet_id.contains("--") && terminal.is_none() {
        return Err("Essa função não tem terminal".into());
    }
    let (agente, funcao) = match terminal {
        Some((a, papel)) => (Some(a), Some(papel)),
        None => (agentes.into_iter().find(|a| a.id == pet_id), None),
    };

    let anexos = anexos.unwrap_or_default();
    let (texto, anexos_dir) = if anexos.is_empty() {
        (texto, None)
    } else {
        let dir = pasta_anexos(&app, &pet_id)?;
        let caminhos = salvar_anexos(&dir, &anexos)?;
        (texto_com_anexos(&texto, &caminhos), Some(dir))
    };

    let (tx, rx) = oneshot::channel();
    {
        let mut ativos = state.ativos.lock().await;
        if ativos.contains_key(&pet_id) {
            return Err("Este agente já está respondendo".into());
        }
        ativos.insert(pet_id.clone(), tx);
    }

    let projeto = nome_do_projeto(projeto.as_deref(), &pasta);
    // Junta no painel tudo o que esta mensagem fizer rodar.
    let pedido = format!("{pet_id}-{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis()));
    tauri::async_runtime::spawn(async move {
        let mut parada = Parada::nova(rx);
        let canal = Canal { tela: &pet_id, agente: &pet_id, autor: None, saida_base: 0, mudo: false };
        let final_ = if let Some((a, membros)) = agente.as_ref().and_then(|a| Some((a, a.team.as_deref()?))) {
            // O print pode ter vindo numa mensagem anterior à tarefa que o usa.
            let anexos_dir = anexos_dir.or_else(|| pasta_anexos(&app, &pet_id).ok().filter(|d| d.is_dir()));
            let time = time::Time {
                app: &app,
                tela: &pet_id,
                agente: a,
                membros,
                claude: &claude,
                pasta: &pasta,
                projeto: &projeto,
                anexos_dir: anexos_dir.as_deref(),
                conta: Default::default(),
                pedido: &pedido,
            };
            if let Some(papel) = &funcao {
                time.conversar(papel, &texto, sessao, &mut parada).await
            } else if time_completo == Some(true) {
                time.conduzir(&texto, sessao, &mut parada).await
            } else {
                time.conduzir_so(&texto, sessao, &mut parada).await
            }
        } else {
            let tarefa = abrir_tarefa(projeto.clone(), pet_id.clone(), sessao.clone(), pasta.clone(), pedido.clone()).await;
            // O papel do agente (modelo ou texto do usuário) vem depois das
            // regras do harness, que valem para todo agente.
            let prompt = match agente.as_ref().map(|a| a.instructions.trim()).filter(|i| !i.is_empty()) {
                Some(i) => format!("{INSTRUCOES_HARNESS}\n\n{i}"),
                None => INSTRUCOES_HARNESS.to_string(),
            };
            let rodada = Rodada {
                canal,
                papel: Papel::Sozinho,
                claude: &claude,
                pasta: &pasta,
                texto: &texto,
                sessao: sessao.as_deref(),
                anexos_dir: anexos_dir.as_deref(),
                projeto: &projeto,
                tarefa,
                prompt,
                pecas: agente.as_ref().and_then(|a| a.skills.as_deref()),
                modelo: None,
                teto: None,
                contexto_max: None,
            };
            let r = executar(&app, rodada, &mut parada).await;
            if let Some(t) = tarefa {
                fechar_tarefa(t, &r, pasta.clone()).await;
            }
            r.fim
        };
        // Libera o pet antes de avisar o fim, para a interface poder reenviar já.
        app.state::<AgentesState>().ativos.lock().await.remove(&pet_id);
        aprovacao::cancelar_do_pet(&app, &pet_id).await;
        emitir(&app, &canal, &final_);
    });
    Ok(())
}

#[tauri::command]
pub async fn pet_parar(app: AppHandle, state: State<'_, AgentesState>, pet_id: String) -> Result<(), String> {
    if let Some(tx) = state.ativos.lock().await.remove(&pet_id) {
        let _ = tx.send(());
    }
    aprovacao::cancelar_do_pet(&app, &pet_id).await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const PASTA: &str = "/home/x/proj";

    #[test]
    fn hook_de_retomada_so_em_sessao_nova_e_com_caminho_protegido() {
        let v: Value = serde_json::from_str(&config_hooks("/home/o'x/meu app/horlux", Papel::Sozinho)).unwrap();
        let h = &v["hooks"]["SessionStart"][0];
        assert_eq!(h["matcher"], "startup|clear|compact");
        assert_eq!(h["hooks"][0]["command"], r"'/home/o'\''x/meu app/horlux' retomada");
    }

    #[test]
    fn peso_soma_as_chamadas_e_so_para_entre_elas() {
        let inicio = |e: u64| json!({"type":"stream_event","session_id":"s1","event":{"type":"message_start","message":{"model":"claude-sonnet-5-5","usage":{"input_tokens":e,"cache_creation_input_tokens":100,"cache_creation":{"ephemeral_5m_input_tokens":20},"cache_read_input_tokens":1000,"output_tokens":1}}}}).to_string();
        let fim = json!({"type":"stream_event","event":{"type":"message_delta","usage":{"output_tokens":10}}}).to_string();
        let mut p = Peso::default();
        p.linha(&inicio(50));
        assert!(!p.entre_chamadas, "a primeira chamada não tem o que interromper");
        p.linha(&fim);
        assert_eq!((p.total(), p.entre_chamadas), (50 * 2 + 80 * 4 + 20 * 5 / 2 + 1000 / 10 + 10 * 10, false));
        p.linha(r#"{"type":"system","subtype":"compact_boundary"}"#);
        p.linha(&inicio(0));
        assert!(p.entre_chamadas && p.sessao.as_deref() == Some("s1"));
        assert_eq!(p.consumo, Consumo { entrada: 50, cache_gravado: 200, cache_lido: 2000, saida: 10, cache_5m: 40, chamadas: 2, resumos: 1, pico: 1150 });
        assert_eq!(p.modelo.as_deref(), Some("claude-sonnet-5-5"));
        let mut novo = Peso::default();
        novo.linha(&inicio(0).replace("claude-sonnet-5-5", "modelo-novo"));
        assert_eq!(novo.total(), 80 * 8 + 20 * 5 + 1000 / 5, "sem preço conhecido, conta como o Opus");
    }

    #[test]
    fn veredito_do_qa_vem_dos_campos() {
        let v = |q: &str, ids: Value| texto_do_veredito(&json!({ "type": "result", "structured_output": { "veredito": q, "tarefas": ids, "relatorio": "x.ts:3 falha" } }).to_string()).unwrap();
        assert_eq!(v("REPROVADO", json!([1, 12])), "REPROVADO T1, T12\n\nx.ts:3 falha");
        assert_eq!(v("REPROVADO", json!([])), "REPROVADO\n\nx.ts:3 falha");
        assert_eq!(v("APROVADO", json!([])), "APROVADO\n\nx.ts:3 falha");
        assert_eq!(v("DUVIDA", json!([])), "DUVIDA: x.ts:3 falha");
        assert_eq!(texto_do_veredito(r#"{"type":"result","result":"APROVADO"}"#), None);
        assert!(serde_json::from_str::<Value>(FORMATO_VEREDITO).is_ok());
    }

    #[test]
    fn plano_so_da_partida_se_foi_aceito() {
        let chama = |id: &str, extra: &str| format!(r#"{{"type":"assistant","message":{{"content":[{{"type":"tool_use","id":"{id}","name":"mcp__horlux__team_plan","input":{{"tasks":[]{extra}}}}}]}}}}"#);
        let volta = |id: &str, erro: bool| format!(r#"{{"type":"user","message":{{"content":[{{"type":"tool_result","tool_use_id":"{id}","is_error":{erro},"content":"x"}}]}}}}"#);
        let mut p = Partida::default();
        p.linha(&chama("a", ""));
        assert!(!p.iniciar, "ainda sem resposta");
        p.linha(&volta("a", true));
        assert!(!p.iniciar, "recusado");
        p.linha(&chama("b", ""));
        p.linha(&volta("b", false));
        assert!(p.iniciar);
        p.linha(&chama("c", r#","start":false"#));
        p.linha(&volta("c", false));
        assert!(!p.iniciar, "o último plano é o que vale");
    }

    #[test]
    fn fechamento_traz_a_resposta_e_os_tokens() {
        let l = r#"{"type":"result","result":"feito","usage":{"input_tokens":2,"cache_creation_input_tokens":30,"cache_read_input_tokens":400,"output_tokens":5}}"#;
        assert_eq!(fechamento(l), Some(("feito".into(), Consumo { entrada: 2, cache_gravado: 30, cache_lido: 400, saida: 5, ..Default::default() })));
        assert_eq!(fechamento(r#"{"type":"user"}"#), None);
    }

    #[test]
    fn consumo_da_sessao_conta_os_resumos_e_ignora_outro_modelo() {
        let l = r#"{"type":"result","usage":{"input_tokens":14},"modelUsage":{"claude-haiku-5-5":{"inputTokens":9,"outputTokens":9,"cacheReadInputTokens":9,"cacheCreationInputTokens":9},"claude-sonnet-5-6[1m]":{"inputTokens":19143,"outputTokens":2542,"cacheReadInputTokens":181139,"cacheCreationInputTokens":111315,"cacheCreationEphemeral5mInputTokens":111000}}}"#;
        assert_eq!(consumo_da_sessao(l, "claude-sonnet-5-6"), Some(Consumo { entrada: 19143, cache_gravado: 111315, cache_lido: 181139, saida: 2542, cache_5m: 111000, ..Default::default() }));
        assert_eq!(consumo_da_sessao(l, "claude-opus-5-6"), None);
        assert_eq!(consumo_da_sessao(r#"{"type":"result"}"#, "claude-sonnet-5-6"), None);
    }

    #[test]
    fn janela_do_haiku_fica_abaixo_da_faixa_cara() {
        assert_eq!(time::janela(Some("haiku")), 100_000);
        assert_eq!((time::janela(Some("sonnet")), time::janela(None)), (200_000, 200_000));
    }

    #[test]
    fn papeis_do_time_nao_abrem_subagentes_e_so_o_executor_escreve() {
        let ferramentas = |p| args_do_papel(p).iter().skip_while(|a| **a != "--tools").nth(1).copied().unwrap_or("");
        for p in [Papel::Orquestrador, Papel::Executor, Papel::Consultor, Papel::Mercado, Papel::Designer, Papel::Conferente, Papel::Dados, Papel::Papelada] {
            assert!(args_do_papel(p).contains(&"--strict-mcp-config"));
            assert!(!ferramentas(p).split(',').any(|f| matches!(f, "Agent" | "Task" | "Workflow")));
            assert!(!args_do_papel(p)[1].contains("work_approve"));
        }
        for p in [Papel::Orquestrador, Papel::Consultor, Papel::Mercado, Papel::Designer, Papel::Conferente, Papel::Dados] {
            assert!(!ferramentas(p).contains("Edit") && !ferramentas(p).contains("Write"));
        }
        assert!(!ferramentas(Papel::Orquestrador).contains("Bash") && !ferramentas(Papel::Consultor).contains("Bash") && !ferramentas(Papel::Designer).contains("Bash"));
        assert!(!args_do_papel(Papel::Designer)[1].contains("ref_save"), "guardar ref pede permissão");
        assert!(!args_do_papel(Papel::Mercado)[1].contains("evidence_save") && !ferramentas(Papel::Mercado).contains("Bash"), "abrir página pede permissão");
        assert_eq!(ferramentas(Papel::Papelada), "");
        assert_eq!(ferramentas(Papel::LeitorDeCodigo), "Read,Grep,Glob");
        assert!(args_do_papel(Papel::LeitorDeCodigo).contains(&"--strict-mcp-config") && !args_do_papel(Papel::LeitorDeCodigo)[1].contains("doc_write"));
        assert_eq!((ferramentas(Papel::LeitorDePergunta), args_do_papel(Papel::LeitorDePergunta)[1]), ("Read,Grep,Glob", "Read Grep Glob"), "nem documento nem cérebro");
        for p in [Papel::Entrevistador, Papel::Revisor, Papel::LeitorDeBuscas, Papel::LeitorDePaginas, Papel::LeitorDePergunta, Papel::LeitorDeCodigo, Papel::Executor, Papel::Consultor, Papel::Mercado, Papel::Designer, Papel::Conferente, Papel::Dados, Papel::Papelada] {
            assert!(e_membro(p));
        }
        // Estes já levam o próprio `--settings`, com o hook da retomada.
        assert!(!e_membro(Papel::Sozinho) && !e_membro(Papel::Orquestrador));
        assert_eq!(serde_json::from_str::<Value>(&config_do_membro(Papel::Dados, "h")).unwrap(), serde_json::from_str::<Value>(LIMITES_DO_MEMBRO).unwrap());
        for p in [Papel::Consultor, Papel::Mercado, Papel::Designer, Papel::Entrevistador, Papel::Conferente, Papel::Revisor, Papel::Executor, Papel::Solo] {
            assert!(config_do_membro(p, "/a b/horlux").contains("'/a b/horlux' porteiro"), "{p:?}");
            assert_eq!(config_do_membro(p, "h").contains("porteiro edita"), matches!(p, Papel::Executor | Papel::Solo), "{p:?}");
            assert!(ferramentas_travadas(p).contains("Read"), "{p:?}");
            assert!(args_do_papel(p)[1].contains("code_ask"), "{p:?}");
        }
        let leitor = config_do_membro(Papel::LeitorDePergunta, "h");
        assert!(leitor.contains("porteiro leitor") && leitor.contains("UserPromptSubmit") && ferramentas_travadas(Papel::LeitorDePergunta).is_empty(), "ele tem limite, mas não chega ao app");
        let maestro = config_hooks("h", Papel::Orquestrador);
        assert!(maestro.contains("porteiro") && maestro.contains("retomada") && !config_hooks("h", Papel::Sozinho).contains("porteiro"));
        for p in [Papel::Mercado, Papel::Designer] {
            let l = args_do_papel(p)[1];
            assert!(l.contains("web_find") && !l.contains("WebSearch") && !l.contains("web_read"), "buscar é livre, abrir página pergunta");
        }
        assert!(!args_do_papel(Papel::Sozinho).contains(&"--tools"));
    }

    #[tokio::test]
    async fn parada_pode_ser_consultada_de_novo_depois_de_acionada() {
        let (tx, rx) = oneshot::channel();
        let mut p = Parada::nova(rx);
        assert!(!p.parou());
        tx.send(()).unwrap();
        p.esperar().await;
        p.esperar().await;
        assert!(p.parou());
    }

    #[test]
    fn decidir_tarefa_nunca_e_liberado_de_antemao() {
        assert!(!FERRAMENTAS_LIBERADAS.split(' ').any(|f| f == aprovacao::SO_PESSOA));
    }

    #[test]
    fn delta_de_texto_vira_texto() {
        let l = r#"{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"Olá"}},"parent_tool_use_id":null}"#;
        assert_eq!(interpretar(l, PASTA), vec![Evento::Texto { texto: "Olá".into() }]);
    }

    #[test]
    fn delta_de_ferramenta_e_bloco_final_de_texto_sao_ignorados() {
        let a = r#"{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"input_json_delta","partial_json":"{"}}}"#;
        let b = r#"{"type":"assistant","message":{"content":[{"type":"text","text":"repetido"}]}}"#;
        assert!(interpretar(a, PASTA).is_empty());
        assert!(interpretar(b, PASTA).is_empty());
    }

    #[test]
    fn terminal_recebe_a_saida_do_comando_a_troca_e_o_erro() {
        let ve = |r: &str, bloco: &str| {
            let l = format!(r#"{{"type":"user","message":{{"content":[{{"type":"tool_result","tool_use_id":"t1",{bloco}}}]}},"tool_use_result":{r}}}"#);
            interpretar(&l, PASTA).into_iter().map(|e| match e { Evento::Saida { chave, texto } => { assert_eq!(chave, "t1"); texto } o => panic!("{o:?}") }).next()
        };
        assert_eq!(ve(r#"{"stdout":"oi","stderr":"ruim"}"#, r#""content":"oi""#).unwrap(), "oi\nruim");
        assert_eq!(ve(r#"{"structuredPatch":[{"lines":["-um","+dois"]}]}"#, r#""content":"ok""#).unwrap(), "-um\n+dois");
        assert_eq!(ve(r#"{"structuredPatch":[],"content":"a\nb"}"#, r#""content":"ok""#).unwrap(), "+a\n+b");
        assert_eq!(ve(r#""Error: Exit code 2""#, r#""is_error":true,"content":"Exit code 2\nnada""#).unwrap(), "Exit code 2\nnada");
        assert_eq!(ve(r#"{"type":"text","file":{"content":"segredo"}}"#, r#""content":"segredo""#), None);
        assert_eq!(ve(r#"{"stdout":"","stderr":""}"#, r#""content":"""#), None);
        let longo = format!(r#"{{"stdout":"{}fim","stderr":""}}"#, "x".repeat(SAIDA_MAX * 2));
        let t = ve(&longo, r#""content":"""#).unwrap();
        assert!(t.ends_with("fim") && t.chars().count() == SAIDA_MAX + 2);
    }

    #[test]
    fn uso_de_ferramenta_vira_atividade_com_caminho_relativo() {
        let l = r#"{"type":"assistant","message":{"content":[{"type":"tool_use","name":"Read","input":{"file_path":"/home/x/proj/src/a.rs"}}]}}"#;
        assert_eq!(interpretar(l, PASTA), vec![Evento::Atividade { texto: "Leu src/a.rs".into(), chave: None }]);
        let g = r#"{"type":"assistant","message":{"content":[{"type":"tool_use","name":"mcp__horlux__search","input":{}}]}}"#;
        assert_eq!(interpretar(g, PASTA), vec![Evento::Atividade { texto: "Consultou o cérebro (search)".into(), chave: None }]);
    }

    #[test]
    fn subagente_fica_de_fora() {
        let l = r#"{"type":"stream_event","parent_tool_use_id":"toolu_1","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"x"}}}"#;
        assert!(interpretar(l, PASTA).is_empty());
    }

    #[test]
    fn resultado_traz_sessao_erro_e_bloqueios() {
        let ok = r#"{"type":"result","subtype":"success","is_error":false,"session_id":"abc-123","result":"fim","permission_denials":[{"tool_name":"Write"},{"tool_name":"Bash"}]}"#;
        assert_eq!(
            interpretar(ok, PASTA),
            vec![Evento::Fim { sessao: Some("abc-123".into()), erro: None, bloqueios: vec!["Write".into(), "Bash".into()] }]
        );
        let ruim = r#"{"type":"result","subtype":"error_during_execution","is_error":true,"session_id":"abc","result":"falhou"}"#;
        assert_eq!(
            interpretar(ruim, PASTA),
            vec![Evento::Fim { sessao: Some("abc".into()), erro: Some("falhou".into()), bloqueios: vec![] }]
        );
    }

    fn se(tipo: &str, resto: &str) -> String {
        format!(r#"{{"type":"stream_event","event":{{"type":"{tipo}",{resto}}}}}"#)
    }

    fn uso(c: &mut Contagem, linha: &str) -> Option<u64> {
        c.linha(linha).into_iter().find_map(|e| match e {
            Evento::Uso { saida } => Some(saida),
            _ => None,
        })
    }

    fn contexto(c: &mut Contagem, linha: &str) -> Option<(u64, Option<u64>)> {
        c.linha(linha).into_iter().find_map(|e| match e {
            Evento::Contexto { usados, janela } => Some((usados, janela)),
            _ => None,
        })
    }

    #[test]
    fn tokens_somam_as_mensagens_do_turno_e_trocam_estimativa_por_real() {
        let mut c = Contagem::default();
        assert_eq!(uso(&mut c, &se("message_start", r#""message":{"usage":{"output_tokens":16}}"#)), Some(16));
        // 400 caracteres ≈ 100 tokens estimados, acima dos 16 iniciais.
        let delta = se("content_block_delta", &format!(r#""delta":{{"type":"text_delta","text":"{}"}}"#, "a".repeat(400)));
        assert_eq!(uso(&mut c, &delta), Some(100));
        // O real chega e vale mais que a estimativa.
        assert_eq!(uso(&mut c, &se("message_delta", r#""usage":{"output_tokens":54}"#)), Some(54));
        // Segunda mensagem soma por cima da primeira.
        assert_eq!(uso(&mut c, &se("message_start", r#""message":{"usage":{"output_tokens":44}}"#)), Some(98));
        assert_eq!(uso(&mut c, &se("message_delta", r#""usage":{"output_tokens":44}"#)), None);
        // O result confirma o total exato.
        assert_eq!(uso(&mut c, r#"{"type":"result","usage":{"output_tokens":98}}"#), None);
    }

    #[test]
    fn tokens_ignoram_subagente_e_lixo() {
        let mut c = Contagem::default();
        let sub = r#"{"type":"stream_event","parent_tool_use_id":"t1","event":{"type":"message_delta","usage":{"output_tokens":999}}}"#;
        assert!(c.linha(sub).is_empty());
        assert!(c.linha("não é json").is_empty());
        assert_eq!(uso(&mut c, r#"{"type":"result","usage":{"output_tokens":7}}"#), Some(7));
    }

    #[test]
    fn contexto_e_o_tamanho_da_ultima_chamada_e_a_janela_vem_no_fim() {
        let mut c = Contagem::default();
        let u1 = r#""message":{"usage":{"input_tokens":2,"cache_creation_input_tokens":9198,"cache_read_input_tokens":9012,"output_tokens":16}}"#;
        assert_eq!(contexto(&mut c, &se("message_start", u1)), Some((18228, None)));
        // A segunda chamada relê o cache: o contexto é o dela, não a soma das duas.
        let u2 = r#""message":{"usage":{"input_tokens":2,"cache_creation_input_tokens":2060,"cache_read_input_tokens":18210,"output_tokens":44}}"#;
        assert_eq!(contexto(&mut c, &se("message_start", u2)), Some((20316, None)));
        let fim = r#"{"type":"result","usage":{"output_tokens":98},"modelUsage":{"claude-sonnet-5-5":{"contextWindow":1000000}}}"#;
        assert_eq!(contexto(&mut c, fim), Some((20316, Some(1_000_000))));
    }

    #[test]
    fn contexto_sem_dados_de_entrada_nao_inventa_numero() {
        let mut c = Contagem::default();
        assert_eq!(contexto(&mut c, &se("message_delta", r#""usage":{"output_tokens":54}"#)), None);
    }

    #[test]
    fn limites_do_plano_vem_do_rate_limit_event() {
        let l = r#"{"type":"rate_limit_event","rate_limit_info":{"status":"allowed","unifiedWindows":{"five_hour":{"utilization":0.13,"resetsAt":1794186600},"seven_day":{"utilization":0.16,"resetsAt":1794531600}}}}"#;
        assert_eq!(
            interpretar(l, PASTA),
            vec![Evento::Limites {
                cinco_horas: Some(Janela { uso: 0.13, reinicia_em: 1794186600 }),
                sete_dias: Some(Janela { uso: 0.16, reinicia_em: 1794531600 }),
            }]
        );
        let v = serde_json::to_value(Envelope { pet_id: "x", autor: None, evento: &interpretar(l, PASTA)[0] }).unwrap();
        assert_eq!(v["cincoHoras"]["reiniciaEm"], 1794186600);
        // Só uma das janelas informada: a outra fica vazia, sem inventar valor.
        let uma = r#"{"type":"rate_limit_event","rate_limit_info":{"unifiedWindows":{"five_hour":{"utilization":0.5,"resetsAt":1}}}}"#;
        assert!(matches!(&interpretar(uma, PASTA)[0], Evento::Limites { sete_dias: None, .. }));
        assert!(interpretar(r#"{"type":"rate_limit_event","rate_limit_info":{}}"#, PASTA).is_empty());
    }

    #[test]
    fn lixo_nao_quebra() {
        assert!(interpretar("não é json", PASTA).is_empty());
        assert!(interpretar("{}", PASTA).is_empty());
    }

    #[test]
    fn evento_serializa_em_camel_case_para_a_interface() {
        let e = Evento::Fim { sessao: Some("s".into()), erro: None, bloqueios: vec![] };
        let v = serde_json::to_value(Envelope { pet_id: "orion", autor: None, evento: &e }).unwrap();
        assert_eq!(v["petId"], "orion");
        assert_eq!(v["tipo"], "fim");
        assert_eq!(v["sessao"], "s");
    }

    #[test]
    fn nome_de_anexo_nao_escapa_da_pasta() {
        assert_eq!(nome_seguro("../../etc/passwd"), "_.._etc_passwd");
        assert!(!nome_seguro("../x").contains('/'));
        assert_eq!(nome_seguro(".bashrc"), "bashrc");
        assert_eq!(nome_seguro(""), "arquivo");
    }

    #[test]
    fn anexos_sao_gravados_e_citados_no_texto() {
        let dir = std::env::temp_dir().join(format!("horlux-teste-anexos-{}", std::process::id()));
        let a = AnexoEntrada { nome: "foto 1.png".into(), dados: "aGVsbG8=".into() };
        let caminhos = salvar_anexos(&dir, &[a]).unwrap();
        assert_eq!(std::fs::read(&caminhos[0]).unwrap(), b"hello");
        assert!(caminhos[0].starts_with(&dir));
        let t = texto_com_anexos("veja", &caminhos);
        assert!(t.starts_with("veja") && t.contains(caminhos[0].to_str().unwrap()));
        assert_eq!(texto_com_anexos("oi", &[]), "oi");
        let ruim = AnexoEntrada { nome: "x".into(), dados: "###".into() };
        assert!(salvar_anexos(&dir, &[ruim]).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
