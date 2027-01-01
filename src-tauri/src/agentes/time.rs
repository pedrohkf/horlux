//! O motor do time. O orquestrador conversa e planeja (`team_plan`); daqui em
//! diante quem decide o próximo passo é este código, sem gastar token: pega a
//! próxima tarefa livre, abre uma sessão nova com o agente da área, confere a
//! prova e passa o recado adiante. No fim, o orquestrador recebe só o resumo.
//!
//! O que segura o gasto: um agente por vez, sessão nova a cada tarefa (quem
//! corrige volta à própria sessão), recado com teto, ferramentas só as do papel
//! e contexto com limite (`janela`).

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use tauri::{AppHandle, Manager};

use super::pontos;
use super::prova::{self, Conferencia};
use super::{abrir_tarefa, aprovacao, emitir, executar, fechar_tarefa, gravar_observacao, observador, sessao_existe, Canal, Evento, Papel, Parada, Resultado, Rodada, SEM_SINAL, TETO};
use crate::brain::contrato;
use crate::brain::db::{Agent, Brain};
use crate::brain::documentos::{CRU_CURTO, PAGINA};
use crate::brain::pesquisa::conferir_resposta;
use crate::brain::time::{id_do_membro, quem_faz, Membro, BUSCAS, CONTEXTO, DEVS, LEITOR, LEITURA, ORQUESTRADOR, PAGINAS, SOLO};
use crate::brain::trabalho::{Decision, Progress, Prova, WorkItem};

#[path = "contexto.rs"]
mod contexto;
#[path = "leitura.rs"]
pub mod leitura;
#[path = "solo.rs"]
mod solo;
#[path = "terminal.rs"]
pub mod terminal;

/// Quantas vezes o app pede a prova antes de desistir da tarefa.
const TENTATIVAS: usize = 3;
/// Quantas vezes o orquestrador pode mandar o time de volta numa mesma mensagem: parecer, código e correção.
const RODADAS: usize = 4;
/// Quantas vezes o mesmo QA pode reprovar numa mensagem antes de a pessoa entrar.
const REPROVACOES: usize = 3;
/// Quantas vezes o mesmo agente pode parar para perguntar numa tarefa. Depois, a dúvida vai para a pessoa.
const DUVIDAS: usize = 2;
/// Tarefas seguidas numa mensagem. Só um freio: o plano tem no máximo 12.
const TAREFAS: usize = 30;
/// Com a conversa deste tamanho (em tokens), o agente único grava o plano e segue em outra.
/// Ponto de partida, ainda não medido.
const CONVERSA_MAX: u64 = 120_000;
/// Quanto o time gasta numa mensagem antes de perguntar se continua, em milionésimos de dólar (ver
/// `Peso`). O pedido que mostrou o problema, com três tarefas, gastou US$ 2,28.
const GASTO: u64 = 3_000_000;
/// O mesmo para uma tarefa só. Pegaria o Front (0,84); a do PO (0,43) passaria.
const GASTO_TAREFA: u64 = 600_000;

/// O modelo padrão, das tarefas críticas e do Maestro, custa o dobro do Sonnet.
fn gasto_da_tarefa(padrao: bool) -> u64 {
    if padrao { 2 * GASTO_TAREFA } else { GASTO_TAREFA }
}

fn em_dolar(micros: u64) -> String {
    format!("US$ {:.2}", micros as f64 / 1e6).replace('.', ",")
}
/// Nos testes com o Claude de verdade dá para baixar o limite e ver a pausa.
fn gasto_inicial() -> u64 {
    let de_teste = if cfg!(test) { std::env::var("TIME_GASTO").ok() } else { None };
    de_teste.and_then(|g| g.parse().ok()).unwrap_or(GASTO)
}
/// Nos testes com o Claude de verdade dá para baixar e ver a troca de conversa.
fn conversa_max() -> u64 {
    let de_teste = if cfg!(test) { std::env::var("TIME_CONTEXTO").ok() } else { None };
    de_teste.and_then(|g| g.parse().ok()).unwrap_or(CONVERSA_MAX)
}
/// Quantas vezes tenta de novo quando a conexão ou o serviço falha, e quanto espera antes de cada uma.
const ESPERAS: &[u64] = &[15, 60];
/// O recado de um agente para o outro: cerca de 300 tokens.
const RECADO_MAX: usize = 1200;
/// O parecer de PO, TL, mercado, dados e QA: é o próprio trabalho deles, então cabe mais.
const PARECER_MAX: usize = 1900;
/// A janela do membro. O Claude Code resume a conversa uns 33 mil tokens antes do fim dela.
///
/// Resumir custa caro: relê tudo, escreve o resumo e grava o cache de novo, a 40 vezes o preço de
/// reler. Com 100 mil, três tarefas de um pedido resumiram 4 vezes. No Haiku é o contrário: pedido
/// acima de 100 mil tokens custa 5 vezes mais.
pub fn janela(modelo: Option<&str>) -> u64 {
    if modelo.is_some_and(|m| m.contains("haiku")) { 100_000 } else { 200_000 }
}

const PROMPT_ORQUESTRADOR: &str = include_str!("../brain/modelos/time-orquestrador.md");
const PROMPT_EXECUTOR: &str = include_str!("../brain/modelos/time-executor.md");
const PROMPT_SOLO: &str = include_str!("../brain/modelos/time-solo.md");
const PROMPT_APOIO: &str = include_str!("../brain/modelos/time-apoio.md");
const PROMPT_ANALISTA: &str = include_str!("../brain/modelos/time-analista.md");
const PROMPT_LEITOR: &str = include_str!("../brain/modelos/time-leitor.md");
const PROMPT_CONTEXTO: &str = include_str!("../brain/modelos/time-contexto.md");
const PROMPT_LEITURA: &str = include_str!("../brain/modelos/time-leitura.md");
const PROMPT_PAGINAS: &str = include_str!("../brain/modelos/time-paginas.md");
const PROMPT_BUSCAS: &str = include_str!("../brain/modelos/time-buscas.md");
/// Para quem escreve código e tem o `code_ask`.
const PERGUNTE_QUEM_EDITA: &str = "\n- Quem acha o código é o Leitor, não você. Comece por uma pergunta com code_ask: diga o que vai mudar (o logo no cabeçalho, a conta do desconto) e peça o arquivo, as linhas e quem mais usa aquilo. Junte numa pergunta só tudo o que o trabalho precisa: cada uma leva até um minuto. Com a resposta, abra com Read só o trecho apontado, com offset e limit, e edite; não procure de novo o que ele já achou.\n- Código que você só precisa entender, sem mudar: pergunte também, em vez de abrir. Nada do que ele lê pesa na sua conversa. Grep é para conferir um nome exato que você já conhece, não para explorar.\n- O app barra arquivo de código com mais de 150 linhas até você fazer a primeira pergunta da conversa. Depois, só em trechos de até 100 linhas e no máximo 800 do mesmo arquivo por mensagem, também por cat, head, tail e sed.";
/// Para o QA: a mudança é dele, o que está em volta pode vir do Leitor.
const PERGUNTE_QUEM_CONFERE: &str = "\n- O que a tarefa mudou, confira você mesmo: git diff e, em arquivo novo, trechos de até 80 linhas com Read. Para entender o código em volta (quem chama, onde mais a regra vale), pergunte ao Leitor com code_ask: ele lê e volta com a resposta e os trechos. A resposta dele é pista, não prova: aprovar ou reprovar depende do que você viu ou rodou. O app barra arquivo grande inteiro, também por cat, head, tail e sed, e mais de 400 linhas do mesmo arquivo grande por mensagem.";
/// Para quem tem o `web_find` e o `web_read`.
const LEIA_PELO_LEITOR: &str = "\n- Você escreve as buscas, escolhe as fontes e julga; quem busca e abre as páginas é o Leitor. Mande com web_find até 6 buscas de uma vez, com as palavras exatas, e o que quer descobrir: ele volta com os melhores links de cada uma e as palavras que o setor usa. Depois mande com web_read de 2 a 8 links de uma vez e diga o que procurar neles, com as palavras-chave. Ele volta com trechos literais que o app já conferiu na página. Mande só link que você escolheria abrir, não a lista toda da busca. WebSearch e WebFetch só são liberados quando o Leitor não consegue.";
/// Para quem tem o `code_ask`.
const PERGUNTE_AO_LEITOR: &str = "\n- Para saber como algo do projeto funciona, pergunte ao Leitor com code_ask antes de abrir arquivos: ele lê o código e volta com a resposta e os trechos, e nada do que ele abriu pesa na sua conversa. Cada pergunta leva até um minuto: junte o que é do mesmo assunto numa só, com os nomes que você já conhece. Espere a resposta antes de procurar por conta própria. O app já conferiu cada trecho que vem nela: não abra os mesmos arquivos para confirmar, e, se faltou algo, pergunte de novo. Quem julga é você: abra só o trecho curto que decide um risco de arquitetura, segurança ou concorrência. Arquivo de código com mais de 150 linhas o app só abre em trechos de até 80, e no máximo 240 do mesmo arquivo por mensagem.";

const CONTRATO_DO_BACK: &str = "\n\nCriou ou mudou rota: termine a resposta com o contrato de cada uma, fora das 10 linhas. O Front trabalha só por ele, sem abrir o seu código, então o JSON de retorno vai campo por campo, com o tipo e os valores possíveis. Mexeu nesses arquivos e nenhuma rota mudou: termine com \"CONTRATO: nenhum\". O formato, com uma linha em branco entre as rotas:\n\nCONTRATO:\nMÉTODO /caminho/completo · quem pode chamar\nFaz: a lógica em uma frase\nRecebe: corpo e query, se houver\nRetorna: código e JSON\nErros: código e nome de cada um";
const CONTRATO_NO_FRONT: &str = "\n- Se vier o contrato das rotas, trabalhe por ele: não abra o código do Back para conferir. Só abra se a resposta real não bater com o contrato ou se faltar um campo, e diga isso no fim.";

const REFS_DO_FRONT: &str = "\n- Tela nova ou mudança visual: antes de escrever, procure a ficha do assunto (search com project \"design\" e query \"Ref de design dashboard\", trocando o assunto) e leia só a que combina. A do projeto (ref:projeto:nome) vale mais que a geral, e o DESIGN.md vale mais que as duas. Abra a imagem só se a ficha não responder. Sem mudança visual, não procure.";

/// As skills do Designer são sempre estas: o trabalho dele depende delas, e a lista do time é de quem escreve código.
const PECAS_DO_MERCADO: &[&str] = &["mercado-pesquisa"];
const PECAS_DO_SOLO: &[&str] = &["papel-produto", "papel-arquitetura", "design-referencias", "design-planejar", "design-critica"];
const PECAS_DO_DESIGNER: &[&str] = &["design-referencias", PLANEJAR_TELA, "design-critica", "design-auditoria", "design-layout", "design-cores", "design-tipografia"];
/// Decidir a tela é do Designer: o Front recebe a decisão pronta.
const PLANEJAR_TELA: &str = "design-planejar";

/// Nome e trabalho de quem não escreve código.
const APOIO: &[(&str, &str, &str)] = &[
    ("po", "Product Owner", "Transforme o pedido em produto: o problema e para quem, o mínimo que valida a ideia, o que fica de fora e as histórias com critérios de aceite testáveis e prioridade (P0, P1, P2). Marque como suposição o que você supôs, incluindo quantos usuários e quanto volume. Não decida tecnologia. As regras do cliente chegam numeradas: cite os códigos, não as reescreva. Grave o escopo completo com doc_write e responda com o resumo."),
    ("tl", "Tech Lead", "Defina a solução mais simples que aguenta crescer cerca de 10 vezes: módulos e arquivos afetados, contratos (rotas, campos, erros), modelo de dados e riscos de segurança, escala e concorrência. Termine com a divisão em tarefas: uma camada em cada (back ou front), até uns 3 arquivos, a ordem e como provar. Decisão cara leva 2 ou 3 opções e a fonte. Nada de fila, cache ou serviço novo sem número que justifique. Diga em cada tarefa os códigos das regras que ela atende. Grave a arquitetura completa com doc_write, com as seções \"## Contratos\", \"## Back\" e \"## Front\", e responda com o resumo."),
    ("mercado", "analista de mercado", "Descubra se vale a pena construir, com provas e não com palpite. Antes de qualquer busca, abra a skill horlux:mercado-pesquisa com a ferramenta Skill e siga os passos dela: ela diz o que procurar, com que palavras e quantas buscas. Grave cada achado com evidence_save: o app abre a página e confere o trecho. Depois grave a pesquisa completa com doc_write; o app recusa se faltar um ângulo ou se um número estiver sem prova. A resposta final começa com \"Veredito: Construir\", \"Veredito: Testar antes\" ou \"Veredito: Não construir\", igual ao documento, e traz o motivo, até 3 pontos a favor e 3 contra com o link de cada um, quem já oferece e por quanto, o teste mais barato e o que você não sabe. Se a tarefa disser que é uma pergunta pontual, responda só ela, começando com \"Resposta:\", com o link e sem documento. Recomende, não decida."),
    ("designer", "Designer", "Decida o visual antes de o Front construir. Comece pelo DESIGN.md, pelos tokens do projeto e pelas fichas do assunto (search com project \"design\" e query \"Ref de design\" mais o assunto); eles são o ponto de partida. Siga a skill horlux:design-referencias. Onde uma skill manda perguntar à pessoa e esperar, encerre com a resposta: o Maestro leva e traz. Pediram opções: entregue de 3 a 5, numeradas e diferentes entre si, cada uma com nome, link, o que aproveitar e o que conflita com o app, e diga qual você escolheria; não salve nenhuma. No máximo 6 buscas e 5 páginas abertas. Pediram para guardar uma referência (opção escolhida, imagem ou link): escreva a ficha, salve com ref_save no projeto do time e responda com o nome exato dela e as decisões que o Front precisa seguir. Pediram para avaliar uma imagem: aponte os problemas do mais grave ao menos grave, com a correção. Página da web chega como texto: o que você não viu, marque como não visto. Você não escreve código."),
    ("dados", "analista de dados", "Responda à pergunta com SQL de leitura e entregue o número e o que ele diz, nunca as linhas. Use só `psql \"$DADOS_DATABASE_URL\" -c '...'`, com LIMIT ou agregação, sem SELECT * e com EXPLAIN antes de varrer tabela grande. Não consulte e-mail, documento, endereço, telefone, token nem IP. Nunca escreva no banco, não leia .env nem procure senha. Sem a variável ou sem conexão, responda BLOQUEADO: com o erro real."),
    ("qa", "QA independente", "Desconfie: confira rodando, não acreditando no recado do desenvolvedor. Leia as mudanças (git status e git diff; arquivo novo não aparece no diff, abra-o), rode o teste e o build do projeto e exercite cada critério, os casos de borda, a segurança (autorização, injeção, segredo exposto) e o que pode ter quebrado em volta. Aponte também exagero: abstração ou infraestrutura que o pedido não justifica. Não corrija nada e não mude o estado do git nem dos dados. Para subir o projeto, use uma porta livre, ponha limite de tempo no comando e encerre só o que você abriu: outros programas da pessoa podem estar rodando, e você não os chama nem os para. Se vieram regras (RN-01...), confira uma por uma e liste cada código com passou, falhou ou não deu para ver. A resposta final vai nos campos pedidos: veredito, tarefas (os números das que precisam voltar) e relatorio. Onde estas instruções dizem para começar com DÚVIDA: ou BLOQUEADO:, use o campo veredito. O app vê o que você rodou: não aceita APROVADO sem nada rodado nem com teste falhando. Se o recado avisa que testes antigos mudaram, veja no git diff se ficaram mais fracos; teste afrouxado para passar é reprovação. Achou um defeito: veja qual critério ele quebra, em vez de concluir que não é grave. Reprove só pelo que quebra um critério, perde dado, abre falha de segurança ou regride; o resto é observação. Em cada problema: arquivo:linha, como reproduzir e o que se esperava. O que você não conseguiu ver, como a tela, diga no relatorio; se for um critério inteiro, o veredito é BLOQUEADO."),
];

pub struct Time<'a> {
    pub app: &'a AppHandle,
    /// A conversa em que tudo aparece: a do time ou a do terminal de uma função.
    pub tela: &'a str,
    pub agente: &'a Agent,
    pub membros: &'a [Membro],
    pub claude: &'a Path,
    pub pasta: &'a Path,
    pub projeto: &'a str,
    pub anexos_dir: Option<&'a Path>,
    pub conta: Conta,
    /// Marca tudo o que esta mensagem fizer rodar, para o painel.
    pub pedido: &'a str,
}

/// O gasto da mensagem em curso e até onde a pessoa deixou ir.
pub struct Conta {
    gasto: AtomicU64,
    limite: AtomicU64,
}

impl Default for Conta {
    fn default() -> Self {
        Self { gasto: AtomicU64::new(0), limite: AtomicU64::new(gasto_inicial()) }
    }
}

impl Conta {
    fn resta(&self) -> u64 {
        self.limite.load(Relaxed).saturating_sub(self.gasto.load(Relaxed))
    }
}

/// A falha é do caminho, não do pedido: vale tentar de novo. Limite do plano não entra: só o tempo resolve.
fn passageira(erro: &str) -> bool {
    let e = erro.to_lowercase();
    let limite = ["usage limit", "limit reached", "hit your", "rate limit"].iter().any(|m| e.contains(m));
    !limite
        && (erro == SEM_SINAL
            || ["api error: 5", "overloaded", "internal server error", "econnreset", "econnrefused", "etimedout", "enotfound", "eai_again", "connection error", "fetch failed", "socket hang up", "request timed out", "network error"]
                .iter()
                .any(|m| e.contains(m)))
}

/// Como uma tarefa acabou.
enum Desfecho {
    Seguir,
    /// Falta a pessoa decidir: a fila para sem chamar o orquestrador.
    Parar,
    Interrompido,
    Falha(String),
}

fn cortar(s: &str, max: usize) -> String {
    let s = s.trim();
    if s.chars().count() <= max {
        return s.to_string();
    }
    format!("{}…", s.chars().take(max - 1).collect::<String>())
}

/// `proprio`: o texto que a pessoa pôs no lugar do nosso.
pub fn prompt_do_papel(papel: &str, proprio: Option<&str>, extra: &str) -> String {
    let base = match papel {
        _ if proprio.is_some() => proprio.unwrap_or_default().to_string(),
        ORQUESTRADOR => format!("{}\n{}", PROMPT_ORQUESTRADOR.trim(), usa_o_leitor(papel)),
        "front" => PROMPT_EXECUTOR.trim().replace("{AREA}", "front").replace("{CAMADA}", "telas, componentes e estilo") + &usa_o_leitor(papel) + REFS_DO_FRONT + CONTRATO_NO_FRONT,
        "back" => PROMPT_EXECUTOR.trim().replace("{AREA}", "back").replace("{CAMADA}", "API, banco e regras de negócio") + &usa_o_leitor(papel) + CONTRATO_DO_BACK,
        SOLO => format!("{}\n{}", PROMPT_SOLO.trim(), usa_o_leitor(papel)),
        "analista" => PROMPT_ANALISTA.trim().to_string(),
        LEITOR => PROMPT_LEITOR.trim().to_string(),
        CONTEXTO => PROMPT_CONTEXTO.trim().to_string(),
        LEITURA => PROMPT_LEITURA.trim().to_string(),
        PAGINAS => PROMPT_PAGINAS.trim().to_string(),
        BUSCAS => PROMPT_BUSCAS.trim().to_string(),
        p => {
            let (_, nome, trabalho) = APOIO.iter().find(|(id, ..)| *id == p).unwrap_or(&APOIO[0]);
            let leitor = usa_o_leitor(p);
            PROMPT_APOIO.trim().replace("{AREA}", nome).replace("{PAPEL}", &format!("{trabalho}{}", leitor.replacen('\n', "\n\n", 1)))
        }
    };
    match extra.trim() {
        "" => base,
        e => format!("{base}\n\n{e}"),
    }
}

/// Como este papel usa o Leitor. Vazio: não usa. `entrevista` é o Analista no terminal dele.
fn usa_o_leitor(papel: &str) -> String {
    let codigo = match papel {
        p if !leitura::pergunta_ao_leitor(p) => "",
        "qa" => PERGUNTE_QUEM_CONFERE,
        p if DEVS.contains(&p) || p == SOLO => PERGUNTE_QUEM_EDITA,
        _ => PERGUNTE_AO_LEITOR,
    };
    format!("{codigo}{}", if leitura::manda_paginas(papel) { LEIA_PELO_LEITOR } else { "" })
}

/// As skills que um papel carrega. Só quem escreve código leva as do time, e cada um as da própria área.
pub fn pecas_do_papel(agente: &Agent, papel: &str) -> Result<Vec<String>, String> {
    let fixas = |l: &[&str]| Ok(l.iter().map(|s| s.to_string()).collect());
    match papel {
        p if DEVS.contains(&p) => {
            let mut l = crate::skills::pecas_da_area(agente.skills.as_deref(), p)?;
            l.retain(|s| s != PLANEJAR_TELA);
            Ok(l)
        }
        // As do time inteiro que escreve código, mais os papéis. Só o nome e a descrição pesam até ele abrir uma.
        SOLO => {
            let mut l: Vec<String> = PECAS_DO_SOLO.iter().map(|s| s.to_string()).collect();
            for area in DEVS {
                l.extend(crate::skills::pecas_da_area(agente.skills.as_deref(), area)?);
            }
            let mut vistas = std::collections::HashSet::new();
            l.retain(|s| vistas.insert(s.clone()));
            Ok(l)
        }
        "designer" => fixas(PECAS_DO_DESIGNER),
        "mercado" => fixas(PECAS_DO_MERCADO),
        _ => Ok(vec![]),
    }
}

/// Tudo o que o executor recebe. `recados`: o que entregaram as tarefas de que esta depende.
fn pedido(w: &WorkItem, recados: &[WorkItem]) -> String {
    let mut t = format!("Tarefa T{}: {}", w.id, w.title);
    let mut parte = |rotulo: &str, v: &str| {
        if !v.trim().is_empty() {
            t.push_str(&format!("\n\n{rotulo}:\n{}", v.trim()));
        }
    };
    parte("O que fazer", &w.description);
    parte("Pronta quando", &w.acceptance);
    parte("Como provar", w.verify_command.as_deref().unwrap_or(""));
    parte("Observação", &w.next_step);
    for r in recados {
        parte(&format!("Recado da T{} ({})", r.id, r.title), &cortar_recado(&r.progress, recado_max(r.area.as_deref().unwrap_or(""))));
    }
    t
}

/// Corta só o texto livre: o contrato das rotas vai inteiro.
fn cortar_recado(recado: &str, max: usize) -> String {
    let (texto, rotas) = contrato::separar(recado);
    contrato::com_contrato(&cortar(texto, max), rotas.unwrap_or(""))
}

/// Algum destes arquivos define rota ou o formato dela?
fn mexeu_em_rota(pasta: &Path, editados: &[String]) -> bool {
    editados.iter().any(|a| contrato::define_rota(a, &std::fs::read_to_string(pasta.join(a)).unwrap_or_default()))
}

pub fn papel_de(papel: &str) -> Papel {
    match papel {
        ORQUESTRADOR => Papel::Orquestrador,
        SOLO => Papel::Solo,
        "back" | "front" => Papel::Executor,
        "qa" => Papel::Conferente,
        "dados" => Papel::Dados,
        "designer" => Papel::Designer,
        "mercado" => Papel::Mercado,
        "analista" | LEITOR => Papel::Papelada,
        CONTEXTO => Papel::LeitorDeCodigo,
        LEITURA => Papel::LeitorDePergunta,
        PAGINAS => Papel::LeitorDePaginas,
        BUSCAS => Papel::LeitorDeBuscas,
        _ => Papel::Consultor,
    }
}

fn recado_max(papel: &str) -> usize {
    if DEVS.contains(&papel) { RECADO_MAX } else { PARECER_MAX }
}

#[derive(Debug, PartialEq)]
enum Veredito {
    Aprovado,
    /// As tarefas citadas na primeira linha.
    Reprovado(Vec<i64>),
}

/// O veredito é a primeira linha da resposta do QA. `None`: ele não disse.
fn veredito(resposta: &str) -> Option<Veredito> {
    let linha = resposta.lines().map(|l| l.trim_matches(|c: char| c.is_whitespace() || matches!(c, '*' | '#' | '"'))).find(|l| !l.is_empty())?;
    // "APROVADO COM RESSALVAS" não é aprovado: sem veredito claro, o app pergunta de novo.
    if let Some(resto) = linha.strip_prefix("APROVADO") {
        return resto.chars().all(|c| !c.is_alphanumeric()).then_some(Veredito::Aprovado);
    }
    let resto = linha.strip_prefix("REPROVADO").filter(|r| !r.starts_with(char::is_alphanumeric))?;
    let ids = resto.split(|c: char| !c.is_ascii_alphanumeric()).filter_map(|p| p.strip_prefix('T')?.parse().ok()).collect();
    Some(Veredito::Reprovado(ids))
}

/// O que vem depois do sinal, quando a resposta começa com ele.
fn sinal<'t>(resposta: &'t str, marca: &str) -> Option<&'t str> {
    let r = resposta.trim_start_matches(|c: char| c.is_whitespace() || c == '*' || c == '#');
    Some(r.strip_prefix(marca)?.trim_start_matches(['*', ':', ' ']).trim())
}

fn bloqueio(resposta: &str) -> Option<&str> {
    sinal(resposta, "BLOQUEADO").map(|m| if m.is_empty() { "sem motivo" } else { m })
}

fn duvida(resposta: &str) -> Option<&str> {
    ["DÚVIDAS", "DÚVIDA", "DUVIDAS", "DUVIDA"].iter().find_map(|m| sinal(resposta, m)).filter(|d| !d.is_empty())
}

/// A resposta do Analista quando falta o cliente: o que perguntar a ele e o que já dá para dizer ao colega.
fn para_o_cliente(resposta: &str) -> Option<(String, String)> {
    let r = sinal(resposta, "PERGUNTAR AO CLIENTE")?;
    let (cliente, colega) = r.split_once("PARA O COLEGA").unwrap_or((r, ""));
    let limpo = |t: &str| t.trim_matches(|c: char| c.is_whitespace() || matches!(c, '*' | ':' | '#')).to_string();
    let cliente = limpo(cliente);
    let nada = cliente.to_lowercase().starts_with("nada novo");
    Some((if nada { String::new() } else { cliente }, limpo(colega)))
}

/// A resposta do Leitor só vale se apontar para algo que está mesmo nos documentos.
fn tem_prova(resposta: &str, documentos: &str) -> bool {
    if sinal(resposta, "NÃO ACHEI").is_some() || resposta.trim().is_empty() {
        return false;
    }
    let palavras = |t: &str| t.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    let base = palavras(documentos);
    let codigo = resposta
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
        .any(|p| crate::brain::documentos::TIPOS_DE_REGRA.iter().any(|t| p.starts_with(&format!("{t}-"))) && documentos.contains(&format!("{p}:")));
    codigo || resposta.split(['"', '“', '”']).skip(1).step_by(2).any(|q| q.chars().count() >= 8 && base.contains(&palavras(q)))
}

fn resumo(feitas: &[WorkItem]) -> String {
    let mut t = String::from("[Resultado do time, enviado pelo app]");
    for w in feitas {
        let area = w.area.as_deref().unwrap_or("");
        let situacao = match w.status.as_str() {
            "DONE" if area == "qa" => "o QA aprovou",
            "DONE" if !DEVS.contains(&area) => "parecer entregue",
            "DONE" => match w.closed_by.as_deref() {
                Some("harness") => "pronta, o app rodou a prova e ela passou",
                Some("pessoa") => "pronta, a pessoa aprovou",
                _ => "pronta, sem prova automática: vale o que o QA disser",
            },
            "BLOCKED" if area == "qa" && w.blocked_reason.as_deref().is_some_and(|m| m.starts_with("REPROVADO")) => "o QA REPROVOU e nenhuma tarefa voltou",
            "BLOCKED" => "parada",
            _ => "em aberto",
        };
        let texto = w.blocked_reason.as_deref().unwrap_or(&w.progress);
        t.push_str(&format!("\n\nT{} {} ({situacao}):\n{}", w.id, w.title, cortar_recado(texto, recado_max(area))));
    }
    t
}

/// O cérebro é síncrono e abre o próprio arquivo: fora da thread das tarefas.
async fn brain<T: Send + 'static>(f: impl FnOnce(&Brain) -> Result<T, crate::brain::BrainError> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(move || Brain::open_default().and_then(|b| f(&b)).map_err(|e| e.to_string()))
        .await
        .map_err(|e| e.to_string())?
}

impl Time<'_> {
    fn id(&self, papel: &str) -> String {
        id_do_membro(&self.agente.id, quem_faz(papel))
    }

    fn membro(&self, papel: &str) -> &Membro {
        self.membros.iter().find(|m| m.role == quem_faz(papel)).unwrap_or(&self.membros[0])
    }

    /// Linha de atividade na conversa do time.
    fn avisar(&self, papel: &str, texto: String) {
        emitir(self.app, &self.canal(&self.id(papel), 0), &Evento::Atividade { texto, chave: None });
    }

    fn canal<'b>(&'b self, id: &'b str, saida_base: u64) -> Canal<'b> {
        // O agente único não é um membro: quem fala é o próprio contato.
        Canal { tela: self.tela, agente: id, autor: Some(id).filter(|_| *id != self.id(SOLO)), saida_base, mudo: false }
    }

    async fn rodar(&self, papel: &str, texto: &str, sessao: Option<&str>, padrao: bool, saida: &mut u64, parada: &mut Parada) -> Resultado {
        let mut r = self.rodar_em(papel, texto, sessao, padrao, false, saida, parada).await;
        let usadas = std::mem::take(&mut r.atividade.ferramentas_prontas);
        if !usadas.is_empty() {
            let id = self.id(papel);
            if let Err(e) = brain(move |b| usadas.into_iter().try_for_each(|(f, ok)| b.count_tool_use(f, ok, &id))).await {
                eprintln!("cérebro: não contou o uso da ferramenta: {e}");
            }
        }
        r
    }

    /// Uma rodada até o fim: tenta de novo se a conexão cair e pergunta à pessoa se o gasto passar do limite.
    #[allow(clippy::too_many_arguments)]
    async fn rodar_em(&self, papel: &str, texto: &str, sessao: Option<&str>, padrao: bool, mudo: bool, saida: &mut u64, parada: &mut Parada) -> Resultado {
        let (mut agora, mut sessao) = (texto.to_string(), sessao.map(String::from));
        let (mut conferencia, mut iniciar, mut quedas) = (Conferencia::default(), false, 0);
        let passo = if papel == SOLO || self.em_terminal() { u64::MAX / 2 } else { gasto_da_tarefa(padrao) }; // a entrega inteira: vale o limite da mensagem
        let (mut nesta, mut limite) = (0, passo);
        loop {
            let parar = if self.conta.resta() == 0 {
                !self.continuar_gastando(papel, None, parada).await
            } else if nesta >= limite {
                limite = nesta + passo;
                !self.continuar_gastando(papel, Some((nesta, passo)), parada).await
            } else {
                false
            };
            if parar {
                let erro = if parada.parou() { "Interrompido" } else { "Parei no limite de gasto. Mande \"continua\" para seguir de onde parou" };
                return Resultado { iniciar, conferencia, ..Evento::Fim { sessao, erro: Some(erro.into()), bloqueios: vec![] }.into() };
            }
            let mut r = self.uma_vez(papel, &agora, sessao.as_deref(), padrao, mudo, limite.saturating_sub(nesta), saida, parada).await;
            self.conta.gasto.fetch_add(r.peso, Relaxed);
            nesta += r.peso;
            // O que ele fez antes da queda também conta.
            conferencia.somar(std::mem::take(&mut r.conferencia));
            iniciar |= r.iniciar;
            (r.conferencia, r.iniciar) = (conferencia.clone(), iniciar);
            let porque = match &r.fim {
                _ if parada.parou() => return r,
                Evento::Fim { erro: Some(e), .. } | Evento::Erro { mensagem: e } if e == TETO => "Pausei você por causa do gasto, e a pessoa mandou seguir.",
                Evento::Fim { erro: Some(e), .. } | Evento::Erro { mensagem: e } if quedas < ESPERAS.len() && passageira(e) => {
                    let espera = ESPERAS[quedas];
                    quedas += 1;
                    self.avisar(papel, format!("Caiu ({}). Tento de novo em {espera} segundos", cortar(e, 120)));
                    tokio::select! {
                        _ = tokio::time::sleep(std::time::Duration::from_secs(espera)) => {}
                        _ = parada.esperar() => return Evento::Fim { sessao: None, erro: Some("Interrompido".into()), bloqueios: vec![] }.into(),
                    }
                    "A conexão caiu no meio."
                }
                _ => return r,
            };
            // Sem sessão para retomar, começa de novo com o mesmo pedido.
            if let Some(s) = r.sessao_vista.filter(|s| sessao_existe(s)) {
                sessao = Some(s);
                agora = format!("{porque} Continue de onde parou, sem repetir o que já está feito. O pedido era:\n\n{texto}");
            }
        }
    }

    /// O gasto chegou ao limite: a pessoa decide se segue por mais um tanto. `tarefa`: o que esta
    /// tarefa gastou e quanto mais ela ganha; sem ela, a pergunta é sobre a mensagem inteira.
    async fn continuar_gastando(&self, papel: &str, tarefa: Option<(u64, u64)>, parada: &mut Parada) -> bool {
        let (quem, gasto, mais, titulo) = match tarefa {
            Some((g, m)) => (self.membro(papel).name.as_str(), g, m, "Continuar gastando nesta tarefa"),
            None if self.em_terminal() => (self.membro(papel).name.as_str(), self.conta.gasto.load(Relaxed), GASTO, "Continuar gastando nesta mensagem"),
            None => ("O time", self.conta.gasto.load(Relaxed), GASTO, "Continuar gastando nesta mensagem"),
        };
        let detalhe = format!(
            "{quem} já gastou {} {}, a preço de tabela da API (no plano mensal você não paga isso, mas consome o limite de uso). O que está pronto fica guardado.\n\nPermitir: segue, e pergunto de novo depois de mais {}.\nNegar: para aqui.",
            em_dolar(gasto),
            if tarefa.is_some() { "nesta tarefa" } else { "nesta mensagem" },
            em_dolar(mais)
        );
        let id = self.id(papel);
        let sim = aprovacao::perguntar(self.app, &self.canal(&id, 0), aprovacao::SO_PESSOA, titulo.into(), Some(detalhe), parada.esperar()).await;
        if sim && tarefa.is_none() {
            self.conta.limite.store(self.conta.gasto.load(Relaxed) + GASTO, Relaxed);
        }
        sim && !parada.parou()
    }

    #[allow(clippy::too_many_arguments)]
    async fn uma_vez(&self, papel: &str, texto: &str, sessao: Option<&str>, padrao: bool, mudo: bool, teto: u64, saida: &mut u64, parada: &mut Parada) -> Resultado {
        let id = self.id(papel);
        let m = self.membro(papel);
        let pecas = match pecas_do_papel(self.agente, papel) {
            Ok(l) => l,
            Err(mensagem) => return Evento::Erro { mensagem }.into(),
        };
        // O que o Leitor faz para um colega é igual nos dois casos, e tem texto só do app.
        let para_colega = [CONTEXTO, LEITURA, PAGINAS, BUSCAS].contains(&papel);
        let direto = self.em_terminal() && !para_colega;
        let prompt = if direto {
            terminal::prompt(papel, &m.name, m.prompt.as_deref(), &self.agente.instructions)
        } else {
            prompt_do_papel(papel, m.prompt.as_deref().filter(|_| papel != SOLO && !para_colega), &self.agente.instructions)
        };
        let tarefa = abrir_tarefa(self.projeto.into(), id.clone(), sessao.map(Into::into), self.pasta.into(), self.pedido.into()).await;
        if let (Some(t), true) = (tarefa, self.em_terminal()) {
            let _ = brain(move |b| b.detach_task(t)).await;
        }
        let base = *saida;
        let rodada = executar(
            self.app,
            Rodada {
                canal: Canal { mudo, ..self.canal(&id, base) },
                papel: if direto { terminal::papel(papel) } else { papel_de(papel) },
                claude: self.claude,
                pasta: self.pasta,
                texto,
                sessao,
                anexos_dir: self.anexos_dir,
                projeto: self.projeto,
                tarefa,
                prompt,
                pecas: Some(&pecas),
                modelo: m.model.as_deref().filter(|_| !padrao),
                teto: Some(self.conta.resta().min(teto)),
                contexto_max: (papel == SOLO && !texto.contains(solo::GUARDAR)).then(conversa_max),
            },
            parada,
        );
        // No time, o Analista só vê a papelada do cliente; no terminal dele, lê o projeto.
        let funcao = if direto && papel == "analista" { "entrevista" } else { papel };
        let (mut r, do_leitor) = if !usa_o_leitor(funcao).is_empty() { self.com_leitor(if papel == SOLO { "" } else { &id }, rodada, base).await } else { (rodada.await, 0) };
        *saida += r.consumo.saida + do_leitor;
        if let Some(t) = tarefa {
            fechar_tarefa(t, &r, self.pasta.into()).await;
            // O time pode ter passado uma tarefa a este membro enquanto o terminal trabalhava.
            if self.em_terminal() {
                let _ = brain(move |b| b.detach_task(t)).await;
            }
        }
        r.tarefa = tarefa;
        r
    }

    /// Uma mensagem da pessoa, do começo ao fim. Devolve o evento final da conversa.
    pub async fn conduzir(&self, texto: &str, sessao: Option<String>, parada: &mut Parada) -> Evento {
        let mut saida = 0;
        let sessao = self.sessao_do_modo(false, sessao).await;
        // Um erro, uma parada ou o app fechado no meio: o orquestrador ainda não soube do que ficou pronto.
        let (projeto, orq) = (self.projeto.to_string(), self.id(ORQUESTRADOR));
        let novidades = brain(move |b| b.unseen_work(&projeto, &orq)).await.unwrap_or_default();
        let pedido = texto;
        let mut texto = if novidades.is_empty() { texto.to_string() } else { format!("{texto}\n\nDesde a sua última resposta, antes desta mensagem:\n{}", resumo(&novidades)) };
        if sessao.is_none() {
            if let Some(m) = self.memoria(ORQUESTRADOR, pedido, true).await {
                texto.push_str(&format!("\n\n{m}"));
            }
            // Ele pergunta ao Leitor, como o TL. O mapa só volta para comparar os dois jeitos.
            if leitura::desligado() {
                texto = self.com_mapa(texto, pedido, &mut saida, parada).await;
            }
        }
        let mut r = self.rodar(ORQUESTRADOR, &texto, sessao.as_deref(), true, &mut saida, parada).await;
        let mut sessao = sessao;
        for rodada in 0..RODADAS {
            let ok = matches!(&r.fim, Evento::Fim { erro: None, .. });
            if let Evento::Fim { sessao: Some(s), .. } = &r.fim {
                sessao = Some(s.clone());
            }
            if !ok || !r.iniciar {
                return r.fim;
            }
            let mut feitas = vec![];
            let fim = |erro: Option<String>| Evento::Fim { sessao: sessao.clone(), erro, bloqueios: vec![] };
            match self.fila(&mut feitas, &mut saida, parada).await {
                Desfecho::Interrompido => return fim(Some("Interrompido".into())),
                Desfecho::Falha(e) => {
                    self.avisar(ORQUESTRADOR, "O que já ficou pronto está guardado. Mande \"continua\" para seguir de onde parou".into());
                    return fim(Some(e));
                }
                Desfecho::Parar => return fim(None),
                Desfecho::Seguir if feitas.is_empty() => return fim(None),
                Desfecho::Seguir => {}
            }
            let mut volta = resumo(&feitas);
            if rodada + 1 == RODADAS {
                volta.push_str("\n\nO time não volta a rodar nesta mensagem. Diga à pessoa onde parou.");
            }
            r = self.rodar(ORQUESTRADOR, &volta, sessao.as_deref(), true, &mut saida, parada).await;
        }
        r.fim
    }

    /// Faz as tarefas livres, uma de cada vez, até acabar ou precisar de alguém.
    async fn fila(&self, feitas: &mut Vec<WorkItem>, saida: &mut u64, parada: &mut Parada) -> Desfecho {
        // Uma tarefa pode voltar (o QA reprovou): entra uma vez só, com o estado do fim.
        let mut ids: Vec<i64> = vec![];
        let mut reprovacoes: HashMap<i64, usize> = HashMap::new();
        for _ in 0..TAREFAS {
            if parada.parou() {
                return Desfecho::Interrompido;
            }
            let (projeto, orq, membros) = (self.projeto.to_string(), self.id(ORQUESTRADOR), self.membros[1..].iter().map(|m| self.id(&m.role)).collect::<Vec<_>>());
            let w = match brain(move |b| b.next_team_work(&projeto, &orq, &membros)).await {
                Ok(Some(w)) => w,
                Ok(None) => break,
                Err(e) => return Desfecho::Falha(e),
            };
            let id = w.id;
            let dono = self.id(w.area.as_deref().unwrap_or_default());
            if !ids.contains(&id) {
                ids.push(id);
            }
            match self.tarefa(w, &mut reprovacoes, saida, parada).await {
                Desfecho::Seguir => {}
                outro => {
                    // Interrompida ou com erro: volta à fila, para a próxima vez retomar.
                    let _ = brain(move |b| b.release_work(id, &dono)).await;
                    return outro;
                }
            }
        }
        match brain(move |b| ids.into_iter().map(|id| b.work_item(id)).collect()).await {
            Ok(l) => *feitas = l,
            Err(e) => return Desfecho::Falha(e),
        }
        Desfecho::Seguir
    }

    async fn perguntar(&self, papel: &str, verbo: &str, w: &WorkItem, parada: &mut Parada) -> Option<bool> {
        let (resumo, detalhe) = aprovacao::descrever_tarefa(verbo, w, "");
        let id = self.id(papel);
        let sim = aprovacao::perguntar(self.app, &self.canal(&id, 0), aprovacao::SO_PESSOA, resumo, Some(detalhe), parada.esperar()).await;
        (!parada.parou()).then_some(sim)
    }

    /// O app roda de novo, no fim, o comando que viu o agente rodar, e grava o resultado. `Ok(None)`: rodou.
    /// `Ok(Some(motivo))`: não deu para rodar aqui.
    async fn repetir(&self, papel: &str, id: i64, comando: &str, tentativa: Option<i64>, parada: &mut Parada) -> Result<(Option<String>, String), Desfecho> {
        self.avisar(ORQUESTRADOR, format!("O app está conferindo a T{id}: `{}`", cortar(comando, 200)));
        let (texto, erro) = match prova::rodar(comando, self.pasta, parada).await {
            prova::Rodada::Interrompido => return Err(Desfecho::Interrompido),
            prova::Rodada::NaoDeu(m) => return Ok((Some(cortar(&m, 300)), String::new())),
            prova::Rodada::Saiu { texto, erro } => (texto, erro),
        };
        let visto = observador::observar(comando, &texto, erro);
        let (Some(o), Some(t), Ok(dados)) = (visto, tentativa, self.app.path().app_data_dir()) else {
            return Ok((Some("sem como registrar o resultado".into()), texto));
        };
        let (projeto, quem, pasta) = (self.projeto.to_string(), self.id(papel), self.pasta.to_path_buf());
        // 0: os números a partir de 1 são dos comandos do agente.
        let gravar = tauri::async_runtime::spawn_blocking(move || gravar_observacao(dados, t, &projeto, &quem, &pasta, 0, &o));
        gravar.await.map_err(|e| Desfecho::Falha(e.to_string()))?;
        Ok((None, texto))
    }

    async fn testes(&self) -> std::collections::BTreeMap<String, u64> {
        let pasta = self.pasta.to_path_buf();
        tauri::async_runtime::spawn_blocking(move || prova::testes_do_projeto(&pasta)).await.unwrap_or_default()
    }

    /// Texto longo do cliente: o Leitor separa os fatos, uma página por sessão, antes de o Analista entrar.
    /// Se ele falhar, o Analista lê o original.
    async fn separar(&self, saida: &mut u64, parada: &mut Parada) -> Result<(), Desfecho> {
        let projeto = self.projeto.to_string();
        let longos = brain(move |b| b.pending_raw(&projeto)).await.map_err(Desfecho::Falha)?;
        for (id, _, total, _) in longos.into_iter().filter(|(_, _, n, fatos)| *n > CRU_CURTO && !fatos) {
            let paginas = total.div_ceil(PAGINA);
            self.avisar(LEITOR, format!("Separando os fatos do texto C{id} ({paginas} partes)"));
            for p in 0..paginas {
                let projeto = self.projeto.to_string();
                let (pagina, _) = brain(move |b| b.raw_page(&projeto, id, p * PAGINA)).await.map_err(Desfecho::Falha)?;
                let texto = format!("Parte {} de {paginas} do texto C{id} (use raw: {id}). Separe os fatos e grave com facts_save.\n\n<texto>\n{pagina}\n</texto>", p + 1);
                let r = self.rodar_em(LEITOR, &texto, None, false, true, saida, parada).await;
                if parada.parou() || !matches!(r.fim, Evento::Fim { erro: None, .. }) {
                    // Meio lido enganaria o Analista: ou tudo, ou o original.
                    brain(move |b| b.clear_facts(id)).await.map_err(Desfecho::Falha)?;
                    if parada.parou() {
                        return Err(Desfecho::Interrompido);
                    }
                    self.avisar(LEITOR, format!("Não consegui separar o C{id}: o Analista lê o original"));
                    break;
                }
            }
        }
        Ok(())
    }

    /// Regra citada pela tarefa que mudou e espera o sim da pessoa. `false`: ela não quis.
    async fn liberar_regras(&self, papel: &str, w: &WorkItem, parada: &mut Parada) -> Result<bool, Desfecho> {
        let (projeto, citadas) = (self.projeto.to_string(), crate::brain::documentos::codigos(&w.rules));
        let mudadas = brain(move |b| b.rules(&projeto)).await.map_err(Desfecho::Falha)?;
        for r in mudadas.into_iter().filter(|r| r.status == "DRAFT" && citadas.contains(&r.code)) {
            let detalhe = match &r.before {
                Some(antes) => format!("Antes: {antes}\n\nAgora: {}", r.text),
                None => r.text.clone(),
            };
            let id = self.id(papel);
            let resumo = format!("Aprovar a regra {}, que mudou", r.code);
            let sim = aprovacao::perguntar(self.app, &self.canal(&id, 0), aprovacao::SO_PESSOA, resumo, Some(detalhe), parada.esperar()).await;
            if parada.parou() {
                return Err(Desfecho::Interrompido);
            }
            if !sim {
                return Ok(false);
            }
            let rid = r.id;
            // A pessoa pode ter aprovado na tela enquanto o cartão esperava: aí não há mais rascunho.
            brain(move |b| match b.approve_rule(rid, None) {
                Err(e) if b.rule_status(rid)? != "APPROVED" => Err(e),
                _ => Ok(()),
            })
            .await
            .map_err(Desfecho::Falha)?;
        }
        Ok(true)
    }

    /// Leva a dúvida a quem sabe, com as palavras de quem perguntou: primeiro o Leitor, nos documentos
    /// que essa pessoa já pode ler; depois o Analista. `Ok(Err(motivo))`: só o cliente responde.
    async fn esclarecer(&self, papel: &str, w: &WorkItem, texto: &str, saida: &mut u64, parada: &mut Parada) -> Result<Result<String, String>, Desfecho> {
        let id = w.id;
        let (projeto, quem, pergunta, p, item) = (self.projeto.to_string(), papel.to_string(), texto.to_string(), papel.to_string(), w.clone());
        let (q, documentos) = brain(move |b| {
            let docs = b.readable_docs(&projeto, &p, &item.rules)?;
            Ok((b.ask(&projeto, id, &quem, &pergunta)?, docs))
        })
        .await
        .map_err(Desfecho::Falha)?;
        let nome = &self.membro(papel).name;
        let falhou = |r: &Resultado, parada: &mut Parada| match &r.fim {
            _ if parada.parou() => Some(Desfecho::Interrompido),
            Evento::Fim { erro: None, .. } => None,
            Evento::Fim { erro: Some(e), .. } | Evento::Erro { mensagem: e } => Some(Desfecho::Falha(e.clone())),
            _ => Some(Desfecho::Falha("O agente encerrou sem responder".into())),
        };
        let responder = |de: &'static str, resposta: String| async move {
            let r = resposta.clone();
            brain(move |b| b.answer(q, de, &r)).await.map_err(Desfecho::Falha)?;
            self.avisar(de, format!("Respondeu à dúvida da T{id}"));
            Ok::<_, Desfecho>(Ok(resposta))
        };

        if !documentos.is_empty() {
            self.avisar(papel, format!("Perguntou na T{id} a {}: {}", self.membro(LEITOR).name, cortar(texto, 300)));
            let pedido = format!("Dúvida de {nome}:\n{texto}\n\nDocumentos:\n{documentos}");
            let r = self.rodar(LEITOR, &pedido, None, false, saida, parada).await;
            // O Leitor é um atalho: se ele falhar, a dúvida segue para o Analista.
            if parada.parou() {
                return Err(Desfecho::Interrompido);
            }
            if falhou(&r, parada).is_none() && tem_prova(&r.resposta, &documentos) {
                return responder(LEITOR, cortar(&r.resposta, RECADO_MAX)).await;
            }
        }
        self.avisar(papel, format!("Perguntou na T{id} a {}: {}", self.membro("analista").name, cortar(texto, 300)));
        let projeto = self.projeto.to_string();
        let mesa = brain(move |b| b.analyst_desk(&projeto)).await.map_err(Desfecho::Falha)?;
        let pedido = format!("Dúvida de {nome}, na tarefa \"{}\":\n{texto}\n\n{mesa}", w.title);
        let r = self.rodar("analista", &pedido, None, false, saida, parada).await;
        if let Some(d) = falhou(&r, parada) {
            return Err(d);
        }
        if let Some((cliente, colega)) = para_o_cliente(&r.resposta).or_else(|| bloqueio(&r.resposta).map(|m| (texto.to_string(), m.to_string()))) {
            let (cliente, colega) = (cortar(&cliente, 1900), cortar(&colega, RECADO_MAX));
            let motivo = if cliente.is_empty() {
                cortar(&format!("Falta o cliente responder perguntas que já estão em Documentos. {colega}"), RECADO_MAX)
            } else {
                cortar(&format!("Falta o cliente responder (P{q}, em Documentos): {cliente}"), RECADO_MAX)
            };
            brain(move |b| if cliente.is_empty() { b.answer(q, "analista", &colega) } else { b.ask_client(q, &cliente, &colega) })
                .await
                .map_err(Desfecho::Falha)?;
            return Ok(Err(motivo));
        }
        responder("analista", cortar(&r.resposta, RECADO_MAX)).await
    }

    /// Uma tarefa, com a foto do projeto antes e depois se ela mexe em código.
    async fn tarefa(&self, w: WorkItem, reprovacoes: &mut HashMap<i64, usize>, saida: &mut u64, parada: &mut Parada) -> Desfecho {
        let (id, mut ponto) = (w.id, None);
        let d = self.fazer(w, &mut ponto, reprovacoes, saida, parada).await;
        if let Some(n) = ponto {
            let pasta = self.pasta.to_path_buf();
            let r = tauri::async_runtime::spawn_blocking(move || pontos::fechar(&pasta, id, n)).await;
            if let Ok(Err(e)) = r {
                eprintln!("ponto de retorno da T{id}: {e}");
            }
        }
        d
    }

    async fn fazer(&self, w: WorkItem, ponto: &mut Option<u32>, reprovacoes: &mut HashMap<i64, usize>, saida: &mut u64, parada: &mut Parada) -> Desfecho {
        let id = w.id;
        let papel = w.area.clone().unwrap_or_default();
        let membro = self.id(&papel);
        let nome = &self.membro(&papel).name;

        let dev = DEVS.contains(&papel.as_str());
        // Só antes da primeira vez: a volta para corrigir já foi autorizada.
        let ja_comecou = match brain(move |b| b.was_claimed(id)).await {
            Ok(s) => s,
            Err(e) => return Desfecho::Falha(e),
        };
        if dev && w.critical && !ja_comecou {
            match self.perguntar(ORQUESTRADOR, "Começar a tarefa crítica", &w, parada).await {
                None => return Desfecho::Interrompido,
                Some(false) => {
                    self.avisar(ORQUESTRADOR, format!("Parei antes da T{id}. Me diga o que mudar"));
                    return Desfecho::Parar;
                }
                Some(true) => {}
            }
        }
        // A regra pode ter mudado depois do plano.
        if dev {
            match self.liberar_regras("analista", &w, parada).await {
                Err(d) => return d,
                Ok(false) => {
                    self.avisar(ORQUESTRADOR, format!("Parei antes da T{id}: uma regra dela mudou e espera você em Documentos"));
                    return Desfecho::Parar;
                }
                Ok(true) => {}
            }
        }
        if papel == "analista" {
            if let Err(d) = self.separar(saida, parada).await {
                return d;
            }
        }
        let (m, p) = (membro.clone(), papel.clone());
        let assumida = brain(move |b| {
            let w = b.claim_work(id, &m, None)?;
            let mut mesa = b.desk(&p, &w)?;
            if let Some(r) = b.last_answer(id)? {
                mesa.push_str(&format!("\n\nO que o Analista já respondeu à sua última dúvida:\n{r}"));
            }
            Ok((w, b.handoffs(id)?, b.work_session(id, &m)?, mesa))
        });
        let (w, recados, anterior, mesa) = match assumida.await {
            Ok(t) => t,
            Err(e) => return Desfecho::Falha(e),
        };
        self.avisar(ORQUESTRADOR, format!("Passou a T{id} para {nome}: {}", w.title));

        // Voltou à tarefa: segue na sessão em que já estava.
        let mut sessao = anterior.filter(|s| sessao_existe(s));
        let mut texto = match &sessao {
            Some(_) if w.next_step.trim().is_empty() => format!("Continue a T{id} de onde parou."),
            Some(_) => format!("Volte à T{id}. {}", w.next_step),
            None => pedido(&w, &recados),
        };
        if papel == "qa" && sessao.is_some() {
            // Quem corrigiu mandou recado novo, e é nele que o app avisa de teste mexido.
            for r in &recados {
                texto.push_str(&format!("\n\nRecado da T{} ({}):\n{}", r.id, r.title, cortar_recado(&r.progress, RECADO_MAX)));
            }
        }
        if !mesa.is_empty() {
            texto.push_str(&format!("\n\n{mesa}"));
        }
        if papel == "qa" {
            let (pasta, ids) = (self.pasta.to_path_buf(), recados.iter().map(|r| r.id).collect::<Vec<_>>());
            let ver = move || ids.into_iter().flat_map(|i| pontos::comandos_de_diff(&pasta, i).into_iter().map(move |c| format!("- T{i}: `{c}`"))).collect::<Vec<_>>();
            let l = tauri::async_runtime::spawn_blocking(ver).await.unwrap_or_default();
            if !l.is_empty() {
                texto.push_str(&format!("\n\nSó o que cada tarefa mudou, arquivo novo incluído (o git diff comum mistura com o que a pessoa já tinha):\n{}", l.join("\n")));
            }
        }
        if dev {
            let pasta = self.pasta.to_path_buf();
            match tauri::async_runtime::spawn_blocking(move || pontos::abrir(&pasta, id)).await {
                Ok(Ok(n)) => *ponto = Some(n),
                Ok(Err(_)) => self.avisar(ORQUESTRADOR, format!("Sem ponto de retorno: não vou conseguir desfazer a T{id}. O projeto está num repositório git?")),
                Err(e) => return Desfecho::Falha(e.to_string()),
            }
        }
        let testes_antes = if dev { self.testes().await } else { Default::default() };
        let pesquisa = || {
            let projeto = self.projeto.to_string();
            brain(move |b| b.doc_stamp(&projeto, "mercado"))
        };
        let pesquisa_antes = if papel == "mercado" {
            match pesquisa().await {
                Ok(p) => p,
                Err(e) => return Desfecho::Falha(e),
            }
        } else {
            None
        };
        if sessao.is_none() && contexto::usa_mapa(&papel) {
            texto = self.com_mapa(texto, &pedido(&w, &recados), saida, parada).await;
        }
        let (mut conferencia, mut cobrado) = (Conferencia::default(), false);
        let (mut tentativa, mut duvidas) = (0, 0);
        // O contrato das rotas: o que já veio (também antes de o QA devolver), os arquivos que ele editou e a resposta que esperou pela cobrança.
        let (mut rotas, mut editados, mut antes_da_cobranca) = (contrato::separar(&w.progress).1.map(String::from), Vec::<String>::new(), None::<String>);
        let (mut disse_rotas, mut cobrou_rotas) = (false, false);
        loop {
            tentativa += 1;
            let mut r = self.rodar(&papel, &texto, sessao.as_deref(), w.critical, saida, parada).await;
            match r.fim {
                Evento::Fim { erro: None, sessao: s, .. } => sessao = s.or(sessao),
                Evento::Fim { erro: Some(e), .. } if e == "Interrompido" => return Desfecho::Interrompido,
                Evento::Fim { erro: Some(e), .. } | Evento::Erro { mensagem: e } => return Desfecho::Falha(e),
                _ => return Desfecho::Falha("O agente encerrou sem responder".into()),
            }
            conferencia.somar(r.conferencia);
            let m = membro.clone();
            if let Some(motivo) = bloqueio(&r.resposta) {
                let motivo = cortar(motivo, RECADO_MAX);
                self.avisar(&papel, format!("Parou na T{id}: precisa de ajuda"));
                return match brain(move |b| b.block_work(id, &m, &motivo)).await {
                    Ok(()) => Desfecho::Seguir,
                    Err(e) => Desfecho::Falha(e),
                };
            }
            if let Some(d) = duvida(&r.resposta).filter(|_| papel != "analista") {
                let d = cortar(d, 1900);
                duvidas += 1;
                let resolvida = if duvidas > DUVIDAS {
                    let (projeto, quem, texto) = (self.projeto.to_string(), papel.clone(), d.clone());
                    brain(move |b| {
                        let q = b.ask(&projeto, id, &quem, &texto)?;
                        b.ask_client(q, &texto, "")
                    })
                    .await
                    .map(|_| Err(cortar(&format!("Já perguntou {DUVIDAS} vezes e ainda falta (em Documentos): {d}"), RECADO_MAX)))
                    .map_err(Desfecho::Falha)
                } else {
                    self.esclarecer(&papel, &w, &d, saida, parada).await
                };
                let motivo = match resolvida {
                    Err(d) => return d,
                    Ok(Err(motivo)) => Some(motivo),
                    // PO e TL seguem com o rascunho; código, só com a regra aprovada.
                    Ok(Ok(resposta)) => match if dev || papel == "qa" { self.liberar_regras("analista", &w, parada).await } else { Ok(true) } {
                        Err(d) => return d,
                        Ok(false) => Some("A regra mudou por causa de uma dúvida e a pessoa ainda não aprovou o texto novo, em Documentos".to_string()),
                        Ok(true) => {
                            texto = format!("Resposta à sua dúvida:\n{resposta}\n\nContinue a T{id} de onde parou.");
                            None
                        }
                    },
                };
                match motivo {
                    // Sem sessão para retomar, ele recomeça com a tarefa inteira.
                    None => {
                        if sessao.is_none() {
                            texto = format!("{}\n\n{mesa}\n\n{texto}", pedido(&w, &recados));
                        }
                        // Perguntar não gasta tentativa.
                        tentativa -= 1;
                        continue;
                    }
                    Some(motivo) => {
                        self.avisar(&papel, format!("Parou na T{id}: falta uma resposta sua ou do cliente"));
                        return match brain(move |b| b.block_work(id, &m, &motivo)).await {
                            Ok(()) => Desfecho::Seguir,
                            Err(e) => Desfecho::Falha(e),
                        };
                    }
                }
            }
            if papel == "qa" {
                match veredito(&r.resposta) {
                    Some(Veredito::Reprovado(citadas)) => {
                        let vezes = reprovacoes.entry(id).or_default();
                        *vezes += 1;
                        let parar = *vezes >= REPROVACOES;
                        let (nota, m2) = (cortar(&r.resposta, PARECER_MAX), m.clone());
                        let voltam = match brain(move |b| b.reprove_work(id, &m2, &citadas, &nota, parar)).await {
                            Ok(v) => v,
                            Err(e) => return Desfecho::Falha(e),
                        };
                        if voltam.is_empty() {
                            // Nenhuma tarefa de dev por trás: para, e o Maestro decide quem corrige.
                            let nota = cortar(&r.resposta, PARECER_MAX);
                            self.avisar(&papel, format!("Reprovou na T{id}: o {} decide quem corrige", self.membro(ORQUESTRADOR).name));
                            return match brain(move |b| b.block_work(id, &m, &nota)).await {
                                Ok(()) => Desfecho::Seguir,
                                Err(e) => Desfecho::Falha(e),
                            };
                        } else {
                            let quais = voltam.iter().map(|t| format!("T{t}")).collect::<Vec<_>>().join(", ");
                            let depois = if parar { format!("{quais} parou depois de {REPROVACOES} reprovações") } else { format!("{quais} volta para corrigir") };
                            self.avisar(&papel, format!("Reprovou na T{id}: {depois}"));
                            return Desfecho::Seguir;
                        }
                    }
                    Some(Veredito::Aprovado) => {
                        if let Some(falta) = conferencia.falta() {
                            if !cobrado && sessao.is_some() {
                                cobrado = true;
                                texto = format!("O app não aceitou a aprovação da T{id}: você {falta}. Confira rodando e dê o veredito de novo. Se não der para rodar, o veredito é BLOQUEADO.");
                                continue;
                            }
                            // Pode ser uma falha antiga, que não é desta tarefa: quem decide é a pessoa.
                            match self.perguntar(&papel, &format!("O QA {falta}. Aceitar mesmo assim"), &w, parada).await {
                                None => return Desfecho::Interrompido,
                                Some(true) => {}
                                Some(false) => {
                                    self.avisar(&papel, format!("Parou na T{id}: você não aceitou a conferência"));
                                    let motivo = format!("O QA aprovou, mas {falta}, e a pessoa não aceitou");
                                    return match brain(move |b| b.block_work(id, &m, &motivo)).await {
                                        Ok(()) => Desfecho::Seguir,
                                        Err(e) => Desfecho::Falha(e),
                                    };
                                }
                            }
                        }
                    }
                    None if tentativa < TENTATIVAS && sessao.is_some() => {
                        texto = "Faltou o veredito. Repita a conclusão com o veredito APROVADO ou REPROVADO, sem meio-termo, e os números das tarefas que voltam.".into();
                        continue;
                    }
                    None => {
                        self.avisar(&papel, format!("Parou na T{id}: não deu um veredito"));
                        return match brain(move |b| b.block_work(id, &m, "O QA não deu um veredito")).await {
                            Ok(()) => Desfecho::Seguir,
                            Err(e) => Desfecho::Falha(e),
                        };
                    }
                }
            }
            if papel == "mercado" {
                let agora = match pesquisa().await {
                    Ok(p) => p.filter(|p| pesquisa_antes.as_ref() != Some(p)),
                    Err(e) => return Desfecho::Falha(e),
                };
                let pontual = w.description.to_lowercase().contains("pergunta pontual");
                if let Err(falta) = conferir_resposta(&r.resposta, agora.as_ref().map(|p| p.2.as_str()), pontual) {
                    if tentativa < TENTATIVAS && sessao.is_some() {
                        texto = format!("O app não aceitou a entrega da T{id}: {falta}. Corrija e repita a resposta final inteira.");
                        continue;
                    }
                    self.avisar(&papel, format!("Parou na T{id}: a pesquisa não passou na conferência"));
                    let motivo = format!("A pesquisa não passou na conferência do app: {falta}");
                    return match brain(move |b| b.block_work(id, &m, &motivo)).await {
                        Ok(()) => Desfecho::Seguir,
                        Err(e) => Desfecho::Falha(e),
                    };
                }
            }
            if !dev {
                let recado = cortar(&r.resposta, PARECER_MAX);
                return match brain(move |b| b.close_team_work(id, &m, &recado)).await {
                    Ok(()) => {
                        self.avisar(&papel, format!("Terminou a T{id}: {}", if papel == "qa" { "conferiu tudo" } else { "entregou o parecer" }));
                        Desfecho::Seguir
                    }
                    Err(e) => Desfecho::Falha(e),
                };
            }
            if papel == "back" {
                editados.extend(r.atividade.arquivos.iter().filter(|a| a.editado).map(|a| a.nome.clone()));
                let (texto_livre, veio) = contrato::da_resposta(&r.resposta);
                let texto_livre = texto_livre.to_string();
                let problema = match veio {
                    Some(Ok(c)) => {
                        // Numa correção ele pode mandar só a rota que mudou.
                        let junto = rotas.as_deref().map_or(Ok(c.clone()), |a| contrato::juntar(a, &c)).unwrap_or(c);
                        rotas = Some(junto);
                        disse_rotas = true;
                        r.resposta = texto_livre.clone();
                        None
                    }
                    Some(Err(e)) => Some(format!("O contrato das rotas da T{id} está incompleto:\n{e}")),
                    None if !disse_rotas && mexeu_em_rota(self.pasta, &editados) => Some(format!("Você mexeu em arquivo de rota e a T{id} veio sem o contrato, que é só o que o Front vai ver.")),
                    None => None,
                };
                if let Some(p) = problema {
                    if !cobrou_rotas && sessao.is_some() {
                        cobrou_rotas = true;
                        self.avisar(&papel, format!("Faltou o contrato das rotas na T{id}: o app pediu"));
                        antes_da_cobranca = Some(if texto_livre.is_empty() { r.resposta.clone() } else { texto_livre });
                        texto = format!("{p}\n\nNão mexa em nada. Responda só com o contrato, neste formato, ou com \"CONTRATO: nenhum\" se nenhuma rota mudou:\n\n{}", contrato::FORMATO);
                        // Não é uma tentativa: o trabalho dele já estava pronto.
                        tentativa -= 1;
                        continue;
                    }
                    self.avisar(&papel, format!("A T{id} ficou sem o contrato das rotas: o Front vai ter que abrir o código"));
                }
                // A resposta à cobrança é só o contrato: o recado é o de antes.
                if let Some(a) = antes_da_cobranca.take() {
                    r.resposta = a;
                }
            }
            // Por que a prova, mesmo tendo passado, não basta.
            let mut ressalvas: Vec<String> = vec![];
            if let Some(cmd) = &w.verify_command {
                let ver = || brain(move |b| b.work_proof(id));
                let (mut prova, visto) = match ver().await {
                    Ok(p) => p,
                    Err(e) => return Desfecho::Falha(e),
                };
                let mut falta = format!("O app não viu `{cmd}` passar. Corrija o que faltar e rode exatamente esse comando, sozinho.");
                if let (Prova::Passou | Prova::SemContagem, Some(visto)) = (prova, visto) {
                    // Ele pode ter editado depois de rodar: vale o que passa agora.
                    let comando = prova::comando_para_repetir(&visto, cmd);
                    match self.repetir(&papel, id, &comando, r.tarefa, parada).await {
                        Err(d) => return d,
                        Ok((Some(motivo), _)) => ressalvas.push(format!("não consegui repetir a prova ({motivo})")),
                        Ok((None, saida)) => {
                            prova = match ver().await {
                                Ok((p, _)) => p,
                                Err(e) => return Desfecho::Falha(e),
                            };
                            let n = saida.chars().count();
                            let fim: String = saida.chars().skip(n.saturating_sub(1500)).collect();
                            falta = format!(
                                "O app rodou `{comando}` na raiz do projeto, depois de você terminar, e não passou:\n\n{fim}\n\nCorrija e rode de novo exatamente `{cmd}`. Se ele precisa de outra pasta, rode `cd pasta && {cmd}`, com a pasta a partir da raiz."
                            );
                        }
                    }
                }
                match prova {
                    // Sem contagem de testes, rodar de novo não muda nada: segue para alguém conferir.
                    Prova::Passou | Prova::SemContagem => {}
                    Prova::Falta if tentativa < TENTATIVAS && sessao.is_some() => {
                        texto = falta;
                        continue;
                    }
                    Prova::Falta => {
                        let motivo = format!("O app não viu `{cmd}` passar em {tentativa} tentativas. Último recado: {}", cortar(&r.resposta, 600));
                        self.avisar(&papel, format!("Parou na T{id}: a prova não passou"));
                        return match brain(move |b| b.block_work(id, &m, &motivo)).await {
                            Ok(()) => Desfecho::Seguir,
                            Err(e) => Desfecho::Falha(e),
                        };
                    }
                }
            }
            let mexidos = prova::testes_mexidos(&testes_antes, &self.testes().await);
            if !mexidos.is_empty() {
                ressalvas.push(format!("testes que já existiam mudaram: {}", cortar(&mexidos.join(", "), 400)));
            }
            let confia = ressalvas.is_empty();
            // Na frente: o recado tem teto e o corte é no fim.
            let recado = if confia { r.resposta.clone() } else { format!("AVISO DO APP: {}.\n\n{}", ressalvas.join("; "), r.resposta.trim()) };
            let recado = contrato::com_contrato(&cortar(&recado, RECADO_MAX), rotas.as_deref().unwrap_or(""));
            if !confia {
                self.avisar(&papel, format!("Aviso do app na T{id}: {}", ressalvas.join("; ")));
            }
            let entregue = brain(move |b| {
                let w = b.deliver_work(id, &m, &Progress { progress: Some(&recado), ..Default::default() }, confia)?;
                // Quem confere é o QA que vem depois; não precisa parar a pessoa agora.
                let falta_qa = w.status != "DONE" && b.awaits_qa(id)?;
                if falta_qa {
                    b.close_team_work(id, &m, &recado)?;
                }
                Ok((w, falta_qa))
            })
            .await;
            let (w, falta_qa) = match entregue {
                Ok(t) => t,
                Err(e) => return Desfecho::Falha(e),
            };
            if falta_qa {
                self.avisar(&papel, format!("Terminou a T{id}: falta o QA conferir"));
                return Desfecho::Seguir;
            }
            if w.status == "DONE" {
                self.avisar(&papel, format!("Terminou a T{id}: o app rodou a prova e ela passou"));
                return Desfecho::Seguir;
            }
            // Sem comando que prove, quem confere é a pessoa.
            return match self.perguntar(&papel, "Aprovar como pronta", &w, parada).await {
                None => Desfecho::Interrompido,
                Some(true) => match brain(move |b| b.decide_work(id, Decision::Approve, None)).await {
                    Ok(_) => {
                        self.avisar(&papel, format!("Terminou a T{id}: você aprovou"));
                        Desfecho::Seguir
                    }
                    Err(e) => Desfecho::Falha(e),
                },
                Some(false) => {
                    self.avisar(&papel, format!("A T{id} ficou em revisão. Me diga o que falta"));
                    Desfecho::Parar
                }
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: i64, status: &str) -> WorkItem {
        WorkItem {
            id,
            project: "app".into(),
            goal_id: None,
            title: format!("tarefa {id}"),
            description: "faça".into(),
            acceptance: "funciona".into(),
            verify_command: Some("npm test".into()),
            status: status.into(),
            blocked_reason: None,
            progress: "rota POST /x pronta".into(),
            next_step: String::new(),
            priority: 3,
            assignee: None,
            branch: None,
            pr_url: None,
            area: Some("back".into()),
            critical: false,
            rules: String::new(),
            closed_by: Some("harness".into()),
        }
    }

    #[test]
    fn pedido_leva_a_tarefa_e_o_recado_com_teto() {
        let longo = WorkItem { progress: "a".repeat(9000), ..item(1, "DONE") };
        let p = pedido(&item(2, "DOING"), &[longo]);
        assert!(p.starts_with("Tarefa T2: tarefa 2") && p.contains("Como provar:\nnpm test") && p.contains("Recado da T1"));
        assert!(!p.contains("Observação"), "parte vazia não entra");
        assert!(p.chars().count() < RECADO_MAX + 300);
    }

    #[test]
    fn contrato_das_rotas_chega_inteiro_ao_front() {
        let rotas = format!("GET /x\nFaz: lista\nRetorna: 200 {}", "a".repeat(5000));
        let feita = WorkItem { progress: contrato::com_contrato(&"b".repeat(9000), &rotas), ..item(1, "DONE") };
        let p = pedido(&item(2, "DOING"), &[feita]);
        assert!(p.contains(&rotas) && !p.contains(&"b".repeat(RECADO_MAX)));
        assert!(prompt_do_papel("back", None, "").contains("CONTRATO:") && !prompt_do_papel("front", None, "").contains("CONTRATO:"));
        assert!(prompt_do_papel("front", None, "").contains("não abra o código do Back"));
    }

    #[test]
    fn bloqueio_so_quando_a_resposta_comeca_com_ele() {
        assert_eq!(bloqueio("BLOQUEADO: falta a rota"), Some("falta a rota"));
        assert_eq!(bloqueio("**BLOQUEADO:** falta a rota"), Some("falta a rota"));
        assert_eq!(bloqueio("BLOQUEADO"), Some("sem motivo"));
        assert_eq!(bloqueio("Pronto. Nada BLOQUEADO"), None);
    }

    #[test]
    fn duvida_e_sinal_proprio() {
        assert_eq!(duvida("**DÚVIDA:** quem aprova? (RN-03)"), Some("quem aprova? (RN-03)"));
        assert_eq!(duvida("DÚVIDAS:\n1. x"), Some("1. x"));
        assert_eq!(duvida("Fiquei com uma DÚVIDA: x"), None);
        assert_eq!(bloqueio("DÚVIDA: x"), None);
    }

    #[test]
    fn pergunta_ao_cliente_vai_sem_o_recado_interno() {
        let r = "**PERGUNTAR AO CLIENTE:**\n1. Quem cobre a gerente?\n\n**PARA O COLEGA:**\nO limite é a P1.";
        assert_eq!(para_o_cliente(r), Some(("1. Quem cobre a gerente?".into(), "O limite é a P1.".into())));
        assert_eq!(para_o_cliente("PERGUNTAR AO CLIENTE:\nnada novo\nPARA O COLEGA:\nVeja a P1"), Some((String::new(), "Veja a P1".into())));
        assert_eq!(para_o_cliente("PERGUNTAR AO CLIENTE: quem?"), Some(("quem?".into(), String::new())));
        assert_eq!(para_o_cliente("É a gerente (RN-02)."), None);
    }

    #[test]
    fn leitor_so_vale_com_prova_no_documento() {
        let docs = "RN-01: Só o gerente cancela pedido\n\nescopo\nEntrega só na capital";
        assert!(tem_prova("O gerente (RN-01).", docs));
        assert!(tem_prova("Sim: \"entrega só na  capital\".", docs));
        assert!(!tem_prova("O gerente (RN-07).", docs), "código que não existe");
        assert!(!tem_prova("RN-0", docs), "código pela metade");
        assert!(!tem_prova("O dono aprova.", docs) && !tem_prova("NÃO ACHEI (RN-01 não diz)", docs) && !tem_prova("", docs));
    }

    #[test]
    fn veredito_do_qa_e_a_primeira_linha() {
        assert_eq!(veredito("**APROVADO**\nT1 REPROVADO antes"), Some(Veredito::Aprovado));
        assert_eq!(veredito("\nREPROVADO T1, T1000002: falta validar"), Some(Veredito::Reprovado(vec![1, 1000002])));
        assert_eq!(veredito("REPROVADO"), Some(Veredito::Reprovado(vec![])));
        assert_eq!(veredito("Rodei tudo. APROVADO"), None);
        assert_eq!(veredito("APROVADO COM RESSALVAS: não rodei"), None);
        assert_eq!(veredito("APROVADO PARCIALMENTE"), None);
        assert_eq!(veredito("**APROVADO.**"), Some(Veredito::Aprovado));
    }

    #[test]
    fn tenta_de_novo_so_o_que_passa_sozinho() {
        for e in ["API Error: 529 {\"type\":\"overloaded_error\"}", "API Error: 500 Internal server error", "API Error: Connection error.", SEM_SINAL] {
            assert!(passageira(e), "{e}");
        }
        for e in ["You've hit your session limit · resets 3pm", "Claude AI usage limit reached|1798141800", "API Error: 400 prompt is too long", "Invalid API key", TETO, "Interrompido"] {
            assert!(!passageira(e), "{e}");
        }
    }

    #[test]
    fn a_conta_para_no_limite() {
        let c = Conta::default();
        assert_eq!(c.resta(), GASTO);
        c.gasto.fetch_add(GASTO + 5, Relaxed);
        assert_eq!(c.resta(), 0);
        assert!(gasto_da_tarefa(true) < GASTO && gasto_da_tarefa(false) < gasto_da_tarefa(true));
        assert_eq!(em_dolar(GASTO_TAREFA), "US$ 0,60");
    }

    #[test]
    fn todo_papel_tem_prompt_proprio() {
        for p in crate::brain::time::AREAS.iter().filter(|p| !DEVS.contains(p) && **p != "analista") {
            assert!(APOIO.iter().any(|(id, ..)| id == p), "{p}");
        }
        assert!(PECAS_DO_DESIGNER.iter().chain(PECAS_DO_MERCADO).all(|s| crate::skills::no_catalogo(s)));
    }

    #[test]
    fn resumo_diz_o_que_o_app_viu_e_o_que_parou() {
        let parada = WorkItem { blocked_reason: Some("falta a chave".into()), ..item(2, "BLOCKED") };
        let r = resumo(&[item(1, "DONE"), parada]);
        assert!(r.contains("T1 tarefa 1 (pronta, o app rodou a prova e ela passou):\nrota POST /x pronta"));
        assert!(r.contains("T2 tarefa 2 (parada):\nfalta a chave"));
        let qa = WorkItem { area: Some("qa".into()), blocked_reason: Some("REPROVADO\n\naceita vazio".into()), ..item(3, "BLOCKED") };
        let compila = WorkItem { closed_by: Some("time".into()), ..item(4, "DONE") };
        let r = resumo(&[qa, compila]);
        assert!(r.contains("o QA REPROVOU") && !r.contains("aprovou") && !r.contains("ela passou"), "{r}");
    }

    #[test]
    fn cada_papel_tem_o_seu_texto_sem_marcador_sobrando() {
        for p in std::iter::once(&ORQUESTRADOR).chain(crate::brain::time::AREAS).chain(&[LEITOR, SOLO, CONTEXTO, LEITURA, PAGINAS, BUSCAS]) {
            let t = prompt_do_papel(p, None, "Extra.");
            assert!(!t.contains('{') && t.ends_with("Extra."), "{p}");
            assert_eq!(t.contains("code_ask"), leitura::pergunta_ao_leitor(p), "{p}");
        }
    }
}
