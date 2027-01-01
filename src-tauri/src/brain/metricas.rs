//! Painel de métricas: quanto cada agente gasta, o que entrega e com que qualidade.
//! Só lê o que o app já observou; nenhum modelo opina aqui.
//!
//! O valor em dólar é o preço de tabela da API, calculado na leitura. Quem usa o
//! plano mensal não paga isso: serve para comparar agentes e tarefas entre si.

use std::collections::{BTreeMap, HashMap};

use rusqlite::{params, Transaction};
use serde::{Deserialize, Serialize};

use super::db::{Brain, BrainError};
use super::time::id_do_membro;

/// Abaixo disto não se julga um agente: duas tarefas ruins podem ser azar.
const AMOSTRA: usize = 3;
const EXECUCOES_MIN: usize = 5;
/// Uma tarefa é cara a partir de tantas vezes a mediana do mesmo papel.
const CARA: f64 = 3.0;
/// Com menos gasto que isto, porcentagem do gasto não diz nada.
const GASTO_MIN: f64 = 1.0;

/// Versão 16: o que o painel precisa e se perdia. Tudo aceita NULL porque um PC antigo envia a linha sem.
pub fn migrar_v16(tx: &Transaction) -> rusqlite::Result<()> {
    tx.execute_batch(
        "ALTER TABLE tasks ADD COLUMN model TEXT;
         ALTER TABLE tasks ADD COLUMN error TEXT;
         ALTER TABLE work_items ADD COLUMN reproved INTEGER;
         ALTER TABLE work_items ADD COLUMN rating INTEGER;",
    )
}

/// Versão 18: o que falta para comparar um pedido com outro. `request` junta as execuções de uma mensagem.
pub fn migrar_v18(tx: &Transaction) -> rusqlite::Result<()> {
    tx.execute_batch(
        "ALTER TABLE tasks ADD COLUMN tokens_cache_5m INTEGER;
         ALTER TABLE tasks ADD COLUMN calls INTEGER;
         ALTER TABLE tasks ADD COLUMN compactions INTEGER;
         ALTER TABLE tasks ADD COLUMN context_peak INTEGER;
         ALTER TABLE tasks ADD COLUMN request TEXT;",
    )
}

/// Versão 19: o que a execução fez com as ferramentas (`Atividade`, em JSON) e a opinião da pessoa sobre o pedido.
pub fn migrar_v19(tx: &Transaction) -> rusqlite::Result<()> {
    tx.execute_batch(
        "ALTER TABLE tasks ADD COLUMN activity TEXT;
         ALTER TABLE tasks ADD COLUMN request_rating INTEGER;",
    )
}

/// O que uma execução fez com as ferramentas. Ver `agentes::atividade`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Atividade {
    pub ferramentas: BTreeMap<String, i64>,
    pub buscas_repetidas: i64,
    pub arquivos: Vec<Arquivo>,
    /// Ferramentas guardadas que ele rodou, e se deu certo. Vira contagem na própria ferramenta.
    #[serde(skip)]
    pub ferramentas_prontas: Vec<(i64, bool)>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Arquivo {
    /// Caminho dentro do projeto.
    pub nome: String,
    pub leituras: i64,
    /// Vezes que o mesmo trecho foi lido de novo sem ter mudado.
    pub repetidas: i64,
    pub editado: bool,
    /// Foi editado ou citado no que o agente escreveu.
    pub no_resultado: bool,
}

/// Dólares por milhão de tokens: entrada, releitura de cache e saída. Gravar cache custa o dobro da
/// entrada quando ele vale 1 hora, e 1,25 vez quando vale 5 minutos.
/// Tabela da Anthropic de dezembro de 2026. A ordem importa: a versão mais específica vem antes.
const PRECOS: &[(&str, [f64; 3])] = &[
    ("fable-5-2", [8.0, 0.2, 40.0]),
    ("mythos-5-2", [8.0, 0.2, 40.0]),
    ("fable-5-1", [10.0, 0.25, 50.0]),
    ("mythos-5-1", [10.0, 0.25, 50.0]),
    ("fable-5", [10.0, 1.0, 50.0]),
    ("mythos-5", [10.0, 1.0, 50.0]),
    ("opus-5-6", [4.0, 0.2, 20.0]),
    ("opus-5-5", [4.0, 0.2, 20.0]),
    ("opus-5", [5.0, 0.5, 25.0]),
    ("opus-4-8", [5.0, 0.5, 25.0]),
    ("opus-4-7", [5.0, 0.5, 25.0]),
    ("opus-4-6", [5.0, 0.5, 25.0]),
    ("opus-4-5", [5.0, 0.5, 25.0]),
    ("opus-4", [15.0, 1.5, 75.0]),
    ("sonnet-5-6", [2.0, 0.1, 10.0]),
    ("sonnet-5-5", [2.0, 0.1, 10.0]),
    ("sonnet-5", [2.0, 0.2, 10.0]),
    ("sonnet-4", [3.0, 0.3, 15.0]),
    // Pedido acima de 100 mil tokens custa 5 vezes isto; aqui só se sabe o total da execução.
    ("haiku-5-5", [0.1, 0.01, 0.5]),
    ("haiku-4-5", [1.0, 0.1, 5.0]),
];

/// Tokens de uma execução: `[entrada, cache gravado, cache lido, saída, quanto do gravado vale 5 minutos]`.
/// Devolve os dólares de `[entrada, gravar, reler, escrever]`. `None`: modelo sem preço conhecido.
fn partes(modelo: &str, t: [i64; 5]) -> Option<[f64; 4]> {
    let [entrada, lido, saida] = PRECOS.iter().find(|(m, _)| modelo.contains(m))?.1;
    let [e, g, l, s, g5] = t.map(|n| n as f64);
    Some([e * entrada, (g - g5) * entrada * 2.0 + g5 * entrada * 1.25, l * lido, s * saida].map(|v| v / 1e6))
}

/// Os mesmos tokens de `partes`, num valor só.
pub fn custo(modelo: &str, t: [i64; 5]) -> Option<f64> {
    partes(modelo, t).map(|p| p.iter().sum())
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Painel {
    pub total: Total,
    /// O período de mesmo tamanho logo antes. `None` quando se olha tudo.
    pub antes: Option<Total>,
    pub dias: Vec<Dia>,
    pub agentes: Vec<LinhaAgente>,
    pub modelos: Vec<(String, f64)>,
    pub tarefas: Vec<Tarefa>,
    /// Do mais novo para o mais velho.
    pub pedidos: Vec<Pedido>,
    pub memoria: Memoria,
    pub avisos: Vec<Aviso>,
    pub projetos: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Total {
    pub gasto: f64,
    /// Foi para tarefa parada, cancelada ou desfeita, e para execução que falhou.
    pub perdido: f64,
    pub tokens: i64,
    pub execucoes: usize,
    pub falhas: usize,
    /// Execuções sem tokens guardados ou de modelo sem preço: ficam fora do gasto.
    pub sem_medicao: usize,
    pub entregues: usize,
    /// Entregues, paradas, canceladas e desfeitas.
    pub encerradas: usize,
    pub boas: usize,
    pub testes: usize,
    pub testes_falhos: usize,
}

/// Uma mensagem da pessoa e tudo o que ela fez rodar: a medida para comparar antes e depois de uma mudança.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Pedido {
    pub id: String,
    pub projeto: String,
    pub agente: String,
    /// O objetivo que o Maestro deu, quando houve plano.
    pub titulo: Option<String>,
    /// Hora do computador.
    pub em: String,
    /// Do começo da primeira execução ao fim da última.
    pub segundos: i64,
    pub execucoes: usize,
    pub falhas: usize,
    pub sem_medicao: usize,
    pub tarefas: usize,
    pub entregues: usize,
    pub gasto: f64,
    /// Dólares de `[entrada, gravar no cache, reler, escrever]`.
    pub partes: [f64; 4],
    /// Tokens, na mesma ordem.
    pub tokens: [i64; 4],
    /// Do que gravou no cache, quanto valia 5 minutos.
    pub cache_5m: i64,
    /// Estes três não existiam antes da versão 18. `None`: não medido.
    pub chamadas: Option<i64>,
    pub resumos: Option<i64>,
    pub pico: Option<i64>,
    pub agentes: Vec<ParteDoPedido>,
    /// `None`: nenhuma execução dele guardou o que fez.
    pub exploracao: Option<Exploracao>,
    pub qualidade: Qualidade,
}

/// Quanto o pedido explorou e quanto disso foi repetido.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Exploracao {
    pub ferramentas: BTreeMap<String, i64>,
    /// Arquivos diferentes do projeto que foram lidos.
    pub lidos: usize,
    /// Destes, os que foram editados ou citados no que os agentes escreveram. É o sinal mais perto
    /// de "precisava ler", mas não é prova: um arquivo pode ajudar sem ser citado.
    pub no_resultado: usize,
    pub leituras_repetidas: i64,
    pub buscas_repetidas: i64,
    /// Os mais repetidos: nome e vezes.
    pub repetidos: Vec<(String, i64)>,
    pub sem_uso: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Qualidade {
    /// O que a pessoa achou do pedido: 1 bom, -1 ruim.
    pub avaliacao: Option<i64>,
    /// Vezes que o QA devolveu.
    pub devolvidas: i64,
    /// Comandos de teste e build que o app viu, e quantos falhavam na última vez que rodaram.
    pub testes: usize,
    pub falhando: usize,
    /// Tarefas do pedido que terminaram paradas, canceladas ou desfeitas.
    pub nao_entregues: usize,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ParteDoPedido {
    pub id: String,
    pub nome: String,
    pub modelo: Option<String>,
    pub gasto: f64,
    pub tokens: [i64; 4],
    pub chamadas: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Dia {
    /// `AAAA-MM-DD`, no fuso do computador.
    pub dia: String,
    pub gasto: f64,
    pub execucoes: usize,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LinhaAgente {
    pub id: String,
    pub nome: String,
    pub cor: Option<String>,
    pub gasto: f64,
    pub tokens: i64,
    pub execucoes: usize,
    pub falhas: usize,
    pub sem_medicao: usize,
    pub segundos: i64,
    pub entregues: usize,
    pub encerradas: usize,
    pub boas: usize,
    pub ruins: usize,
    /// Tarefas que o QA devolveu ao menos uma vez.
    pub devolvidas: usize,
    /// Gasto no período dividido pelo que entregou.
    pub por_entrega: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Nota {
    Boa,
    Atencao,
    Ruim,
    Aberta,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Tarefa {
    pub id: i64,
    pub titulo: String,
    pub projeto: String,
    pub agente: String,
    pub nome: String,
    /// `entregue`, `parada`, `desfeita`, `cancelada`, `revisao` ou `andamento`.
    pub situacao: &'static str,
    pub nota: Nota,
    /// Por que a nota não é boa, uma frase cada.
    pub motivos: Vec<String>,
    /// `None`: nenhuma execução dela foi medida.
    pub gasto: Option<f64>,
    pub execucoes: usize,
    pub segundos: i64,
    pub devolvida: i64,
    /// O que a pessoa achou: 1 bom, -1 ruim.
    pub avaliacao: Option<i64>,
    pub em: String,
    #[serde(skip)]
    papel: String,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Memoria {
    pub ativas: i64,
    pub novas: i64,
    pub revisar: i64,
    /// Notas diferentes entregues a algum agente no período.
    pub usadas: i64,
    pub nunca_usadas: i64,
    pub uteis: i64,
    pub ruins: i64,
    /// Buscas do período e quantas não acharam nada. O registro não guarda o projeto: só sem filtro.
    pub buscas: Option<(i64, i64)>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Aviso {
    /// `ruim`, `atencao` ou `bom`.
    pub nivel: &'static str,
    pub titulo: String,
    pub texto: String,
}

struct Execucao {
    agente: String,
    item: Option<i64>,
    falhou: bool,
    erro: Option<String>,
    modelo: Option<String>,
    tokens: i64,
    custo: Option<f64>,
    segundos: i64,
    dia: String,
    atual: bool,
    /// No período logo antes deste.
    anterior: bool,
    projeto: String,
    /// `[entrada, gravado, lido, saída, gravado de 5 minutos]`.
    t: [i64; 5],
    chamadas: Option<i64>,
    resumos: Option<i64>,
    pico: Option<i64>,
    pedido: Option<String>,
    /// Segundos desde 1970.
    inicio: i64,
    em: String,
    objetivo: Option<String>,
    id: i64,
    atividade: Option<Atividade>,
    avaliacao: Option<i64>,
}

/// Num time, o agente de quem o membro faz parte.
fn dono(agente: &str) -> &str {
    agente.rsplit_once("--").map_or(agente, |(d, _)| d)
}

/// Antes da versão 18 a execução não dizia de que mensagem veio. Num time uma começa quando a
/// outra acaba: o que está colado, ou tem o mesmo objetivo (houve espera no meio), é do mesmo pedido.
const COLADO: i64 = 5;

/// Situação e devoluções do QA de cada tarefa.
type Situacoes = HashMap<i64, (String, i64)>;

/// Junta as execuções de um pedido, na ordem em que rodaram.
fn explorar(l: &[&Atividade]) -> Exploracao {
    let mut x = Exploracao::default();
    // Nome -> (vezes repetido, apareceu no resultado, foi lido).
    let mut arquivos: BTreeMap<&str, (i64, bool, bool)> = BTreeMap::new();
    let mut conhecidos: HashMap<&str, ()> = HashMap::new();
    for a in l {
        for (f, n) in &a.ferramentas {
            *x.ferramentas.entry(f.clone()).or_default() += n;
        }
        x.buscas_repetidas += a.buscas_repetidas;
        for f in &a.arquivos {
            let e = arquivos.entry(&f.nome).or_default();
            e.0 += f.repetidas;
            e.1 |= f.no_resultado;
            e.2 |= f.leituras > 0;
            // Outra execução deste pedido já tinha lido, e ninguém mudou desde então.
            if f.leituras > 0 && conhecidos.insert(&f.nome, ()).is_some() {
                e.0 += 1;
            }
            if f.editado {
                conhecidos.remove(f.nome.as_str());
            }
        }
    }
    for (nome, (vezes, usado, _)) in arquivos.into_iter().filter(|(_, a)| a.2) {
        x.lidos += 1;
        x.no_resultado += usado as usize;
        x.leituras_repetidas += vezes;
        if vezes > 0 {
            x.repetidos.push((nome.into(), vezes));
        }
        if !usado {
            x.sem_uso.push(nome.into());
        }
    }
    x.repetidos.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    x
}

fn por_pedido(execucoes: &[Execucao], nome: &dyn Fn(&str) -> String, situacao: &Situacoes, testes: &HashMap<i64, Vec<(String, bool)>>) -> Vec<Pedido> {
    let mut feito: HashMap<String, (Vec<&Atividade>, HashMap<&str, bool>)> = HashMap::new();
    let mut v: Vec<(Pedido, i64, i64, HashMap<i64, ()>)> = vec![];
    for e in execucoes {
        let fim = e.inicio + e.segundos;
        let i = v.iter().rposition(|(p, _, ate, _)| match &e.pedido {
            Some(id) => p.id == *id,
            None => p.id.starts_with("antigo-") && p.agente == dono(&e.agente) && p.projeto == e.projeto && (e.inicio <= ate + COLADO || (e.objetivo.is_some() && p.titulo == e.objetivo)),
        });
        let i = i.unwrap_or_else(|| {
            let id = e.pedido.clone().unwrap_or_else(|| format!("antigo-{}-{}", dono(&e.agente), e.inicio));
            v.push((Pedido { id, projeto: e.projeto.clone(), agente: dono(&e.agente).into(), em: e.em.clone(), ..Default::default() }, e.inicio, fim, HashMap::new()));
            v.len() - 1
        });
        let (p, de, ate, itens) = &mut v[i];
        *ate = fim.max(*ate);
        p.segundos = *ate - *de;
        p.execucoes += 1;
        p.falhas += e.falhou as usize;
        p.sem_medicao += e.custo.is_none() as usize;
        p.titulo = p.titulo.take().or_else(|| e.objetivo.clone());
        if let Some(t) = e.item.filter(|t| itens.insert(*t, ()).is_none()) {
            p.tarefas += 1;
            if let Some((s, devolvida)) = situacao.get(&t) {
                p.entregues += (s == "DONE") as usize;
                p.qualidade.nao_entregues += matches!(s.as_str(), "BLOCKED" | "CANCELLED") as usize;
                p.qualidade.devolvidas += devolvida;
            }
        }
        p.qualidade.avaliacao = e.avaliacao.or(p.qualidade.avaliacao);
        let f = feito.entry(p.id.clone()).or_default();
        f.0.extend(&e.atividade);
        // Vale a última vez que cada comando rodou.
        f.1.extend(testes.get(&e.id).into_iter().flatten().map(|(c, ok)| (c.as_str(), *ok)));
        let soma = |a: &mut Option<i64>, b: Option<i64>| {
            if let Some(b) = b {
                *a = Some(a.unwrap_or(0) + b);
            }
        };
        soma(&mut p.chamadas, e.chamadas);
        soma(&mut p.resumos, e.resumos);
        p.pico = p.pico.max(e.pico);
        p.cache_5m += e.t[4];
        let dolares = e.modelo.as_deref().and_then(|m| partes(m, e.t)).unwrap_or_default();
        let k = p.agentes.iter().position(|a| a.id == e.agente).unwrap_or_else(|| {
            p.agentes.push(ParteDoPedido { id: e.agente.clone(), nome: nome(&e.agente), ..Default::default() });
            p.agentes.len() - 1
        });
        let a = &mut p.agentes[k];
        a.modelo = e.modelo.clone().or(a.modelo.take());
        soma(&mut a.chamadas, e.chamadas);
        for n in 0..4 {
            p.partes[n] += dolares[n];
            p.gasto += dolares[n];
            p.tokens[n] += e.t[n];
            a.gasto += dolares[n];
            a.tokens[n] += e.t[n];
        }
    }
    let mut v: Vec<Pedido> = v.into_iter().map(|x| x.0).collect();
    for p in &mut v {
        p.agente = nome(&p.agente);
        if let Some((a, t)) = feito.get(&p.id) {
            p.exploracao = (!a.is_empty()).then(|| explorar(a));
            p.qualidade.testes = t.len();
            p.qualidade.falhando = t.values().filter(|ok| !**ok).count();
        }
        p.agentes.sort_by(|a, b| b.gasto.total_cmp(&a.gasto));
    }
    v.reverse();
    v
}

fn vezes(n: i64) -> String {
    if n == 1 { "1 vez".into() } else { format!("{n} vezes") }
}

fn dinheiro(v: f64) -> String {
    format!("US$ {v:.2}").replace('.', ",")
}

fn razao(v: f64) -> String {
    format!("{v:.1}").replace('.', ",")
}

fn cem(parte: f64, todo: f64) -> i64 {
    (parte / todo * 100.0).round() as i64
}

fn mediana(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    let m = v.len() / 2;
    if v.len() % 2 == 0 { (v[m - 1] + v[m]) / 2.0 } else { v[m] }
}

/// A nota de cada tarefa sai de fatos, e cada fato vira um motivo na tela.
fn avaliar(tarefas: &mut [Tarefa], avisadas: &HashMap<i64, bool>, paradas: &HashMap<i64, String>) {
    let custos: Vec<(i64, String, f64)> = tarefas.iter().filter(|t| t.nota != Nota::Aberta).filter_map(|t| Some((t.id, t.papel.clone(), t.gasto?))).collect();
    for t in tarefas.iter_mut().filter(|t| t.nota != Nota::Aberta) {
        let (mut ruim, mut m) = (false, vec![]);
        match t.situacao {
            "desfeita" => (ruim, m) = (true, vec!["Você desfez".to_string()]),
            "parada" => (ruim, m) = (true, vec![format!("Parou: {}", paradas.get(&t.id).map_or("sem motivo guardado", |s| s))]),
            "cancelada" => m.push("Foi cancelada".into()),
            _ => {}
        }
        if t.avaliacao == Some(-1) {
            ruim = true;
            m.push("Você achou ruim".into());
        }
        if t.devolvida > 0 {
            ruim |= t.devolvida > 1;
            m.push(format!("O QA devolveu {}", vezes(t.devolvida)));
        }
        if avisadas.get(&t.id) == Some(&true) {
            m.push("O app deixou um aviso na entrega".into());
        }
        let outras: Vec<f64> = custos.iter().filter(|(id, p, _)| *id != t.id && *p == t.papel).map(|c| c.2).collect();
        if let Some(g) = t.gasto.filter(|_| outras.len() > AMOSTRA) {
            let normal = mediana(outras);
            if normal > 0.0 && g >= CARA * normal {
                m.push(format!("Custou {} vezes o normal de {}", razao(g / normal), t.nome));
            }
        }
        let entregue = t.situacao == "entregue";
        t.nota = match () {
            // A palavra da pessoa vale mais que os sinais, mas só sobre o que foi entregue.
            _ if entregue && t.avaliacao == Some(1) => Nota::Boa,
            _ if ruim => Nota::Ruim,
            _ if !m.is_empty() => Nota::Atencao,
            _ => Nota::Boa,
        };
        t.motivos = m;
    }
}

fn avisar(p: &Painel, porque: &HashMap<String, String>, por_entrega_antes: &HashMap<String, (usize, f64)>, da_pessoa: &HashMap<String, usize>) -> Vec<Aviso> {
    let mut v = vec![];
    let mut a = |nivel, titulo: String, texto: String| v.push(Aviso { nivel, titulo, texto });
    let t = &p.total;
    for g in &p.agentes {
        let n = &g.nome;
        if g.encerradas >= AMOSTRA && g.entregues == 0 {
            a("ruim", format!("{n} não está entregando nada"), format!("Nenhuma das {} tarefas encerradas ficou pronta. Já gastou {}.", g.encerradas, dinheiro(g.gasto)));
        } else if g.encerradas >= AMOSTRA && g.boas == g.encerradas {
            a("bom", format!("{n} está indo bem"), format!("As {} tarefas encerradas ficaram boas, sem devolução.", g.encerradas));
        }
        if g.encerradas >= AMOSTRA && g.devolvidas * 10 >= g.encerradas * 4 {
            a("ruim", format!("O QA devolve muita coisa de {n}"), format!("{} de {} tarefas voltaram para corrigir. Vale descrever melhor a tarefa ou trocar o modelo.", g.devolvidas, g.encerradas));
        }
        if let Some(q) = da_pessoa.get(&g.id).filter(|q| **q >= 2) {
            a("ruim", format!("Você não gostou do resultado de {n}"), format!("Você marcou {q} tarefas como ruins neste período."));
        }
        if g.execucoes >= EXECUCOES_MIN && g.falhas * 10 >= g.execucoes * 3 {
            let erro = porque.get(&g.id).map(|e| format!(" Último erro: {e}")).unwrap_or_default();
            a("ruim", format!("{n} falha demais"), format!("{} de {} execuções terminaram em erro.{erro}", g.falhas, g.execucoes));
        }
        if let (Some(agora), Some((q, antes))) = (g.por_entrega, por_entrega_antes.get(&g.id)) {
            if g.entregues >= AMOSTRA && *q >= AMOSTRA && *antes > 0.0 && agora >= 2.0 * antes {
                a("atencao", format!("{n} ficou mais caro"), format!("Cada entrega custa {}, contra {} no período anterior.", dinheiro(agora), dinheiro(*antes)));
            }
        }
    }
    if t.gasto >= GASTO_MIN {
        let medidos = p.agentes.iter().filter(|g| g.gasto > 0.0).count();
        if let Some(g) = p.agentes.iter().find(|g| medidos >= 3 && g.gasto * 2.0 >= t.gasto) {
            a("atencao", format!("{} leva {}% do gasto", g.nome, cem(g.gasto, t.gasto)), format!("Foram {} de {} no período, em {} execuções.", dinheiro(g.gasto), dinheiro(t.gasto), g.execucoes));
        }
        if t.perdido * 4.0 >= t.gasto {
            a("ruim", format!("{}% do gasto não virou entrega", cem(t.perdido, t.gasto)), format!("{} foram para tarefas paradas, canceladas ou desfeitas e para execuções que falharam.", dinheiro(t.perdido)));
        }
    }
    if p.memoria.revisar >= 10 {
        a("atencao", "Muitas notas esperando revisão".into(), format!("{} notas do cérebro esperam você decidir se ainda valem.", p.memoria.revisar));
    }
    if let Some((b, vazias)) = p.memoria.buscas.filter(|(b, vazias)| *b >= 10 && vazias * 2 >= *b) {
        a("atencao", "O cérebro não acha o que os agentes procuram".into(), format!("{vazias} de {b} buscas voltaram vazias."));
    }
    v.sort_by_key(|x| ["ruim", "atencao", "bom"].iter().position(|n| *n == x.nivel));
    v
}

impl Brain {
    /// `dias`: tamanho do período; `None` olha tudo.
    pub fn metricas(&self, dias: Option<u32>, projeto: Option<&str>) -> Result<Painel, BrainError> {
        let conta = |sql: &str, p: &[&dyn rusqlite::ToSql]| -> Result<i64, BrainError> { Ok(self.conn.query_row(sql, p, |r| r.get(0))?) };
        let quando = |n: u32| -> Result<String, BrainError> { Ok(self.conn.query_row("SELECT datetime('now', ?1)", [format!("-{n} days")], |r| r.get(0))?) };
        let desde = dias.map(quando).transpose()?.unwrap_or_default();
        let antes_de = dias.map(|d| quando(d.saturating_mul(2))).transpose()?.unwrap_or_default();

        // Nome e cor de cada um, dos arquivados também: o gasto deles continua na conta.
        let mut nomes: HashMap<String, (String, String)> = HashMap::new();
        {
            let mut st = self.conn.prepare("SELECT id, name, color, team FROM agents")?;
            let l = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, Option<String>>(3)?)))?;
            for a in l {
                let (id, nome, cor, time) = a?;
                for m in time.and_then(|t| serde_json::from_str::<Vec<super::time::Membro>>(&t).ok()).map(super::time::completar).into_iter().flatten() {
                    nomes.insert(id_do_membro(&id, &m.role), (format!("{} ({nome})", m.name), m.color));
                }
                nomes.insert(id_do_membro(&id, super::time::SOLO), (format!("Um agente ({nome})"), cor.clone()));
                nomes.insert(id, (nome, cor));
            }
        }
        let nome = |id: &str| nomes.get(id).map_or(id.to_string(), |n| n.0.clone());

        let execucoes: Vec<Execucao> = {
            let mut st = self.conn.prepare(
                "SELECT agent, work_item_id, outcome, error, model, tokens_in, tokens_cache_write, tokens_cache_read, tokens_out,
                        COALESCE(strftime('%s', finished_at) - strftime('%s', started_at), 0), date(started_at, 'localtime'), started_at >= ?1,
                        started_at >= ?3 AND started_at < ?1, project, tokens_cache_5m, calls, compactions, context_peak, request,
                        CAST(strftime('%s', started_at) AS INTEGER), datetime(started_at, 'localtime'),
                        (SELECT g.title FROM work_items w JOIN goals g ON g.id = w.goal_id WHERE w.id = tasks.work_item_id), id, activity, request_rating
                 FROM tasks WHERE outcome <> 'RUNNING' AND (?2 IS NULL OR project = ?2) ORDER BY started_at, id",
            )?;
            let l = st.query_map(params![desde, projeto, antes_de], |r| {
                let tok = [5, 6, 7, 8].map(|i| r.get::<_, Option<i64>>(i).ok().flatten());
                let [e, g, l, s] = tok.map(|n| n.unwrap_or(0));
                let t = [e, g, l, s, r.get::<_, Option<i64>>(14)?.unwrap_or(0)];
                let modelo: Option<String> = r.get(4)?;
                let agente: String = r.get(0)?;
                Ok(Execucao {
                    // O gasto do antigo Pesquisador conta no Leitor.
                    agente: agente.strip_suffix("--contexto").map_or(agente.clone(), |t| id_do_membro(t, super::time::LEITOR)),
                    item: r.get(1)?,
                    falhou: r.get::<_, String>(2)? == "ERROR",
                    erro: r.get(3)?,
                    custo: modelo.as_deref().filter(|_| tok.iter().any(Option::is_some)).and_then(|m| custo(m, t)),
                    modelo,
                    tokens: e + g + l + s,
                    segundos: r.get(9)?,
                    dia: r.get(10)?,
                    atual: r.get(11)?,
                    anterior: r.get(12)?,
                    projeto: r.get(13)?,
                    t,
                    chamadas: r.get(15)?,
                    resumos: r.get(16)?,
                    pico: r.get(17)?,
                    pedido: r.get(18)?,
                    inicio: r.get(19)?,
                    em: r.get(20)?,
                    objetivo: r.get(21)?,
                    id: r.get(22)?,
                    atividade: r.get::<_, Option<String>>(23)?.and_then(|a| serde_json::from_str(&a).ok()),
                    avaliacao: r.get(24)?,
                })
            })?;
            l.collect::<Result<_, _>>()?
        };
        let mut por_item: HashMap<i64, (Option<f64>, usize, i64, String)> = HashMap::new();
        for e in &execucoes {
            if let Some(i) = e.item {
                let x = por_item.entry(i).or_insert((None, 0, 0, String::new()));
                x.0 = match (x.0, e.custo) {
                    (None, None) => None,
                    (a, b) => Some(a.unwrap_or(0.0) + b.unwrap_or(0.0)),
                };
                x.1 += 1;
                x.2 += e.segundos;
                x.3 = e.agente.clone();
            }
        }

        // Só as que alguém começou. Pausada por um pedido novo não é culpa de ninguém.
        let (mut tarefas, mut avisadas, mut paradas) = (vec![], HashMap::new(), HashMap::new());
        {
            let mut st = self.conn.prepare(
                "SELECT id, title, project, status, area, assignee, COALESCE(blocked_reason, ''), progress LIKE 'AVISO DO APP:%',
                        COALESCE(reproved, 0), rating, COALESCE(finished_at, updated_at)
                 FROM work_items
                 WHERE (claimed_at IS NOT NULL OR status = 'DONE') AND (?1 IS NULL OR project = ?1)
                   AND NOT (status = 'BLOCKED' AND COALESCE(blocked_reason, '') LIKE 'Pausada:%')
                   AND COALESCE(finished_at, updated_at) >= ?2
                 ORDER BY 11 DESC, id DESC",
            )?;
            let mut l = st.query(params![projeto, antes_de])?;
            while let Some(r) = l.next()? {
                let id: i64 = r.get(0)?;
                let motivo: String = r.get(6)?;
                let situacao = match r.get::<_, String>(3)?.as_str() {
                    "DONE" => "entregue",
                    "BLOCKED" => "parada",
                    "CANCELLED" if motivo.starts_with("Desfeita") => "desfeita",
                    "CANCELLED" => "cancelada",
                    "REVIEW" => "revisao",
                    _ => "andamento",
                };
                let (gasto, execucoes, segundos, ultimo) = por_item.get(&id).cloned().unwrap_or_default();
                let agente = r.get::<_, Option<String>>(5)?.filter(|a| !a.is_empty()).unwrap_or(ultimo);
                avisadas.insert(id, r.get(7)?);
                let curto: String = motivo.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(200).collect();
                if !curto.is_empty() {
                    paradas.insert(id, curto);
                }
                tarefas.push(Tarefa {
                    id,
                    titulo: r.get(1)?,
                    projeto: r.get(2)?,
                    papel: r.get::<_, Option<String>>(4)?.unwrap_or_else(|| agente.clone()),
                    nome: nome(&agente),
                    agente,
                    situacao,
                    nota: if matches!(situacao, "revisao" | "andamento") { Nota::Aberta } else { Nota::Boa },
                    motivos: vec![],
                    gasto,
                    execucoes,
                    segundos,
                    devolvida: r.get(8)?,
                    avaliacao: r.get(9)?,
                    em: r.get(10)?,
                });
            }
        }
        avaliar(&mut tarefas, &avisadas, &paradas);
        let (agora, antes): (Vec<Tarefa>, Vec<Tarefa>) = tarefas.into_iter().partition(|t| t.em >= desde);

        let somar = |ex: &[&Execucao], ts: &[Tarefa]| -> Total {
            let perdidas: HashMap<i64, ()> = ts.iter().filter(|t| matches!(t.situacao, "parada" | "desfeita" | "cancelada")).map(|t| (t.id, ())).collect();
            let encerradas = ts.iter().filter(|t| t.nota != Nota::Aberta);
            Total {
                // `+ 0.0`: a soma de nada em Rust é -0.0, e a tela mostraria o sinal.
                gasto: ex.iter().filter_map(|e| e.custo).sum::<f64>() + 0.0,
                perdido: ex.iter().filter(|e| e.falhou || e.item.is_some_and(|i| perdidas.contains_key(&i))).filter_map(|e| e.custo).sum::<f64>() + 0.0,
                tokens: ex.iter().map(|e| e.tokens).sum(),
                execucoes: ex.len(),
                falhas: ex.iter().filter(|e| e.falhou).count(),
                sem_medicao: ex.iter().filter(|e| e.custo.is_none()).count(),
                entregues: ts.iter().filter(|t| t.situacao == "entregue").count(),
                encerradas: encerradas.clone().count(),
                boas: encerradas.filter(|t| t.nota == Nota::Boa).count(),
                ..Default::default()
            }
        };
        let atuais: Vec<&Execucao> = execucoes.iter().filter(|e| e.atual).collect();
        let velhas: Vec<&Execucao> = execucoes.iter().filter(|e| e.anterior).collect();
        let mut total = somar(&atuais, &agora);
        (total.testes, total.testes_falhos) = self.conn.query_row(
            "SELECT COUNT(*), COUNT(*) FILTER (WHERE status = 'FAIL') FROM verifications
             WHERE executed_at >= ?1 AND (?2 IS NULL OR project = ?2) AND type IN ('UNIT', 'INTEGRATION', 'E2E')",
            params![desde, projeto],
            |r| Ok((r.get::<_, i64>(0)? as usize, r.get::<_, i64>(1)? as usize)),
        )?;

        let (mut dia, mut modelos, mut linhas, mut porque) = (BTreeMap::<String, (f64, usize)>::new(), HashMap::<String, f64>::new(), HashMap::<String, LinhaAgente>::new(), HashMap::new());
        let linha = |id: &str| LinhaAgente { id: id.into(), nome: nome(id), cor: nomes.get(id).map(|n| n.1.clone()), ..Default::default() };
        for e in &atuais {
            let d = dia.entry(e.dia.clone()).or_default();
            d.0 += e.custo.unwrap_or(0.0);
            d.1 += 1;
            if let (Some(m), Some(c)) = (&e.modelo, e.custo) {
                *modelos.entry(m.clone()).or_default() += c;
            }
            let g = linhas.entry(e.agente.clone()).or_insert_with(|| linha(&e.agente));
            g.gasto += e.custo.unwrap_or(0.0);
            g.tokens += e.tokens;
            g.execucoes += 1;
            g.falhas += e.falhou as usize;
            g.sem_medicao += e.custo.is_none() as usize;
            g.segundos += e.segundos;
            if let Some(x) = e.erro.as_ref().filter(|_| e.falhou) {
                porque.insert(e.agente.clone(), x.clone());
            }
        }
        let mut da_pessoa: HashMap<String, usize> = HashMap::new();
        for t in agora.iter().filter(|t| t.nota != Nota::Aberta && !t.agente.is_empty()) {
            let g = linhas.entry(t.agente.clone()).or_insert_with(|| linha(&t.agente));
            g.encerradas += 1;
            g.entregues += (t.situacao == "entregue") as usize;
            g.boas += (t.nota == Nota::Boa) as usize;
            g.ruins += (t.nota == Nota::Ruim) as usize;
            g.devolvidas += (t.devolvida > 0) as usize;
            if t.avaliacao == Some(-1) {
                *da_pessoa.entry(t.agente.clone()).or_default() += 1;
            }
        }
        for g in linhas.values_mut() {
            g.por_entrega = (g.entregues > 0 && g.gasto > 0.0).then(|| g.gasto / g.entregues as f64);
        }
        let mut por_entrega_antes: HashMap<String, (usize, f64)> = HashMap::new();
        for id in linhas.keys() {
            let q = antes.iter().filter(|t| t.agente == *id && t.situacao == "entregue").count();
            if q > 0 {
                let g: f64 = velhas.iter().filter(|e| e.agente == *id).filter_map(|e| e.custo).sum();
                por_entrega_antes.insert(id.clone(), (q, g / q as f64));
            }
        }
        let mut agentes: Vec<LinhaAgente> = linhas.into_values().collect();
        agentes.sort_by(|a, b| b.gasto.total_cmp(&a.gasto).then(b.execucoes.cmp(&a.execucoes)).then(a.id.cmp(&b.id)));
        let mut modelos: Vec<(String, f64)> = modelos.into_iter().collect();
        modelos.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));

        let p = projeto;
        let do_projeto = "(?1 IS NULL OR project = ?1)";
        let retorno = |tipos: &str| {
            conta(
                &format!("SELECT COUNT(*) FROM memory_feedback f JOIN memories m ON m.id = f.memory_id WHERE f.type IN ({tipos}) AND f.created_at >= ?2 AND {do_projeto}"),
                &[&p, &desde],
            )
        };
        let memoria = Memoria {
            ativas: conta(&format!("SELECT COUNT(*) FROM memories WHERE status = 'ACTIVE' AND {do_projeto}"), &[&p])?,
            revisar: conta(&format!("SELECT COUNT(*) FROM memories WHERE status IN ('NEEDS_VERIFICATION', 'DISPUTED') AND {do_projeto}"), &[&p])?,
            novas: conta(&format!("SELECT COUNT(*) FROM memories WHERE created_at >= ?2 AND {do_projeto}"), &[&p, &desde])?,
            usadas: conta(
                &format!("SELECT COUNT(DISTINCT a.memory_id) FROM memory_access a JOIN memories m ON m.id = a.memory_id WHERE a.sent = 1 AND a.created_at >= ?2 AND {do_projeto}"),
                &[&p, &desde],
            )?,
            nunca_usadas: conta(
                &format!("SELECT COUNT(*) FROM memories m WHERE status = 'ACTIVE' AND {do_projeto} AND last_used_at IS NULL AND access_count = 0 AND NOT EXISTS (SELECT 1 FROM memory_access a WHERE a.memory_id = m.id AND a.sent = 1)"),
                &[&p],
            )?,
            uteis: retorno("'USEFUL'")?,
            ruins: retorno("'IRRELEVANT', 'OUTDATED', 'INCORRECT', 'CONTRADICTORY'")?,
            buscas: match p {
                None => Some((
                    conta("SELECT COUNT(*) FROM metrics WHERE tool = 'search' AND ts >= ?1", &[&desde])?,
                    conta("SELECT COUNT(*) FROM metrics WHERE tool = 'search' AND ids = '' AND ts >= ?1", &[&desde])?,
                )),
                Some(_) => None,
            },
        };
        let projetos = {
            let mut st = self.conn.prepare("SELECT project FROM tasks UNION SELECT project FROM work_items ORDER BY 1")?;
            let l = st.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
            l
        };
        let situacao = {
            let mut st = self.conn.prepare("SELECT id, status, COALESCE(reproved, 0) FROM work_items")?;
            let l = st.query_map([], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))))?.collect::<Result<Situacoes, _>>()?;
            l
        };
        let mut testes: HashMap<i64, Vec<(String, bool)>> = HashMap::new();
        {
            let mut st = self.conn.prepare(
                "SELECT task_id, command, status = 'PASS' FROM verifications
                 WHERE task_id IS NOT NULL AND type IN ('UNIT', 'INTEGRATION', 'E2E', 'BUILD') ORDER BY executed_at, id",
            )?;
            for v in st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))? {
                let (t, c, ok) = v?;
                testes.entry(t).or_default().push((c, ok));
            }
        }
        // Conversa sem nenhuma medição não tem o que comparar.
        let do_periodo: Vec<Pedido> = por_pedido(&execucoes, &nome, &situacao, &testes).into_iter().filter(|p| p.sem_medicao < p.execucoes).collect();
        let desde_local: String = self.conn.query_row("SELECT COALESCE(datetime(NULLIF(?1, ''), 'localtime'), '')", [&desde], |r| r.get(0))?;
        let mut painel = Painel {
            pedidos: do_periodo.into_iter().filter(|p| p.em >= desde_local).collect(),
            total,
            antes: dias.map(|_| somar(&velhas, &antes)),
            dias: dia.into_iter().map(|(dia, (gasto, execucoes))| Dia { dia, gasto, execucoes }).collect(),
            agentes,
            modelos,
            tarefas: agora,
            memoria,
            avisos: vec![],
            projetos,
        };
        painel.avisos = avisar(&painel, &porque, &por_entrega_antes, &da_pessoa);
        Ok(painel)
    }

    /// O que a pessoa achou de uma tarefa entregue: 1 bom, -1 ruim, `None` tira a opinião.
    pub fn avaliar_tarefa(&self, id: i64, nota: Option<i64>) -> Result<(), BrainError> {
        if nota.is_some_and(|n| n != 1 && n != -1) {
            return Err(BrainError::msg("A avaliação é 1 (bom) ou -1 (ruim)"));
        }
        // Sem mexer em `updated_at`: avaliar não traz uma tarefa antiga para o período de agora.
        if self.conn.execute("UPDATE work_items SET rating = ?2 WHERE id = ?1", params![id, nota])? == 0 {
            return Err(BrainError::msg(format!("A tarefa T{id} não existe")));
        }
        Ok(())
    }

    /// O que a pessoa achou do pedido inteiro. Fica em todas as execuções dele.
    pub fn avaliar_pedido(&self, pedido: &str, nota: Option<i64>) -> Result<(), BrainError> {
        if nota.is_some_and(|n| n != 1 && n != -1) {
            return Err(BrainError::msg("A avaliação é 1 (bom) ou -1 (ruim)"));
        }
        if self.conn.execute("UPDATE tasks SET request_rating = ?2 WHERE request = ?1", params![pedido, nota])? == 0 {
            return Err(BrainError::msg("Este pedido é antigo demais para avaliar"));
        }
        Ok(())
    }

    pub fn set_task_activity(&self, tentativa: i64, a: &Atividade) -> Result<(), BrainError> {
        let j = serde_json::to_string(a).map_err(|e| BrainError::msg(e.to_string()))?;
        self.conn.execute("UPDATE tasks SET activity = ?2 WHERE id = ?1", params![tentativa, j])?;
        Ok(())
    }
}

#[tauri::command(async)]
pub fn metricas_avaliar_pedido(id: String, nota: Option<i64>) -> Result<(), String> {
    Brain::open_default().and_then(|b| b.avaliar_pedido(&id, nota)).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn metricas_painel(dias: Option<u32>, projeto: Option<String>) -> Result<Painel, String> {
    Brain::open_default().and_then(|b| b.metricas(dias, projeto.as_deref())).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn metricas_avaliar(id: i64, nota: Option<i64>) -> Result<(), String> {
    Brain::open_default().and_then(|b| b.avaliar_tarefa(id, nota)).map_err(|e| e.to_string())
}

#[cfg(test)]
#[path = "metricas_testes.rs"]
mod testes;
