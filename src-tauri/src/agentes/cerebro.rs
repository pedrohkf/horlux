//! O cérebro de um membro do time, mostrado como uma pasta de arquivos no
//! terminal dele: o papel, as skills, o que ele lembra e os documentos que lê.
//! Cada texto sai da mesma fonte que o motor usa (`time.rs`), então o que a
//! pessoa vê é o que o agente recebe.

use serde::Serialize;

use super::args_do_papel;
use super::time::{papel_de, pecas_do_papel, prompt_do_papel};
use crate::brain::db::{Agent, Brain, BrainError, MemoryEdit};
use crate::brain::documentos::pode_ler;
use crate::brain::time::{id_do_membro, Membro};
use crate::skills::{self, SkillEntrada};

/// O prompt vai na linha de comando do Claude Code, e o Windows a limita a 32 mil caracteres.
const PROMPT_MAX: usize = 12_000;
const MEMORIA_MAX: usize = 64 * 1024;

#[derive(Debug, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Arquivo {
    /// `papel`, `time`, `ferramentas`, `skill:<slug>`, `memoria:<id>` ou `doc:<nome>`.
    pub id: String,
    /// `instrucoes`, `skills`, `memorias` ou `documentos`.
    pub pasta: &'static str,
    pub nome: String,
    pub texto: String,
    pub editavel: bool,
    /// O que saber sobre ele.
    pub nota: String,
    /// O que a mudança alcança: aparece antes de editar e de salvar.
    pub aviso: String,
    /// O texto que veio com o app, se a pessoa trocou.
    pub original: Option<String>,
}

fn membro<'a>(a: &'a Agent, papel: &str) -> Result<&'a Membro, String> {
    a.team.iter().flatten().find(|m| m.role == papel).ok_or_else(|| "Este agente não faz parte do time".into())
}

fn agente(b: &Brain, id: &str) -> Result<Agent, String> {
    b.list_agents().map_err(|e| e.to_string())?.into_iter().find(|a| a.id == id).ok_or_else(|| "Agente não encontrado".into())
}

/// As regras de ferramenta como o Claude Code as recebe, em texto para gente ler.
fn ferramentas(m: &Membro) -> String {
    let args = args_do_papel(papel_de(&m.role));
    let valor = |opcao: &str| args.iter().position(|a| *a == opcao).and_then(|i| args.get(i + 1)).copied().unwrap_or("");
    let lista = |t: &str, sep: char| t.split(sep).filter(|x| !x.is_empty()).map(|x| format!("- `{}`", x.trim_start_matches("mcp__horlux__"))).collect::<Vec<_>>().join("\n");
    let livres = valor("--allowedTools");
    let pedem = valor("--tools").split(',').filter(|t| !livres.split(' ').any(|l| l == *t)).collect::<Vec<_>>().join(",");
    let mut t = format!("# Ferramentas\n\nModelo: `{}`\n\n## Usa sem perguntar\n\n{}", m.model.as_deref().unwrap_or("o seu padrão no Claude Code"), lista(livres, ' '));
    if !pedem.is_empty() {
        t.push_str(&format!("\n\n## Pede a sua permissão\n\n{}", lista(&pedem, ',')));
    }
    t
}

fn arquivos(b: &Brain, a: &Agent, papel: &str, instaladas: &[skills::Skill]) -> Result<Vec<Arquivo>, String> {
    let m = membro(a, papel)?;
    let texto_do_banco = |e: BrainError| e.to_string();
    let original = prompt_do_papel(papel, None, "");
    let mut l = vec![
        Arquivo {
            id: "papel".into(),
            pasta: "instrucoes",
            nome: "papel.md".into(),
            texto: prompt_do_papel(papel, m.prompt.as_deref(), ""),
            editavel: true,
            nota: if m.prompt.is_some() { "Alterado por você" } else { "Veio com o app" }.into(),
            aviso: format!("É o que {} recebe em toda tarefa. O app conta com alguns sinais deste texto, como BLOQUEADO: e DÚVIDA:. Se eles saírem, o time pode travar.", m.name),
            original: m.prompt.is_some().then_some(original),
        },
        Arquivo {
            id: "time".into(),
            pasta: "instrucoes",
            nome: "time.md".into(),
            texto: a.instructions.trim().into(),
            editavel: true,
            nota: "Vai junto do papel de cada membro".into(),
            aviso: "Vale para o time inteiro, não só para este agente.".into(),
            ..Default::default()
        },
        Arquivo { id: "ferramentas".into(), pasta: "instrucoes", nome: "ferramentas.md".into(), texto: ferramentas(m), nota: "Definido pelo app".into(), ..Default::default() },
    ];
    for slug in pecas_do_papel(a, papel)? {
        // Criada em outro PC ou já removida: o agente também segue sem ela.
        let Some(s) = instaladas.iter().find(|s| s.slug == slug) else { continue };
        let mut aviso = String::from("Vale para todos os agentes deste computador que usam esta skill.");
        if !s.instalada {
            aviso.push_str(" Ela também passa a contar como instalada.");
        }
        l.push(Arquivo {
            id: format!("skill:{slug}"),
            pasta: "skills",
            nome: format!("{slug}.md"),
            texto: s.conteudo.clone(),
            editavel: true,
            nota: s.descricao.clone(),
            aviso,
            ..Default::default()
        });
    }
    for (id, titulo, texto, status) in b.memories_of(&id_do_membro(&a.id, papel)).map_err(texto_do_banco)? {
        l.push(Arquivo {
            id: format!("memoria:{id}"),
            pasta: "memorias",
            nome: titulo,
            texto,
            editavel: true,
            nota: match status.as_str() {
                "NEEDS_VERIFICATION" => "Precisa ser conferida",
                "DISPUTED" => "Contestada",
                _ => "Escrita por este agente",
            }
            .into(),
            aviso: "Os outros agentes também encontram esta memória quando pesquisam.".into(),
            ..Default::default()
        });
    }
    let mut documento = |nome: &str, nota: &str| {
        // Sem o documento ainda, `read_doc` devolve erro: não há o que mostrar.
        if let Some(texto) = pode_ler(papel, nome).then(|| b.read_doc(&a.project, papel, nome, "").ok()).flatten() {
            l.push(Arquivo { id: format!("doc:{nome}"), pasta: "documentos", nome: format!("{nome}.md"), texto, nota: nota.into(), ..Default::default() });
        }
    };
    for nome in ["regras", "escopo", "arquitetura", "mercado"] {
        documento(nome, "Muda na tela Documentos, com a sua aprovação");
    }
    documento("visual", "O Designer grava, no terminal dele");
    Ok(l)
}

/// Grava só se o arquivo ainda for o que a pessoa abriu: um agente pode ter mexido nele nesse meio-tempo.
fn salvar(b: &Brain, a: &Agent, papel: &str, id: &str, antes: &str, depois: &str) -> Result<(), String> {
    let lista = skills::skills_listar()?;
    let atual = arquivos(b, a, papel, &lista)?.into_iter().find(|x| x.id == id).ok_or("Este arquivo não existe mais")?;
    if !atual.editavel {
        return Err("Este arquivo é só para leitura".into());
    }
    if atual.texto != antes {
        return Err("Este arquivo mudou enquanto você editava. Copie o seu texto, descarte e abra de novo".into());
    }
    let max = if matches!(id, "papel" | "time") { PROMPT_MAX } else { MEMORIA_MAX };
    if depois.len() > max {
        return Err(format!("Texto grande demais: até {} mil caracteres", max / 1000));
    }
    if id != "time" && depois.trim().is_empty() {
        return Err("O arquivo não pode ficar vazio".into());
    }
    let banco = |r: Result<(), BrainError>| r.map_err(|e| e.to_string());
    match id.split_once(':') {
        None if id == "papel" => {
            let novo = depois.trim();
            // Igual ao do app: volta a acompanhar as versões novas dele.
            banco(b.set_member_prompt(&a.id, papel, Some(novo).filter(|t| *t != prompt_do_papel(papel, None, ""))))
        }
        None if id == "time" => banco(b.set_agent_instructions(&a.id, depois)),
        Some(("skill", slug)) => {
            let s = lista.into_iter().find(|s| s.slug == slug).ok_or("Esta skill não existe mais")?;
            if !s.instalada {
                skills::skills_instalar(slug.into())?;
            }
            skills::skills_salvar(SkillEntrada { slug: Some(s.slug), nome: s.nome, descricao: s.descricao, categoria: s.categoria, conteudo: depois.into(), area: Some(s.area) }).map(|_| ())
        }
        Some(("memoria", n)) => banco(b.edit(n.parse().map_err(|_| "Memória inválida")?, &MemoryEdit { content: Some(depois), ..Default::default() })),
        _ => Err("Este arquivo não pode ser editado".into()),
    }
}

#[tauri::command(async)]
pub fn cerebro_abrir(time: String, papel: String) -> Result<Vec<Arquivo>, String> {
    let b = Brain::open_default().map_err(|e| e.to_string())?;
    arquivos(&b, &agente(&b, &time)?, &papel, &skills::skills_listar()?)
}

#[tauri::command(async)]
pub fn cerebro_salvar(time: String, papel: String, arquivo: String, antes: String, depois: String) -> Result<(), String> {
    let b = Brain::open_default().map_err(|e| e.to_string())?;
    salvar(&b, &agente(&b, &time)?, &papel, &arquivo, &antes, &depois)
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::brain::db::{NewAgent, NewMemory};

    fn time(nome: &str) -> (Brain, Agent) {
        let d = std::env::temp_dir().join(format!("horlux-cerebro-{}-{nome}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let b = Brain::open(&d.join("brain.db")).unwrap();
        let a = b
            .create_agent(&NewAgent { name: "Time".into(), project: "app".into(), engine: "claude-code".into(), team: Some(crate::brain::time::padrao()), ..Default::default() })
            .unwrap();
        (b, a)
    }

    fn abrir(b: &Brain, papel: &str) -> Vec<Arquivo> {
        arquivos(b, &agente(b, "time").unwrap(), papel, &[]).unwrap()
    }

    fn texto(l: &[Arquivo], id: &str) -> String {
        l.iter().find(|x| x.id == id).unwrap().texto.clone()
    }

    #[test]
    fn papel_trocado_vale_so_para_o_membro_e_volta_ao_original() {
        let (b, a) = time("papel");
        let (original, do_back) = (texto(&abrir(&b, "qa"), "papel"), texto(&abrir(&b, "back"), "papel"));
        salvar(&b, &a, "qa", "papel", &original, "Só confira os testes.\n").unwrap();
        let a = agente(&b, "time").unwrap();
        let qa = abrir(&b, "qa");
        assert_eq!(texto(&qa, "papel"), "Só confira os testes.");
        assert_eq!(qa[0].original.as_deref(), Some(original.as_str()));
        assert_eq!(texto(&abrir(&b, "back"), "papel"), do_back);
        assert!(salvar(&b, &a, "qa", "papel", &original, "x").unwrap_err().contains("mudou"), "a pessoa partiu de um texto velho");
        assert!(salvar(&b, &a, "qa", "papel", "Só confira os testes.", "  ").is_err());
        salvar(&b, &a, "qa", "papel", "Só confira os testes.", &original).unwrap();
        assert_eq!(membro(&agente(&b, "time").unwrap(), "qa").unwrap().prompt, None);
    }

    #[test]
    fn texto_do_time_vale_para_todos_e_pode_ficar_vazio() {
        let (b, a) = time("todos");
        salvar(&b, &a, "back", "time", "", "Responda curto.").unwrap();
        assert_eq!(texto(&abrir(&b, "front"), "time"), "Responda curto.");
        salvar(&b, &agente(&b, "time").unwrap(), "front", "time", "Responda curto.", "").unwrap();
        assert_eq!(texto(&abrir(&b, "back"), "time"), "");
    }

    #[test]
    fn cada_membro_ve_so_as_proprias_memorias() {
        let (b, a) = time("memorias");
        let m = |agente| NewMemory { project: "app", scope: "general", kind: "DECISION", title: "Cache", summary: None, content: "Cache de 30s", sources: "", commit_ref: None, supersedes: None, agent: Some(agente), priority: None };
        let id = b.save(&m("time--back")).unwrap();
        let velha = b.save(&m("time--back")).unwrap();
        b.set_status(velha, "INVALIDATED").unwrap();
        let memorias = |papel| abrir(&b, papel).into_iter().filter(|x| x.pasta == "memorias").map(|x| x.id).collect::<Vec<_>>();
        assert_eq!(memorias("back"), [format!("memoria:{id}")]);
        assert!(memorias("front").is_empty());
        salvar(&b, &a, "back", &format!("memoria:{id}"), "Cache de 30s", "Cache de 60s").unwrap();
        assert_eq!(b.read(id).unwrap().unwrap().content, "Cache de 60s");
        assert!(salvar(&b, &a, "front", &format!("memoria:{id}"), "Cache de 60s", "x").is_err(), "não é dele");
    }

    #[test]
    fn documento_e_ferramentas_sao_so_leitura() {
        let (b, a) = time("docs");
        b.write_doc("app", "po", "time--po", "O mínimo é o login.").unwrap();
        let po = abrir(&b, "po");
        assert!(texto(&po, "doc:escopo").contains("O mínimo é o login."));
        assert!(!abrir(&b, "back").iter().any(|x| x.id == "doc:escopo"), "o back não lê o escopo");
        assert!(salvar(&b, &a, "po", "doc:escopo", &texto(&po, "doc:escopo"), "x").unwrap_err().contains("leitura"));
        let t = texto(&abrir(&b, "back"), "ferramentas");
        let (livres, pedem) = t.split_once("## Pede a sua permissão").unwrap();
        assert!(livres.contains("`Read`") && !livres.contains("`Bash`") && pedem.contains("`Bash`") && !pedem.contains("`Read`"), "{t}");
    }
}
