//! O terminal de uma função: a pessoa fala direto com o Back, o Front, o Analista... sem Maestro no
//! meio. Cada um tem conversa, sessão e botão de parar próprios, e pode trabalhar junto com os outros.
//!
//! O papel, as skills, o modelo e as ferramentas são os do membro do time; só o texto muda, porque
//! aqui quem pede e quem lê a resposta é a pessoa.

use super::*;

const PROMPT: &str = include_str!("../brain/modelos/terminal.md");
const DEV: &str = include_str!("../brain/modelos/terminal-dev.md");
const ENTREVISTA: &str = include_str!("../brain/modelos/terminal-analista.md");
/// A skill de entrevista de Matt Pocock (MIT, a licença está ao lado), sem mudanças. Vai no texto, e não
/// como skill, porque o Analista a usa em toda conversa.
const GRILLING: &str = include_str!("../brain/modelos/grilling/SKILL.md");
const VISUAL: &str = include_str!("../brain/modelos/terminal-designer.md");
const CONTRATO_DO_BACK: &str = "\n- Criou ou mudou rota: mande cada uma em routes, no report_save, com o JSON de retorno campo por campo e os valores possíveis. O Front trabalha só por ele, sem abrir o seu código. Nenhuma rota mudou: routes vazio.";
const DUVIDAS: &str = include_str!("../brain/modelos/terminal-leitor.md");
const REVISAO: &str = include_str!("../brain/modelos/terminal-qa.md");
/// Cada documento que entra na mensagem, em caracteres.
const PLANO_MAX: usize = 8000;

/// O Maestro é a conversa do time.
pub fn tem_terminal(papel: &str) -> bool {
    ![ORQUESTRADOR, CONTEXTO, LEITURA, PAGINAS, BUSCAS, SOLO].contains(&papel)
}

/// O time e o papel de um id de terminal (`time--front`).
pub fn do_id<'a>(agentes: &'a [Agent], id: &str) -> Option<(&'a Agent, String)> {
    let (time, papel) = id.rsplit_once("--")?;
    let a = agentes.iter().find(|a| a.id == time)?;
    let existe = a.team.as_deref()?.iter().any(|m| m.role == papel);
    (existe && tem_terminal(papel)).then(|| (a, papel.to_string()))
}

pub(super) fn papel(papel: &str) -> Papel {
    match papel {
        "analista" => Papel::Entrevistador,
        LEITOR => Papel::LeitorDeCodigo,
        "qa" => Papel::Revisor,
        p => papel_de(p),
    }
}

/// `proprio`: o texto que a pessoa pôs no lugar do nosso para este membro.
pub(super) fn prompt(papel: &str, nome: &str, proprio: Option<&str>, extra: &str) -> String {
    let dev = |camada: &str, outra: &str| DEV.trim().replace("{CAMADA}", camada).replace("{OUTRA}", outra);
    let trabalho = match papel {
        "back" => dev("API, banco e regras de negócio", "Front") + &usa_o_leitor(papel) + CONTRATO_DO_BACK,
        "front" => dev("telas, componentes e estilo", "Back") + &usa_o_leitor(papel) + REFS_DO_FRONT + super::CONTRATO_NO_FRONT,
        "analista" => ENTREVISTA.trim().replace("{GRILLING}", GRILLING.splitn(3, "---\n").last().unwrap_or(GRILLING).trim()) + &usa_o_leitor("entrevista"),
        "designer" => VISUAL.trim().to_string() + &usa_o_leitor(papel),
        LEITOR => DUVIDAS.trim().to_string(),
        "qa" => REVISAO.trim().to_string() + &usa_o_leitor(papel),
        p => {
            let t = APOIO.iter().find(|(id, ..)| *id == p).map_or("", |(.., t)| t);
            format!("{t}\n- Onde o texto acima fala em tarefa ou em Maestro, entenda a pessoa. Em vez de BLOQUEADO:, diga a ela o que falta. Você não edita arquivos do projeto.{}", usa_o_leitor(p))
        }
    };
    let mut t = PROMPT.trim().replace("{NOME}", nome).replace("{TRABALHO}", &trabalho);
    for (titulo, texto) in [("A pessoa escreveu para este papel", proprio.unwrap_or("")), ("A pessoa escreveu para o time todo", extra)] {
        if !texto.trim().is_empty() {
            t.push_str(&format!("\n\n{titulo}:\n{}", texto.trim()));
        }
    }
    t
}

/// O que os outros terminais decidiram chega no começo da conversa e quando a pessoa fala nisso: pode ter sido gravado depois.
fn documentos_do_pedido(papel: &str, texto: &str, nova: bool) -> Vec<&'static str> {
    let texto = texto.to_lowercase();
    let fala = |l: &[&str]| nova || l.iter().any(|p| texto.contains(p));
    let mut docs = vec![];
    if (DEVS.contains(&papel) || papel == "designer") && fala(&["plano"]) {
        docs.push("plano");
    }
    if papel == "front" && fala(&["plano", "visual", "designer"]) {
        docs.push("visual");
    }
    docs
}

impl Time<'_> {
    pub(super) fn em_terminal(&self) -> bool {
        self.tela != self.agente.id
    }

    /// Uma mensagem da pessoa para uma função. Devolve o evento final da conversa.
    pub async fn conversar(&self, papel: &str, pedido: &str, sessao: Option<String>, parada: &mut Parada) -> Evento {
        let (mut texto, mut saida) = (pedido.to_string(), 0);
        for doc in documentos_do_pedido(papel, pedido, sessao.is_none()) {
            let projeto = self.projeto.to_string();
            if let Ok(Some((_, quando, corpo))) = brain(move |b| b.doc_stamp(&projeto, doc)).await {
                let nome = if doc == "plano" { "Plano do projeto" } else { "Visual decidido com o Designer" };
                texto.push_str(&format!("\n\n[{nome}, gravado em {quando} UTC. Siga-o se o pedido é sobre ele; se não, ignore.]\n{}", cortar(&corpo, PLANO_MAX)));
            }
        }
        let memoria = self.memoria(papel, pedido, sessao.is_none()).await;
        if let Some(m) = &memoria {
            texto.push_str(&format!("\n\n{m}"));
        }
        if sessao.is_none() && contexto::usa_mapa(papel) && !contexto::so_conversa(pedido) {
            // Com os relatórios na mão, o Leitor procura só o que falta.
            let pergunta = memoria.map_or(pedido.to_string(), |m| format!("{pedido}\n\n{m}"));
            texto = self.com_mapa(texto, &pergunta, &mut saida, parada).await;
            if parada.parou() {
                return Evento::Fim { sessao: None, erro: Some("Interrompido".into()), bloqueios: vec![] };
            }
        }
        if let Some(f) = self.ferramentas(papel, pedido, sessao.is_none()).await {
            texto.push_str(&format!("\n\n{f}"));
        }
        let inicio = brain(|b| b.agora()).await.ok();
        let r = self.rodar(papel, &texto, sessao.as_deref(), false, &mut saida, parada).await;
        if let Some(inicio) = inicio {
            self.guardar(papel, pedido, inicio, &r).await;
        }
        r.fim
    }

    /// Os relatórios que interessam a esta mensagem. Escolhidos pelo app, sem gastar modelo.
    pub(super) async fn memoria(&self, papel: &str, pedido: &str, nova: bool) -> Option<String> {
        let (projeto, id, pasta, pedido) = (self.projeto.to_string(), self.id(papel), self.pasta.to_path_buf(), pedido.to_string());
        let (bloco, n) = brain(move |b| b.deliveries_block(&projeto, &id, &pasta, &pedido, nova)).await.ok().flatten()?;
        self.avisar(papel, format!("Lembrou de {n} {} do projeto", if n == 1 { "relatório" } else { "relatórios" }));
        Some(bloco)
    }

    /// O que já foi feito uma vez e serve de novo para este pedido.
    pub(super) async fn ferramentas(&self, papel: &str, pedido: &str, nova: bool) -> Option<String> {
        let (projeto, pedido) = (self.projeto.to_string(), pedido.to_string());
        let roda = DEVS.contains(&papel) || matches!(papel, "qa" | "dados" | SOLO);
        let (bloco, n) = brain(move |b| b.tools_block(&projeto, &pedido, nova, roda)).await.ok().flatten()?;
        self.avisar(papel, if n == 1 { "Achou 1 ferramenta pronta".into() } else { format!("Achou {n} ferramentas prontas") });
        Some(bloco)
    }

    /// Junta ao relatório o que o app viu. Mudou arquivo e não deixou relatório: o app faz um com a resposta dele.
    async fn guardar(&self, papel: &str, pedido: &str, inicio: String, r: &Resultado) {
        let editados: Vec<String> = r.atividade.arquivos.iter().filter(|a| a.editado).map(|a| a.nome.clone()).collect();
        let automatico = (!editados.is_empty()).then(|| relatorio_do_app(pedido, r, &editados, self.pasta));
        let (projeto, id, pasta, tarefa) = (self.projeto.to_string(), self.id(papel), self.pasta.to_path_buf(), r.tarefa);
        let feito = brain(move |b| {
            let mut novos: Vec<i64> = b.deliveries_since(&projeto, &id, &inicio)?.into_iter().map(|(i, _)| i).collect();
            let mut titulo = None;
            let mut sem_contrato = false;
            if let (true, Some(d)) = (novos.is_empty(), automatico) {
                sem_contrato = id.ends_with("--back") && mexeu_em_rota(&pasta, &editados);
                novos.push(b.save_delivery(&projeto, &id, &pasta, &d)?);
                titulo = Some(d.title);
            }
            // Mais de um assunto na mesma mensagem: os arquivos que sobram ficam no último.
            if let Some(ultimo) = novos.last() {
                b.complete_delivery(*ultimo, tarefa, &pasta, &editados)?;
            }
            Ok(titulo.map(|t| (t, sem_contrato)))
        })
        .await;
        match feito {
            Ok(Some((t, sem_contrato))) => {
                self.avisar(papel, format!("Guardou na memória: {}", cortar(&t, 80)));
                // Só avisa: cobrar aqui releria a conversa inteira, e ele pode não ter terminado.
                if sem_contrato {
                    self.avisar(papel, "Mexeu em rota e não deixou o contrato para o Front. Se terminou, peça: \"grave o relatório com as rotas\"".into());
                }
            }
            Ok(None) => {}
            Err(e) => eprintln!("cérebro: não guardou o relatório: {e}"),
        }
    }
}

fn relatorio_do_app(pedido: &str, r: &Resultado, editados: &[String], pasta: &Path) -> crate::brain::entregas::Entrega {
    use crate::brain::entregas::{ponteiros_de, Entrega};
    let parou = !matches!(&r.fim, Evento::Fim { erro: None, .. });
    let resultado = match (parou, r.resposta.trim()) {
        (true, _) => "Parou antes de terminar. Os arquivos apontados podem estar pela metade: confira antes de continuar.",
        (_, "") => "Mudou os arquivos apontados e não explicou.",
        (_, t) => t,
    };
    Entrega {
        title: cortar(pedido.lines().next().unwrap_or(pedido), 100),
        asked: pedido.into(),
        result: resultado.into(),
        outcome: if parou { "partial" } else { "untested" }.into(),
        pointers: ponteiros_de(pasta, editados, &[]),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brain::time::{padrao, AREAS};

    #[test]
    fn toda_funcao_tem_texto_e_so_quem_escreve_codigo_edita() {
        for m in padrao().iter().filter(|m| tem_terminal(&m.role)) {
            let t = prompt(&m.role, &m.name, Some("Meu jeito."), "Do time.");
            assert!(!t.contains('{') && t.contains("Meu jeito.") && t.ends_with("Do time."), "{}", m.role);
            let args = crate::agentes::args_do_papel(papel(&m.role));
            let tools = args[args.iter().position(|a| *a == "--tools").unwrap() + 1];
            assert_eq!(tools.contains("Edit"), DEVS.contains(&m.role.as_str()), "{}", m.role);
            assert!(tools.contains("Read"), "{} precisa ler o projeto", m.role);
        }
        let a = prompt("analista", "Analista", None, "");
        assert!(a.contains("design tree") && a.contains("frontier is empty") && !a.contains("name: grilling"));
        assert!(AREAS.iter().all(|a| tem_terminal(a)) && tem_terminal(LEITOR));
        assert!(!tem_terminal(ORQUESTRADOR) && !tem_terminal(CONTEXTO) && !tem_terminal(SOLO));
    }

    #[test]
    fn documentos_vao_no_comeco_ou_quando_falam_neles() {
        assert_eq!(documentos_do_pedido("front", "arrume o botão", true), ["plano", "visual"]);
        assert_eq!(documentos_do_pedido("front", "use o Visual novo", false), ["visual"]);
        assert_eq!(documentos_do_pedido("back", "Siga o Plano", false), ["plano"]);
        assert_eq!(documentos_do_pedido("designer", "siga o plano", false), ["plano"]);
        assert!(documentos_do_pedido("back", "e agora?", false).is_empty() && documentos_do_pedido("qa", "siga o plano", true).is_empty());
    }

    #[test]
    fn sem_relatorio_o_app_faz_um_com_a_resposta() {
        let raiz = Path::new(env!("CARGO_MANIFEST_DIR"));
        let fim = |erro: Option<&str>, resposta: &str| Resultado { resposta: resposta.into(), ..Evento::Fim { sessao: None, erro: erro.map(Into::into), bloqueios: vec![] }.into() };
        let d = relatorio_do_app("Arrume a porta\nmais", &fim(None, "Troquei a porta"), &["src/lib.rs".into(), "nao/existe.rs".into()], raiz);
        assert_eq!((d.title.as_str(), d.result.as_str(), d.outcome.as_str(), d.pointers.len()), ("Arrume a porta", "Troquei a porta", "untested", 1));
        let d = relatorio_do_app("x", &fim(Some("Interrompido"), ""), &["src/lib.rs".into()], raiz);
        assert!(d.outcome == "partial" && d.result.starts_with("Parou antes"));
    }

    #[test]
    fn planejar_a_tela_e_so_do_designer() {
        let l = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let v = String::new;
        let a = Agent {
            skills: Some(l(&["design-planejar", "design-layout"])),
            id: v(), name: v(), project: v(), engine: v(), shape: v(), color: v(), instructions: v(), created_at: v(),
            folder: None, repo_url: None, auto_mode: false, pinned: false, team: None,
        };
        assert_eq!(pecas_do_papel(&a, "front").unwrap(), ["design-layout"]);
        for s in ["design-planejar", "design-auditoria", "design-layout", "design-cores", "design-tipografia"] {
            assert!(pecas_do_papel(&a, "designer").unwrap().contains(&s.to_string()), "{s}");
        }
        assert!(pecas_do_papel(&a, SOLO).unwrap().contains(&"design-planejar".to_string()));
    }
}
