//! Modelos prontos de agente. É a fonte única: a interface (formulário do "+")
//! e o servidor MCP (ferramenta `create_agent`) leem a mesma lista, então um
//! agente criado por qualquer caminho sai igual.

use serde::Serialize;

use super::db::NewAgent;

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Modelo {
    pub id: &'static str,
    pub label: &'static str,
    pub descricao: &'static str,
    pub forma: &'static str,
    pub cor: &'static str,
    pub instrucoes: &'static str,
    /// Skills com que o agente nasce. `None`: todas as instaladas.
    pub skills: Option<&'static [&'static str]>,
    /// Um time de agentes no lugar de um só (`time::padrao`).
    #[serde(serialize_with = "membros")]
    pub time: bool,
}

/// A interface recebe os membros, para mostrar as três carinhas antes de criar.
fn membros<S: serde::Serializer>(time: &bool, s: S) -> Result<S::Ok, S::Error> {
    time.then(super::time::padrao).serialize(s)
}

const BASE: Modelo =
    Modelo { id: "", label: "", descricao: "", forma: "circulo", cor: "#8e8e93", instrucoes: "", skills: None, time: false };

pub const MODELOS: &[Modelo] = &[
    Modelo {
        id: "time",
        label: "Time",
        descricao: "O time inteiro num contato: o Maestro divide, um agente faz por vez e o QA confere.",
        forma: "triangulo",
        cor: "#bf5af2",
        // Cada papel tem as instruções dele (`agentes::time`); aqui só entram as extras da pessoa.
        skills: Some(&["design-layout", "design-textos", "design-referencias"]),
        time: true,
        ..BASE
    },
    Modelo {
        id: "geral",
        label: "Geral",
        descricao: "Sem papel definido: conversa e trabalha no projeto.",
        forma: "circulo",
        cor: "#8e8e93",
        instrucoes: "",
        ..BASE
    },
    Modelo {
        id: "revisor",
        label: "Revisor de código",
        descricao: "Lê o diff e aponta bugs, riscos e simplificações. Não altera arquivos.",
        forma: "quadrado",
        cor: "#5e5ce6",
        instrucoes: "Você revisa código. Leia as mudanças, procure bugs de lógica, casos de borda, falhas de segurança e código repetido. Aponte cada problema com arquivo, linha e um exemplo concreto de quando falha. Não edite arquivos e não elogie por padrão: se não achou nada, diga isso.",
        ..BASE
    },
    Modelo {
        id: "testador",
        label: "Testador",
        descricao: "Escreve e roda testes, e diz o que passou e o que falhou.",
        forma: "gota",
        cor: "#30d158",
        instrucoes: "Você escreve e roda testes. Rode a suíte do projeto antes e depois de mudar algo e relate o resultado real, com a saída dos testes que falharam. Nunca diga que passou sem ter rodado. Prefira testes que falhariam se o comportamento quebrasse.",
        ..BASE
    },
    Modelo {
        id: "pesquisador",
        label: "Pesquisador",
        descricao: "Investiga uma dúvida no código e na web e registra o que achou no cérebro.",
        forma: "triangulo",
        cor: "#ff9f0a",
        instrucoes: "Você pesquisa. Antes de investigar, procure no cérebro (search). Responda com o que achou, a fonte de cada afirmação e o que ficou sem resposta. Grave no cérebro só fatos específicos e verificáveis, com a fonte.",
        ..BASE
    },
    Modelo {
        id: "designer",
        label: "Designer",
        descricao: "Escreve prompts de tela para o Gemini gerar a imagem, avalia prints e guarda referências de design.",
        forma: "blob",
        cor: "#bf5af2",
        // Texto longo: fica num arquivo próprio para editar sem mexer em Rust.
        instrucoes: include_str!("modelos/designer.md"),
        skills: Some(&["design-referencias", "design-planejar", "design-critica"]),
        ..BASE
    },
    Modelo {
        id: "front-ui",
        label: "Front UI/UX",
        descricao: "Cria e melhora telas no código: layout, tipografia, textos e estados. Não mexe na paleta.",
        forma: "quadrado",
        cor: "#0a84ff",
        instrucoes: concat!(include_str!("modelos/front-ui.md"), include_str!("modelos/front-comum.md")),
        skills: Some(&["design-layout", "design-tipografia", "design-textos", "design-critica", "design-acabamento", "design-documentar", "design-referencias"]),
        ..BASE
    },
    Modelo {
        id: "front-cores",
        label: "Front Cores",
        descricao: "Cuida da paleta, dos temas e do contraste no código. Não mexe na estrutura.",
        forma: "gota",
        cor: "#ff375f",
        instrucoes: concat!(include_str!("modelos/front-cores.md"), include_str!("modelos/front-comum.md")),
        skills: Some(&["design-cores", "design-auditoria"]),
        ..BASE
    },
    Modelo {
        id: "golang",
        label: "Go (Scot)",
        descricao: "Especialista em Golang: escreve, revisa e testa código Go idiomático e confere com go vet e go test.",
        forma: "quadrado",
        cor: "#00add8",
        instrucoes: include_str!("modelos/golang.md"),
        ..BASE
    },
];

pub fn modelo(id: &str) -> Option<&'static Modelo> {
    MODELOS.iter().find(|m| m.id == id)
}

/// Monta o agente a partir de um modelo. O que vier em `base` (nome, projeto,
/// motor, pasta, instruções extras) prevalece; forma, cor, skills e instruções vêm do
/// modelo quando `base` não as traz.
pub fn aplicar(id: &str, mut base: NewAgent) -> Result<NewAgent, String> {
    let m = modelo(id).ok_or_else(|| {
        let ids: Vec<&str> = MODELOS.iter().map(|m| m.id).collect();
        format!("Modelo '{id}' não existe. Use: {}", ids.join(", "))
    })?;
    base.shape.get_or_insert_with(|| m.forma.to_string());
    base.color.get_or_insert_with(|| m.cor.to_string());
    if base.skills.is_none() {
        base.skills = m.skills.map(|l| l.iter().map(|s| s.to_string()).collect());
    }
    if m.time && base.team.is_none() {
        base.team = Some(super::time::padrao());
    }
    base.instructions = match (m.instrucoes, base.instructions.trim()) {
        (m, "") => m.to_string(),
        ("", extra) => extra.to_string(),
        (m, extra) => format!("{m}\n\n{extra}"),
    };
    Ok(base)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> NewAgent {
        NewAgent { name: "R".into(), project: "p".into(), engine: "claude-code".into(), ..Default::default() }
    }

    #[test]
    fn every_template_is_valid_for_the_database() {
        for m in MODELOS {
            let n = aplicar(m.id, base()).unwrap();
            assert!(super::super::db::SHAPES.contains(&n.shape.as_deref().unwrap()), "{}", m.id);
            assert!(n.color.as_deref().unwrap().len() == 7, "{}", m.id);
            for s in m.skills.unwrap_or_default() {
                assert!(crate::skills::no_catalogo(s), "{}: {s}", m.id);
            }
        }
    }

    #[test]
    fn template_fills_gaps_and_joins_extra_instructions() {
        let n = aplicar("revisor", NewAgent { instructions: "Foque no Rust.".into(), color: Some("#000000".into()), ..base() }).unwrap();
        assert_eq!(n.shape.as_deref(), Some("quadrado"));
        assert_eq!(n.color.as_deref(), Some("#000000"), "o que o usuário pediu vence");
        assert!(n.instructions.starts_with("Você revisa código"));
        assert!(n.instructions.ends_with("Foque no Rust."));
        assert!(aplicar("inexistente", base()).is_err());
    }
}
