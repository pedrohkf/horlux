//! Time de agentes: um contato só na conversa, com vários papéis por trás. O
//! orquestrador planeja (`team_plan` no MCP) e o app passa cada tarefa a quem
//! vai fazê-la, sem gastar token (`agentes::time`).
//!
//! As tarefas são `work_items` comuns. As do time têm `area` (quem faz) e foram
//! criadas pelo orquestrador dele (`created_by`); o motor só olha para essas.

use rusqlite::{params, OptionalExtension, Transaction};
use serde::{Deserialize, Serialize};

use super::db::{begin_write, Brain, BrainError};
use super::trabalho::{self, um_item, NewWork, Prova, WorkItem};
use crate::agentes::observador;

pub const ORQUESTRADOR: &str = "orquestrador";
/// Quem pode receber tarefa. Back e front escrevem código, o QA confere e os outros entregam um parecer.
pub const AREAS: &[&str] = &["back", "front", "qa", "analista", "po", "tl", "mercado", "dados", "designer"];
/// O agente que faz tudo sozinho, no lugar do time. Não é um membro: só existe nos registros.
pub const SOLO: &str = "solo";
/// Não recebe tarefa: o app o chama para separar texto longo e responder dúvida simples.
pub const LEITOR: &str = "leitor";
/// Trabalhos do Leitor para os outros, com permissões próprias: achar onde mexer antes de um agente caro
/// começar, responder sobre o código, buscar na web e extrair trechos de páginas. Até a 0.1.18 o primeiro era um membro, o Pesquisador.
pub const CONTEXTO: &str = "contexto";
pub const LEITURA: &str = "leitura";
pub const PAGINAS: &str = "paginas";
pub const BUSCAS: &str = "buscas";
pub const DEVS: &[&str] = &["back", "front"];
const TAREFAS_MAX: usize = 12;

/// Uma das carinhas do time.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Membro {
    /// `orquestrador` ou uma das `AREAS`.
    pub role: String,
    pub name: String,
    pub shape: String,
    pub color: String,
    /// Modelo do Claude Code. `None`: o padrão da pessoa.
    #[serde(default)]
    pub model: Option<String>,
    /// O texto do papel, se a pessoa trocou o do app.
    #[serde(default)]
    pub prompt: Option<String>,
}

pub fn padrao() -> Vec<Membro> {
    let m = |role: &str, name: &str, shape: &str, color: &str, model: Option<&str>| Membro {
        role: role.into(),
        name: name.into(),
        shape: shape.into(),
        color: color.into(),
        model: model.map(Into::into),
        prompt: None,
    };
    vec![
        m(ORQUESTRADOR, "Maestro", "triangulo", "#bf5af2", None),
        // Planejar pede o melhor modelo; executar uma tarefa bem descrita, não.
        m("back", "Back", "quadrado", "#30d158", Some("sonnet")),
        m("front", "Front", "circulo", "#0a84ff", Some("sonnet")),
        m("qa", "QA", "gota", "#ffd60a", Some("sonnet")),
        m("analista", "Analista", "triangulo", "#40c8a8", Some("sonnet")),
        m(LEITOR, "Leitor", "circulo", "#a8b0bd", Some("haiku")),
        m("po", "PO", "circulo", "#ff9f0a", Some("sonnet")),
        // Só entra em trabalho grande, onde a arquitetura decide o resto.
        m("tl", "TL", "quadrado", "#64d2ff", None),
        m("mercado", "Mercado", "blob", "#ff375f", Some("sonnet")),
        m("dados", "Dados", "gota", "#5e5ce6", Some("sonnet")),
        m("designer", "Designer", "blob", "#ff8ad8", Some("sonnet")),
    ]
}

/// Um time criado antes de um papel existir ganha o papel que falta. O Pesquisador antigo virou o Leitor.
pub fn completar(mut time: Vec<Membro>) -> Vec<Membro> {
    time.retain(|m| m.role != CONTEXTO);
    for m in padrao() {
        if !time.iter().any(|x| x.role == m.role) {
            time.push(m);
        }
    }
    time
}

/// O membro que faz este trabalho.
pub fn quem_faz(papel: &str) -> &str {
    if [CONTEXTO, LEITURA, PAGINAS, BUSCAS].contains(&papel) { LEITOR } else { papel }
}

/// Id de um membro nos registros. `--` nunca sai de `slug`, então não colide com o de um agente.
pub fn id_do_membro(time: &str, role: &str) -> String {
    format!("{time}--{role}")
}

pub fn validar(time: &[Membro]) -> Result<(), BrainError> {
    let papeis: Vec<&str> = time.iter().map(|m| m.role.as_str()).collect();
    let repetido = papeis.iter().enumerate().any(|(i, p)| papeis[..i].contains(p));
    if papeis.first() != Some(&ORQUESTRADOR) || repetido || papeis[1..].iter().any(|p| !AREAS.contains(p) && ![LEITOR, CONTEXTO].contains(p)) || DEVS.iter().any(|d| !papeis.contains(d)) {
        return Err(BrainError::msg("Um time começa pelo orquestrador, tem back e front e não repete papel"));
    }
    for m in time {
        if m.name.trim().is_empty() || !super::db::SHAPES.contains(&m.shape.as_str()) || !super::db::is_hex_color(&m.color) {
            return Err(BrainError::msg(format!("Membro '{}' do time com nome, forma ou cor inválidos", m.role)));
        }
        // Vira argumento do Claude Code: não pode parecer uma opção.
        if m.model.as_deref().is_some_and(|x| x.is_empty() || x.starts_with('-')) {
            return Err(BrainError::msg("Modelo inválido"));
        }
    }
    Ok(())
}

/// Versão 14: times (`agents.team`), quem faz cada tarefa e os tokens de cada
/// tentativa. `critical` aceita NULL porque um PC antigo envia a linha sem ela.
pub fn migrar_v14(tx: &Transaction) -> rusqlite::Result<()> {
    tx.execute_batch(
        "ALTER TABLE agents ADD COLUMN team TEXT;
         ALTER TABLE work_items ADD COLUMN area TEXT;
         ALTER TABLE work_items ADD COLUMN critical INTEGER;
         ALTER TABLE tasks ADD COLUMN tokens_in INTEGER;
         ALTER TABLE tasks ADD COLUMN tokens_cache_write INTEGER;
         ALTER TABLE tasks ADD COLUMN tokens_cache_read INTEGER;
         ALTER TABLE tasks ADD COLUMN tokens_out INTEGER;",
    )
}

/// Tokens de uma tentativa, como o Claude Code os informa no fim.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Consumo {
    pub entrada: u64,
    pub cache_gravado: u64,
    pub cache_lido: u64,
    pub saida: u64,
    /// Do `cache_gravado`, a parte que vale 5 minutos e custa menos para gravar que a de 1 hora.
    pub cache_5m: u64,
    /// Vezes que o modelo foi chamado, sem contar os resumos.
    pub chamadas: u64,
    /// Vezes que a conversa foi resumida por ficar grande.
    pub resumos: u64,
    /// O maior tamanho a que a conversa chegou.
    pub pico: u64,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Plano {
    pub goal: String,
    pub tasks: Vec<TarefaDoPlano>,
    pub retry: Vec<Retomar>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct TarefaDoPlano {
    pub title: String,
    pub area: String,
    pub description: String,
    pub acceptance: Vec<String>,
    pub verify_command: Option<String>,
    /// Posições (a partir de 1) de tarefas anteriores deste plano.
    pub after: Vec<usize>,
    pub critical: bool,
    /// Códigos das regras que ela atende.
    pub rules: Vec<String>,
    /// Só do QA: tarefas de dev já prontas, de um plano anterior, que ele confere.
    pub reviews: Vec<i64>,
}

/// Tarefa que parou e volta à fila, depois das novas deste mesmo plano.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Retomar {
    pub id: i64,
    pub note: String,
}

/// Para o que sobrou na fila de um pedido anterior. Fica quem só espera por uma tarefa parada ou
/// retomada: é o caso do QA de uma tarefa que volta neste plano.
fn pausar_antigas(tx: &Transaction, project: &str, orquestrador: &str, p: &Plano, novas: &[i64]) -> Result<Vec<i64>, BrainError> {
    let mut velhas: Vec<i64> = {
        let mut st = tx.prepare(
            "SELECT id FROM work_items WHERE project = ?1 AND created_by = ?2 AND area IS NOT NULL AND status IN ('TODO', 'DOING') ORDER BY id",
        )?;
        let l = st.query_map([project, orquestrador], |r| r.get(0))?.collect::<Result<_, _>>()?;
        l
    };
    velhas.retain(|v| !novas.contains(v) && !p.retry.iter().any(|r| r.id == *v));
    loop {
        let mut ficam = vec![];
        for v in &velhas {
            let mut st = tx.prepare_cached(
                "SELECT d.depends_on_id FROM work_item_deps d JOIN work_items x ON x.id = d.depends_on_id
                 WHERE d.item_id = ?1 AND x.status NOT IN ('DONE', 'CANCELLED')",
            )?;
            let espera: Vec<i64> = st.query_map([v], |r| r.get(0))?.collect::<Result<_, _>>()?;
            if espera.iter().any(|e| !velhas.contains(e)) {
                ficam.push(*v);
            }
        }
        if ficam.is_empty() {
            break;
        }
        velhas.retain(|v| !ficam.contains(v));
    }
    for v in &velhas {
        tx.execute(
            "UPDATE work_items SET status = 'BLOCKED', blocked_reason = 'Pausada: ficou de um pedido anterior', updated_at = datetime('now') WHERE id = ?1",
            [v],
        )?;
    }
    Ok(velhas)
}

impl Brain {
    /// Troca o texto do papel de um membro. `None`: volta ao do app.
    pub fn set_member_prompt(&self, time: &str, papel: &str, prompt: Option<&str>) -> Result<(), BrainError> {
        let tx = begin_write(&self.conn)?;
        let salvo: Option<String> = tx.query_row("SELECT team FROM agents WHERE id = ?1", [time], |r| r.get(0)).optional()?.flatten();
        let mut membros = completar(salvo.and_then(|t| serde_json::from_str(&t).ok()).ok_or_else(|| BrainError::msg("Este agente não é um time"))?);
        let m = membros.iter_mut().find(|m| m.role == papel).ok_or_else(|| BrainError::msg("Este agente não faz parte do time"))?;
        m.prompt = prompt.map(Into::into);
        tx.execute("UPDATE agents SET team = ?2 WHERE id = ?1", params![time, serde_json::json!(membros).to_string()])?;
        tx.commit()?;
        Ok(())
    }

    /// Grava o plano inteiro ou nada. Devolve os ids das tarefas novas.
    pub fn plan_team(&self, project: &str, orquestrador: &str, p: &Plano) -> Result<Vec<i64>, BrainError> {
        self.replan_team(project, orquestrador, p).map(|(novas, _)| novas)
    }

    /// Como `plan_team`, e diz também o que ficou de um pedido anterior e foi pausado: um plano novo
    /// não põe para rodar o que a pessoa já deixou para trás.
    pub fn replan_team(&self, project: &str, orquestrador: &str, p: &Plano) -> Result<(Vec<i64>, Vec<i64>), BrainError> {
        if p.tasks.len() > TAREFAS_MAX {
            return Err(BrainError::msg(format!("No máximo {TAREFAS_MAX} tarefas por plano: junte as miúdas")));
        }
        for (i, t) in p.tasks.iter().enumerate() {
            let n = i + 1;
            if !AREAS.contains(&t.area.as_str()) {
                return Err(BrainError::msg(format!("Tarefa {n}: 'area' precisa ser uma de: {}", AREAS.join(", "))));
            }
            if t.after.iter().any(|a| *a == 0 || *a >= n) {
                return Err(BrainError::msg(format!("Tarefa {n}: 'after' só aponta para tarefas anteriores do plano, a partir de 1")));
            }
            if !t.reviews.is_empty() && t.area != "qa" {
                return Err(BrainError::msg(format!("Tarefa {n}: 'reviews' é só do qa")));
            }
            if let Some(c) = t.verify_command.as_deref().filter(|c| !observador::reconhece(c) || observador::mascara_codigo(c)) {
                return Err(BrainError::msg(format!(
                    "Tarefa {n}: o app não sabe observar `{c}`. Use um comando de teste ou build sozinho, sem `;` nem `|`, ou deixe sem"
                )));
            }
        }
        let tx = begin_write(&self.conn)?;
        let goal = match p.goal.trim() {
            "" => None,
            _ if p.tasks.is_empty() => None,
            g => Some(trabalho::inserir_objetivo(&tx, &trabalho::NewGoal { project, title: g, by: Some(orquestrador), ..Default::default() })?),
        };
        let mut ids: Vec<i64> = vec![];
        let mut regras: Vec<Vec<String>> = vec![];
        for t in &p.tasks {
            let mut minhas: Vec<String> = t.rules.iter().map(|r| r.trim().to_uppercase()).filter(|r| !r.is_empty()).collect();
            if t.area == "qa" {
                minhas.extend(t.after.iter().flat_map(|a| regras[a - 1].clone()));
            }
            minhas.sort();
            minhas.dedup();
            // Nada vira código antes do sim da pessoa.
            super::documentos::conferir_codigos(&tx, project, &minhas, DEVS.contains(&t.area.as_str()))?;
            for r in &t.reviews {
                let w = um_item(&tx, *r)?;
                let deste: bool = tx.query_row("SELECT created_by IS ?2 FROM work_items WHERE id = ?1", params![r, orquestrador], |l| l.get(0))?;
                let dev = w.area.as_deref().is_some_and(|a| DEVS.contains(&a));
                if !deste || !dev || w.project != project || w.status != "DONE" {
                    return Err(BrainError::msg(format!("O qa só confere em 'reviews' tarefa de back ou front deste time que já está pronta; a T{r} não é")));
                }
                minhas.extend(super::documentos::codigos(&w.rules));
            }
            minhas.sort();
            minhas.dedup();
            let id = trabalho::inserir_tarefa(
                &tx,
                &NewWork {
                    project,
                    goal_id: goal,
                    title: &t.title,
                    description: &t.description,
                    acceptance: t.acceptance.iter().map(String::as_str).collect(),
                    verify_command: t.verify_command.as_deref(),
                    priority: None,
                    depends_on: t.after.iter().map(|a| ids[a - 1]).chain(t.reviews.iter().copied()).collect(),
                    by: Some(orquestrador),
                },
            )?;
            tx.execute("UPDATE work_items SET area = ?2, critical = ?3, rules = ?4 WHERE id = ?1", params![id, t.area, t.critical, minhas.join(",")])?;
            regras.push(minhas);
            ids.push(id);
        }
        for r in &p.retry {
            let nota = r.note.trim();
            if nota.is_empty() || nota.chars().count() > 600 {
                return Err(BrainError::msg("Diga em 'note' o que mudou, em até 600 caracteres"));
            }
            // Só as deste time, e só as paradas. Devolver uma em revisão não é aprová-la.
            let n = tx.execute(
                "UPDATE work_items SET status = 'TODO', blocked_reason = NULL, next_step = ?3, updated_at = datetime('now')
                 WHERE id = ?1 AND created_by = ?2 AND project = ?4 AND status IN ('BLOCKED', 'REVIEW')",
                params![r.id, orquestrador, nota, project],
            )?;
            if n == 0 {
                return Err(BrainError::msg(format!("A T{} não é deste time ou não está parada", r.id)));
            }
            for id in &ids {
                trabalho::ligar(&tx, r.id, *id)?;
            }
        }
        let pausadas = if ids.is_empty() && p.retry.is_empty() { vec![] } else { pausar_antigas(&tx, project, orquestrador, p, &ids)? };
        tx.commit()?;
        Ok((ids, pausadas))
    }

    /// Alguém já assumiu esta tarefa? Se sim, a pessoa já autorizou o começo dela.
    pub fn was_claimed(&self, id: i64) -> Result<bool, BrainError> {
        Ok(self.conn.query_row("SELECT claimed_at IS NOT NULL FROM work_items WHERE id = ?1", [id], |r| r.get(0))?)
    }

    /// O que andou no time depois da última resposta do orquestrador: ele só fica sabendo do que
    /// termina por bem, e uma parada, um erro ou o app fechado no meio passariam em branco.
    pub fn unseen_work(&self, project: &str, orquestrador: &str) -> Result<Vec<WorkItem>, BrainError> {
        let mut st = self.conn.prepare_cached(&format!(
            "SELECT {} FROM work_items WHERE project = ?1 AND created_by = ?2 AND area IS NOT NULL AND claimed_at IS NOT NULL
               AND updated_at > (SELECT MAX(finished_at) FROM tasks WHERE agent = ?2 AND project = ?1 AND outcome = 'DONE') ORDER BY id LIMIT 12",
            trabalho::COLUNAS
        ))?;
        let l = st.query_map([project, orquestrador], trabalho::item_da_linha)?.collect::<Result<_, _>>()?;
        Ok(l)
    }

    /// A tarefa de código deste time, se dá para desfazê-la agora.
    pub fn undoable_work(&self, id: i64, orquestrador: &str) -> Result<WorkItem, BrainError> {
        let w = um_item(&self.conn, id)?;
        let deste: bool = self.conn.query_row("SELECT created_by IS ?2 FROM work_items WHERE id = ?1", params![id, orquestrador], |r| r.get(0))?;
        if !deste || !w.area.as_deref().is_some_and(|a| DEVS.contains(&a)) {
            return Err(BrainError::msg(format!("A T{id} não é uma tarefa de código deste time")));
        }
        trabalho::exigir_status(&w, &["DONE", "REVIEW", "BLOCKED", "TODO"])?;
        Ok(w)
    }

    /// Os arquivos já voltaram: a tarefa sai da conta.
    pub fn mark_undone(&self, id: i64) -> Result<(), BrainError> {
        self.conn.execute(
            "UPDATE work_items SET status = 'CANCELLED', closed_by = 'pessoa', blocked_reason = 'Desfeita: os arquivos voltaram ao que eram antes dela',
                    updated_at = datetime('now'), finished_at = datetime('now') WHERE id = ?1",
            [id],
        )?;
        Ok(())
    }

    /// A próxima do time: antes a que ficou pela metade, depois as livres, na ordem do plano.
    pub fn next_team_work(&self, project: &str, orquestrador: &str, membros: &[String]) -> Result<Option<WorkItem>, BrainError> {
        let mut st = self.conn.prepare_cached(&format!(
            "SELECT {} FROM work_items w WHERE w.project = ?1 AND w.created_by = ?2 AND w.area IS NOT NULL
               AND ((w.status = 'TODO' AND {}) OR (w.status = 'DOING' AND w.assignee IN (SELECT value FROM json_each(?3))))
             ORDER BY w.status <> 'DOING', w.priority DESC, w.id LIMIT 1",
            trabalho::COLUNAS,
            trabalho::SEM_ESPERA
        ))?;
        let membros = serde_json::json!(membros).to_string();
        Ok(st.query_row([project, orquestrador, &membros], trabalho::item_da_linha).optional()?)
    }

    /// O que cada tarefa de que esta dependia entregou: o recado de um agente para o outro.
    pub fn handoffs(&self, id: i64) -> Result<Vec<WorkItem>, BrainError> {
        let mut st = self.conn.prepare_cached(&format!(
            "SELECT {} FROM work_items WHERE id IN (SELECT depends_on_id FROM work_item_deps WHERE item_id = ?1) AND status = 'DONE' ORDER BY id",
            trabalho::COLUNAS
        ))?;
        let l = st.query_map([id], trabalho::item_da_linha)?.collect::<Result<_, _>>()?;
        Ok(l)
    }

    /// Fecha um parecer, ou a tarefa de dev que o QA ainda vai conferir. Não passa por prova nem pela pessoa.
    pub fn close_team_work(&self, id: i64, agente: &str, recado: &str) -> Result<(), BrainError> {
        let tx = begin_write(&self.conn)?;
        let w = um_item(&tx, id)?;
        trabalho::exigir_dono(&w, agente)?;
        trabalho::exigir_status(&w, &["DOING", "REVIEW"])?;
        trabalho::gravar_andamento(&tx, id, &trabalho::Progress { progress: Some(recado), ..Default::default() })?;
        tx.execute(
            "UPDATE work_items SET status = 'DONE', closed_by = 'time', updated_at = datetime('now'), finished_at = datetime('now') WHERE id = ?1",
            [id],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Há um QA na fila que depende desta tarefa?
    pub fn awaits_qa(&self, id: i64) -> Result<bool, BrainError> {
        Ok(self.conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM work_item_deps d JOIN work_items q ON q.id = d.item_id
                            WHERE d.depends_on_id = ?1 AND q.area = 'qa' AND q.status = 'TODO')",
            [id],
            |r| r.get(0),
        )?)
    }

    /// O QA reprovou: as tarefas de dev citadas (ou todas de que ele depende) reabrem e ele volta a
    /// esperar por elas. Com `parar`, ficam bloqueadas até alguém decidir. Devolve as reabertas.
    pub fn reprove_work(&self, qa: i64, agente: &str, citadas: &[i64], nota: &str, parar: bool) -> Result<Vec<i64>, BrainError> {
        let tx = begin_write(&self.conn)?;
        let w = um_item(&tx, qa)?;
        trabalho::exigir_dono(&w, agente)?;
        trabalho::exigir_status(&w, &["DOING"])?;
        let devs: Vec<i64> = {
            let mut st = tx.prepare(
                "SELECT w.id FROM work_item_deps d JOIN work_items w ON w.id = d.depends_on_id
                 WHERE d.item_id = ?1 AND w.area IN ('back', 'front') ORDER BY w.id",
            )?;
            let l = st.query_map([qa], |r| r.get(0))?.collect::<Result<_, _>>()?;
            l
        };
        let mut alvo: Vec<i64> = devs.iter().copied().filter(|d| citadas.contains(d)).collect();
        if alvo.is_empty() {
            alvo = devs;
        }
        if alvo.is_empty() {
            return Ok(alvo);
        }
        let (status, motivo) = if parar { ("BLOCKED", Some(nota)) } else { ("TODO", None) };
        for id in &alvo {
            tx.execute(
                "UPDATE work_items SET status = ?2, blocked_reason = ?3, next_step = ?4, assignee = NULL, closed_by = NULL,
                        reproved = COALESCE(reproved, 0) + 1, finished_at = NULL, updated_at = datetime('now') WHERE id = ?1",
                params![id, status, motivo, format!("O QA reprovou: {nota}")],
            )?;
        }
        tx.execute(
            "UPDATE work_items SET status = 'TODO', assignee = NULL, updated_at = datetime('now'),
                    next_step = 'Os desenvolvedores corrigiram. Confira de novo o que você reprovou e o que a correção pode ter quebrado.'
             WHERE id = ?1",
            [qa],
        )?;
        tx.commit()?;
        Ok(alvo)
    }

    /// A sessão em que este agente já trabalhou na tarefa: quem volta para corrigir não relê tudo.
    pub fn work_session(&self, id: i64, agente: &str) -> Result<Option<String>, BrainError> {
        Ok(self
            .conn
            .query_row(
                "SELECT session_id FROM tasks WHERE work_item_id = ?1 AND agent = ?2 AND session_id IS NOT NULL ORDER BY id DESC LIMIT 1",
                params![id, agente],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// O app viu passar, depois de a tarefa ser assumida, o comando combinado?
    pub fn work_proof(&self, id: i64) -> Result<(Prova, Option<String>), BrainError> {
        trabalho::prova(&self.conn, &um_item(&self.conn, id)?)
    }

    /// Por que a execução falhou, para o painel de métricas.
    pub fn set_task_error(&self, tentativa: i64, erro: &str) -> Result<(), BrainError> {
        let curto: String = erro.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(300).collect();
        self.conn.execute("UPDATE tasks SET error = ?2 WHERE id = ?1", params![tentativa, curto])?;
        Ok(())
    }

    pub fn set_task_usage(&self, tentativa: i64, c: &Consumo, modelo: Option<&str>) -> Result<(), BrainError> {
        self.conn.execute(
            "UPDATE tasks SET tokens_in = ?2, tokens_cache_write = ?3, tokens_cache_read = ?4, tokens_out = ?5, model = ?6,
                    tokens_cache_5m = ?7, calls = ?8, compactions = ?9, context_peak = ?10 WHERE id = ?1",
            params![
                tentativa, c.entrada as i64, c.cache_gravado as i64, c.cache_lido as i64, c.saida as i64, modelo,
                c.cache_5m as i64, c.chamadas as i64, c.resumos as i64, c.pico as i64
            ],
        )?;
        Ok(())
    }

    /// Quem rodou por último nesta sessão do Claude Code.
    pub fn session_agent(&self, sessao: &str) -> Result<Option<String>, BrainError> {
        Ok(self.conn.query_row("SELECT agent FROM tasks WHERE session_id = ?1 ORDER BY started_at DESC, id DESC LIMIT 1", [sessao], |r| r.get(0)).optional()?)
    }

    /// A conversa do terminal não é da tarefa que o membro tenha no time: sem isto, a tarefa retomaria essa sessão.
    pub fn detach_task(&self, tentativa: i64) -> Result<(), BrainError> {
        self.conn.execute("UPDATE tasks SET work_item_id = NULL WHERE id = ?1", [tentativa])?;
        Ok(())
    }

    /// Liga a execução à mensagem da pessoa que a causou: é o que o painel compara.
    pub fn set_task_request(&self, tentativa: i64, pedido: &str) -> Result<(), BrainError> {
        self.conn.execute("UPDATE tasks SET request = ?2 WHERE id = ?1", params![tentativa, pedido])?;
        Ok(())
    }
}

#[cfg(test)]
#[path = "time_testes.rs"]
mod testes;
