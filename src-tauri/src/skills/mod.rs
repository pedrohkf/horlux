//! Skills: instruções prontas que os agentes seguem quando a tarefa pede.
//!
//! As instaladas formam um plugin do Claude Code em `~/.horlux/skills`, que só
//! os agentes do Horlux carregam (`--plugin-dir`): nada é escrito no `~/.claude`
//! da pessoa. O marketplace é o `CATALOGO`, que vem embutido no app.
//!
//! O `SKILL.md` leva só nome e descrição; o que é da tela (nome bonito e
//! categoria) fica no `horlux.json` ao lado.
//!
//! Cada agente pode ter a própria lista de skills (as "peças"). Nesse caso ele
//! carrega um plugin só dele, em `~/.horlux/skills-agentes/<id>`, refeito a cada
//! resposta (`plugin_do_agente`).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::brain::db::{default_path, slug};

const MAX_CONTEUDO: usize = 64 * 1024;
const MAX_DESCRICAO: usize = 500;
const MAX_NOME: usize = 60;
const OUTRAS: &str = "Outras";
const TODOS: &str = "todos";
const AREAS: &[&str] = &[TODOS, "front", "back", "mercado"];

struct DoCatalogo {
    slug: &'static str,
    nome: &'static str,
    descricao: &'static str,
    categoria: &'static str,
    conteudo: &'static str,
    /// Arquivos que vão junto do `SKILL.md`: (caminho, texto).
    arquivos: &'static [(&'static str, &'static str)],
    /// Num time, quem recebe: `front`, `back`, `mercado` ou `todos` (front e back).
    area: &'static str,
    /// Autor e licença, quando a skill não é nossa.
    credito: Option<&'static str>,
}

/// O que toda peça da Impeccable leva junto. A licença dela (Apache 2.0) pede
/// que o texto da licença e o aviso de mudanças acompanhem a cópia.
const IMPECCABLE: &[(&str, &str)] = &[
    ("referencias/base.md", include_str!("catalogo/impeccable/base.md")),
    ("LICENSE", include_str!("catalogo/impeccable/LICENSE")),
    ("AVISO.md", include_str!("catalogo/impeccable/AVISO.md")),
];
const IMPECCABLE_CRITICA: &[(&str, &str)] = &[
    IMPECCABLE[0],
    IMPECCABLE[1],
    IMPECCABLE[2],
    ("referencias/rubrica.md", include_str!("catalogo/impeccable/rubrica.md")),
];

macro_rules! impeccable {
    ($slug:literal, $nome:literal, $arquivos:expr, $descricao:literal) => {
        DoCatalogo {
            slug: $slug,
            nome: $nome,
            descricao: $descricao,
            categoria: "Impeccable",
            conteudo: include_str!(concat!("catalogo/impeccable/", $slug, ".md")),
            arquivos: $arquivos,
            area: "front",
            credito: Some("Impeccable, de Paul Bakaus (Apache 2.0), adaptada"),
        }
    };
}

const CATALOGO: &[DoCatalogo] = &[
    DoCatalogo {
        slug: "design-referencias",
        nome: "Referências visuais",
        descricao: "Pesquisa, guarda e consulta referências de design por assunto (dashboard, login), com ficha de espaçamento, cores e tipografia. Use ao criar ou redesenhar uma tela, quando a pessoa mandar imagem ou link de inspiração, ou pedir opções de estilo.",
        categoria: "Design",
        conteudo: include_str!("catalogo/design-referencias.md"),
        arquivos: &[],
        area: "front",
        credito: None,
    },
    DoCatalogo {
        slug: "mercado-pesquisa",
        nome: "Pesquisa de mercado",
        descricao: "Guia uma pesquisa de mercado: as palavras do setor, seis ângulos de busca, que fonte vale e como chegar ao veredito com provas. Use para saber se vale a pena construir algo, quem já faz e por quanto.",
        categoria: "Pesquisa",
        conteudo: include_str!("catalogo/mercado-pesquisa.md"),
        arquivos: &[],
        area: "mercado",
        credito: None,
    },
    impeccable!("design-layout", "Layout", IMPECCABLE, "Acerta espaçamento, ritmo, agrupamento e hierarquia de uma tela. Use quando a tela está apertada, bagunçada ou sem ordem de leitura."),
    impeccable!("design-cores", "Cores", IMPECCABLE, "Define a paleta e o papel de cada cor, no tema claro e no escuro. Use para escolher, trocar ou organizar cores e contraste."),
    impeccable!("design-tipografia", "Tipografia", IMPECCABLE, "Acerta fontes, tamanhos, pesos e medida de leitura. Use quando os textos se confundem ou cansam de ler."),
    impeccable!("design-textos", "Textos da tela", IMPECCABLE, "Reescreve rótulos, botões, erros e telas vazias para ficarem claros. Use quando o texto da interface confunde."),
    impeccable!("design-animacao", "Animação", IMPECCABLE, "Cria movimento com função: retorno, mudança de estado e continuidade. Use ao animar ou revisar animações da interface."),
    impeccable!("design-critica", "Crítica de design", IMPECCABLE_CRITICA, "Avalia uma tela a fundo, com nota por heurística e problemas por gravidade. Use para uma revisão completa de UX, sem editar arquivos."),
    impeccable!("design-auditoria", "Auditoria técnica", IMPECCABLE, "Confere acessibilidade, desempenho, temas e responsividade no código da tela. Use antes de publicar uma interface."),
    impeccable!("design-acabamento", "Acabamento", IMPECCABLE, "Passada final: estados, alinhamento, consistência e detalhes. Use quando a tela já funciona e falta ficar pronta."),
    impeccable!("design-planejar", "Planejar tela", IMPECCABLE, "Conversa sobre objetivo, público e limites e entrega um resumo da tela, sem código. Use antes de desenhar algo novo."),
    impeccable!("design-documentar", "Documentar o visual", IMPECCABLE, "Lê o código e escreve o DESIGN.md com cores, fontes, espaços e componentes. Use quando o projeto não tem um ou ele ficou velho."),
    impeccable!("design-extrair", "Extrair componentes", IMPECCABLE, "Junta o que se repete em componentes e tokens. Use quando a mesma coisa foi feita de vários jeitos."),
    impeccable!("design-adaptar", "Adaptar telas", IMPECCABLE, "Repensa a tela para celular, tablet, desktop ou outro contexto. Use quando ela só funciona em um tamanho."),
    impeccable!("design-boas-vindas", "Primeiro uso", IMPECCABLE, "Cria boas-vindas e telas vazias que levam a pessoa ao primeiro resultado. Use em cadastro, tutorial e estado vazio."),
    impeccable!("design-ousar", "Mais ousado", IMPECCABLE, "Dá mais força a uma parte da tela sem mexer no resto. Use quando o visual está sem graça."),
    impeccable!("design-suavizar", "Mais calmo", IMPECCABLE, "Baixa a intensidade sem perder a personalidade. Use quando a tela está pesada ou chamativa demais."),
    impeccable!("design-enxugar", "Enxugar", IMPECCABLE, "Tira o que não faz falta e deixa o essencial. Use quando a tela tem coisa demais."),
    impeccable!("design-encanto", "Encanto", IMPECCABLE, "Acrescenta personalidade em momentos que merecem. Use quando a tela funciona, mas não marca."),
    impeccable!("design-impressionar", "Impressionar", IMPECCABLE, "Efeitos e técnicas ambiciosas, com a sua escolha antes de construir. Use quando quiser ir além do comum."),
    impeccable!("design-resistencia", "Resistência", IMPECCABLE, "Prepara a tela para erros, textos longos, idiomas e internet ruim. Use antes de colocar na mão de gente de verdade."),
    impeccable!("design-desempenho", "Desempenho", IMPECCABLE, "Mede e corrige o que deixa a interface lenta. Use quando a tela demora ou engasga."),
];

/// Papéis do agente único. Fora do marketplace: o app os põe sozinho, e a pessoa não os instala.
const PAPEIS: &[DoCatalogo] = &[
    DoCatalogo {
        slug: "papel-produto",
        nome: "Papel de produto",
        descricao: "Define escopo, o que fica de fora e critérios de aceite. Use só quando a ideia ainda é vaga.",
        categoria: "Papéis",
        conteudo: include_str!("catalogo/papel-produto.md"),
        arquivos: &[],
        area: TODOS,
        credito: None,
    },
    DoCatalogo {
        slug: "papel-arquitetura",
        nome: "Papel de arquitetura",
        descricao: "Fecha contratos, modelo de dados, riscos e etapas. Use só em mudança grande ou que cruza muitos arquivos.",
        categoria: "Papéis",
        conteudo: include_str!("catalogo/papel-arquitetura.md"),
        arquivos: &[],
        area: TODOS,
        credito: None,
    },
];

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Skill {
    pub slug: String,
    pub nome: String,
    pub descricao: String,
    pub categoria: String,
    pub conteudo: String,
    pub instalada: bool,
    pub do_catalogo: bool,
    /// Num time, quem recebe: `front`, `back`, `mercado` ou `todos` (front e back).
    pub area: String,
    pub credito: Option<&'static str>,
}

/// O que a pessoa preenche. Sem `slug`: skill nova.
#[derive(Debug, Deserialize)]
pub struct SkillEntrada {
    pub slug: Option<String>,
    pub nome: String,
    pub descricao: String,
    pub categoria: String,
    pub conteudo: String,
    /// Vazio: fica como estava.
    #[serde(default)]
    pub area: Option<String>,
}

#[derive(Default, Serialize, Deserialize)]
struct Extra {
    nome: Option<String>,
    categoria: Option<String>,
    area: Option<String>,
}

#[cfg(test)]
pub fn no_catalogo(slug: &str) -> bool {
    CATALOGO.iter().any(|c| c.slug == slug)
}

fn raiz() -> Result<PathBuf, String> {
    let db = default_path().map_err(|e| e.to_string())?;
    Ok(db.parent().map(Path::to_path_buf).unwrap_or_default().join("skills"))
}

/// Pasta do plugin para o `--plugin-dir`, se houver alguma skill instalada.
pub fn plugin_dir() -> Option<PathBuf> {
    let r = raiz().ok()?;
    (!instaladas(&r).is_empty()).then_some(r)
}

/// Pasta do plugin de um agente. `pecas` vazio (`None`): todas as instaladas.
pub fn plugin_do_agente(id: &str, pecas: Option<&[String]>) -> Result<Option<PathBuf>, String> {
    let Some(pecas) = pecas else { return Ok(plugin_dir()) };
    let raiz = raiz()?;
    montar(&raiz, &raiz.with_file_name("skills-agentes"), id, pecas)
}

/// As peças que valem para uma área do time (`front` ou `back`). `pecas` vazio
/// (`None`): parte de todas as instaladas.
pub fn pecas_da_area(pecas: Option<&[String]>, area: &str) -> Result<Vec<String>, String> {
    Ok(filtrar_area(&raiz()?, pecas, area))
}

fn filtrar_area(raiz: &Path, pecas: Option<&[String]>, area: &str) -> Vec<String> {
    let todas = listar(raiz);
    let serve = |slug: &str| todas.iter().find(|s| s.slug == slug).is_none_or(|s| s.area == TODOS || s.area == area);
    match pecas {
        Some(l) => l.iter().filter(|s| serve(s)).cloned().collect(),
        None => todas.iter().filter(|s| s.instalada && serve(&s.slug)).map(|s| s.slug.clone()).collect(),
    }
}

/// Refaz o plugin do agente com as peças dele. Uma peça do marketplace não
/// precisa estar instalada neste PC: a lista viaja na sincronização, as pastas não.
fn montar(raiz: &Path, agentes: &Path, id: &str, pecas: &[String]) -> Result<Option<PathBuf>, String> {
    // O id vira pasta, e ela é apagada: só letras, números e hífen.
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err("Id de agente inválido".into());
    }
    let destino = agentes.join(id);
    if destino.exists() {
        std::fs::remove_dir_all(&destino).map_err(|e| format!("Não consegui refazer as skills do agente: {e}"))?;
    }
    let mut alguma = false;
    for p in pecas {
        let origem = pasta_da(raiz, p)?;
        if origem.join("SKILL.md").is_file() {
            copiar(&origem, &pasta_da(&destino, p)?).map_err(|e| format!("Não consegui copiar a skill {p}: {e}"))?;
        } else if CATALOGO.iter().chain(PAPEIS).any(|c| c.slug == p) {
            instalar(&destino, p)?;
        } else {
            // Criada em outro PC ou já removida: o agente segue sem ela.
            continue;
        }
        alguma = true;
    }
    if alguma {
        gravar_plugin(&destino)?;
    }
    Ok(alguma.then_some(destino))
}

fn copiar(de: &Path, para: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(para)?;
    for item in std::fs::read_dir(de)? {
        let item = item?;
        let (tipo, alvo) = (item.file_type()?, para.join(item.file_name()));
        if tipo.is_dir() {
            copiar(&item.path(), &alvo)?;
        } else if tipo.is_file() {
            std::fs::copy(item.path(), alvo)?;
        }
    }
    Ok(())
}

fn escrever(p: &Path, t: &str) -> Result<(), String> {
    p.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|_| std::fs::write(p, t)).map_err(|e| format!("Não consegui gravar {}: {e}", p.display()))
}

fn gravar_plugin(raiz: &Path) -> Result<(), String> {
    let plugin = json!({ "name": "horlux", "version": "1.0.0", "description": "Skills instaladas no Horlux" });
    escrever(&raiz.join(".claude-plugin").join("plugin.json"), &plugin.to_string())
}

/// O slug vira pasta: nada além de letras minúsculas, números e hífen.
fn pasta_da(raiz: &Path, slug: &str) -> Result<PathBuf, String> {
    let ok = !slug.is_empty()
        && slug.len() <= 64
        && slug.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    if !ok {
        return Err("Skill inválida".into());
    }
    Ok(raiz.join("skills").join(slug))
}

/// Separa o cabeçalho do `SKILL.md`: (descrição, instruções).
fn separar(texto: &str) -> (String, String) {
    let texto = texto.replace("\r\n", "\n");
    let Some((cabeca, corpo)) = texto.strip_prefix("---\n").and_then(|t| t.split_once("\n---\n")) else {
        return (String::new(), texto);
    };
    let descricao = cabeca
        .lines()
        .find_map(|l| l.strip_prefix("description:"))
        .map(|v| serde_json::from_str::<String>(v.trim()).unwrap_or_else(|_| v.trim().to_string()))
        .unwrap_or_default();
    (descricao, corpo.trim().to_string())
}

fn ler(dir: &Path) -> Option<Skill> {
    let slug = dir.file_name()?.to_str()?.to_string();
    let (descricao, conteudo) = separar(&std::fs::read_to_string(dir.join("SKILL.md")).ok()?);
    let extra: Extra = std::fs::read_to_string(dir.join("horlux.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    let item = CATALOGO.iter().find(|c| c.slug == slug);
    Some(Skill {
        nome: extra.nome.unwrap_or_else(|| slug.clone()),
        categoria: extra.categoria.unwrap_or_else(|| OUTRAS.into()),
        descricao,
        conteudo,
        instalada: true,
        do_catalogo: item.is_some(),
        // Instalada antes de existir a área: vale a do marketplace.
        area: extra.area.filter(|a| AREAS.contains(&a.as_str())).unwrap_or_else(|| item.map_or(TODOS, |c| c.area).into()),
        credito: item.and_then(|c| c.credito),
        slug,
    })
}

fn instaladas(raiz: &Path) -> Vec<Skill> {
    let Ok(itens) = std::fs::read_dir(raiz.join("skills")) else { return vec![] };
    let mut l: Vec<Skill> = itens.flatten().filter_map(|d| ler(&d.path())).collect();
    l.sort_by_key(|s| s.nome.to_lowercase());
    l
}

fn listar(raiz: &Path) -> Vec<Skill> {
    let mut l = instaladas(raiz);
    for c in CATALOGO {
        if !l.iter().any(|s| s.slug == c.slug) {
            l.push(Skill {
                slug: c.slug.into(),
                nome: c.nome.into(),
                descricao: c.descricao.into(),
                categoria: c.categoria.into(),
                conteudo: c.conteudo.trim().into(),
                instalada: false,
                do_catalogo: true,
                area: c.area.into(),
                credito: c.credito,
            });
        }
    }
    l
}

fn gravar(raiz: &Path, slug: &str, e: &SkillEntrada) -> Result<Skill, String> {
    // Uma linha só: quebra de linha sairia do campo no cabeçalho.
    let linha = |t: &str| t.split_whitespace().collect::<Vec<_>>().join(" ");
    let (nome, descricao, categoria) = (linha(&e.nome), linha(&e.descricao), linha(&e.categoria));
    let conteudo = e.conteudo.trim();
    if nome.is_empty() || descricao.is_empty() || conteudo.is_empty() {
        return Err("Preencha o nome, a descrição e as instruções".into());
    }
    if nome.chars().count() > MAX_NOME || descricao.chars().count() > MAX_DESCRICAO || conteudo.len() > MAX_CONTEUDO {
        return Err(format!("Texto grande demais: nome até {MAX_NOME} letras, descrição até {MAX_DESCRICAO} e instruções até 64 KB"));
    }
    let dir = pasta_da(raiz, slug)?;
    let area = match &e.area {
        Some(a) if !AREAS.contains(&a.as_str()) => return Err(format!("Área inválida: use {}", AREAS.join(", "))),
        Some(a) => a.clone(),
        None => ler(&dir).map(|s| s.area).or_else(|| CATALOGO.iter().find(|c| c.slug == slug).map(|c| c.area.into())).unwrap_or_else(|| TODOS.into()),
    };
    gravar_plugin(raiz)?;
    let categoria = if categoria.is_empty() { OUTRAS.to_string() } else { categoria };
    escrever(&dir.join("horlux.json"), &json!({ "nome": nome, "categoria": categoria, "area": area }).to_string())?;
    // Texto JSON entre aspas também é YAML válido, então nada na descrição escapa do campo.
    let descricao = serde_json::to_string(&descricao).map_err(|e| e.to_string())?;
    escrever(&dir.join("SKILL.md"), &format!("---\nname: {slug}\ndescription: {descricao}\n---\n\n{conteudo}\n"))?;
    ler(&dir).ok_or_else(|| "Não consegui ler a skill gravada".into())
}

fn instalar(raiz: &Path, slug: &str) -> Result<Skill, String> {
    let c = CATALOGO.iter().chain(PAPEIS).find(|c| c.slug == slug).ok_or("Essa skill não está no marketplace")?;
    // Já instalada: não passa por cima do que a pessoa editou.
    if let Some(s) = ler(&pasta_da(raiz, slug)?) {
        return Ok(s);
    }
    let dir = pasta_da(raiz, slug)?;
    for (caminho, texto) in c.arquivos {
        escrever(&dir.join(caminho), texto)?;
    }
    gravar(
        raiz,
        slug,
        &SkillEntrada {
            slug: None,
            nome: c.nome.into(),
            descricao: c.descricao.into(),
            categoria: c.categoria.into(),
            conteudo: c.conteudo.into(),
            area: Some(c.area.into()),
        },
    )
}

fn salvar(raiz: &Path, e: &SkillEntrada) -> Result<Skill, String> {
    if let Some(s) = &e.slug {
        if !pasta_da(raiz, s)?.join("SKILL.md").is_file() {
            return Err("Essa skill não está instalada".into());
        }
        return gravar(raiz, s, e);
    }
    let novo: String = slug(&e.nome).chars().take(64).collect();
    let novo = novo.trim_matches('-');
    if pasta_da(raiz, novo).map_err(|_| "Use letras ou números no nome")?.exists() || CATALOGO.iter().any(|c| c.slug == novo) {
        return Err("Já existe uma skill com esse nome".into());
    }
    gravar(raiz, novo, e)
}

#[tauri::command]
pub fn skills_listar() -> Result<Vec<Skill>, String> {
    Ok(listar(&raiz()?))
}

#[tauri::command]
pub fn skills_instalar(slug: String) -> Result<Skill, String> {
    instalar(&raiz()?, &slug)
}

#[tauri::command]
pub fn skills_salvar(skill: SkillEntrada) -> Result<Skill, String> {
    salvar(&raiz()?, &skill)
}

#[tauri::command]
pub fn skills_remover(slug: String) -> Result<(), String> {
    std::fs::remove_dir_all(pasta_da(&raiz()?, &slug)?).map_err(|e| format!("Não consegui remover: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(nome: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("horlux-skills-{}-{nome}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn entrada(nome: &str) -> SkillEntrada {
        SkillEntrada {
            slug: None,
            nome: nome.into(),
            descricao: "Diz: \"oi\"\n---\nname: outra".into(),
            categoria: String::new(),
            conteudo: "Passo 1".into(),
            area: None,
        }
    }

    #[test]
    fn catalogo_instala_inteiro_e_sem_repetir() {
        let r = temp("catalogo");
        for c in CATALOGO {
            assert_eq!(slug(c.slug), c.slug);
            assert!(instalar(&r, c.slug).unwrap().instalada);
        }
        let l = listar(&r);
        assert_eq!(l.len(), CATALOGO.len());
        assert!(l.iter().all(|s| s.instalada && s.do_catalogo && !s.descricao.is_empty()));
        assert!(r.join(".claude-plugin/plugin.json").is_file());
        std::fs::remove_dir_all(r).unwrap();
    }

    #[test]
    fn descricao_nao_escapa_do_cabecalho() {
        let r = temp("cabecalho");
        let s = salvar(&r, &entrada("Olá Você")).unwrap();
        assert_eq!(s.descricao, "Diz: \"oi\" --- name: outra");
        assert_eq!((s.conteudo.as_str(), s.categoria.as_str(), s.do_catalogo), ("Passo 1", OUTRAS, false));
        assert!(salvar(&r, &entrada("Olá Você")).is_err(), "nome repetido");
        assert!(salvar(&r, &entrada("Design layout")).is_err(), "nome do marketplace");
        std::fs::remove_dir_all(r).unwrap();
    }

    #[test]
    fn instalar_de_novo_preserva_a_edicao() {
        let r = temp("edicao");
        instalar(&r, "design-layout").unwrap();
        salvar(&r, &SkillEntrada { slug: Some("design-layout".into()), ..entrada("Meu jeito") }).unwrap();
        let s = instalar(&r, "design-layout").unwrap();
        assert_eq!((s.nome.as_str(), s.conteudo.as_str()), ("Meu jeito", "Passo 1"));
        std::fs::remove_dir_all(r).unwrap();
    }

    #[test]
    fn cada_agente_leva_so_as_pecas_dele() {
        let r = temp("pecas");
        let (raiz, agentes) = (r.join("skills"), r.join("skills-agentes"));
        instalar(&raiz, "design-layout").unwrap();
        salvar(&raiz, &entrada("Minha")).unwrap();
        let tem = |d: &Path| instaladas(d).into_iter().map(|s| s.slug).collect::<Vec<_>>();
        let l = |p: &[&str]| p.iter().map(|s| s.to_string()).collect::<Vec<_>>();

        // "design-critica" não está instalada: vem do marketplace, com os arquivos dela.
        let ui = montar(&raiz, &agentes, "ui", &l(&["minha", "design-critica", "sumiu"])).unwrap().unwrap();
        assert_eq!(tem(&ui), ["design-critica", "minha"]);
        for f in ["referencias/base.md", "referencias/rubrica.md", "LICENSE", "AVISO.md"] {
            assert!(ui.join("skills/design-critica").join(f).is_file(), "{f}");
        }
        assert!(ui.join(".claude-plugin/plugin.json").is_file());
        let cores = montar(&raiz, &agentes, "cores", &l(&["design-cores"])).unwrap().unwrap();
        assert_eq!(tem(&cores), ["design-cores"]);
        assert_eq!(tem(&raiz), ["design-layout", "minha"], "montar não instala para todos");

        // Trocar as peças tira as antigas; sem nenhuma, não há plugin.
        assert_eq!(tem(&montar(&raiz, &agentes, "ui", &l(&["design-layout"])).unwrap().unwrap()), ["design-layout"]);
        assert_eq!(montar(&raiz, &agentes, "ui", &[]).unwrap(), None);
        for id in ["", "..", "../x", "a/b", "."] {
            assert!(montar(&raiz, &agentes, id, &[]).is_err(), "{id}");
        }
        std::fs::remove_dir_all(r).unwrap();
    }

    #[test]
    fn no_time_cada_area_leva_so_as_skills_dela() {
        let r = temp("area");
        instalar(&r, "design-referencias").unwrap();
        salvar(&r, &entrada("Geral")).unwrap();
        salvar(&r, &SkillEntrada { area: Some("back".into()), ..entrada("Banco") }).unwrap();
        assert!(salvar(&r, &SkillEntrada { area: Some("qa".into()), ..entrada("Outra") }).is_err());

        assert_eq!(filtrar_area(&r, None, "front"), ["geral", "design-referencias"]);
        assert_eq!(filtrar_area(&r, None, "back"), ["banco", "geral"]);
        // Na lista da pessoa também; vale para a que nem está instalada.
        let l: Vec<String> = ["banco", "design-cores", "geral"].map(String::from).into();
        assert_eq!(filtrar_area(&r, Some(&l), "front"), ["design-cores", "geral"]);
        assert_eq!(filtrar_area(&r, Some(&l), "back"), ["banco", "geral"]);

        // Editar sem falar da área não a muda; instalada por versão antiga usa a do marketplace.
        let s = salvar(&r, &SkillEntrada { slug: Some("banco".into()), ..entrada("Banco 2") }).unwrap();
        assert_eq!(s.area, "back");
        std::fs::write(r.join("skills/design-referencias/horlux.json"), r#"{"nome":"Refs"}"#).unwrap();
        assert_eq!(ler(&r.join("skills/design-referencias")).unwrap().area, "front");
        std::fs::remove_dir_all(r).unwrap();
    }

    #[test]
    fn links_das_pecas_apontam_para_arquivos_que_vao_junto() {
        for c in CATALOGO {
            for (_, resto) in c.conteudo.match_indices("](referencias/").map(|(i, _)| ((), &c.conteudo[i + 2..])) {
                let alvo = resto.split(')').next().unwrap();
                assert!(c.arquivos.iter().any(|(a, _)| *a == alvo), "{}: {alvo}", c.slug);
            }
        }
    }

    #[test]
    fn slug_nao_sai_da_pasta() {
        for s in ["", "..", "../x", "a/b", "a\\b", "A", "."] {
            assert!(pasta_da(Path::new("/r"), s).is_err(), "{s}");
        }
    }
}
