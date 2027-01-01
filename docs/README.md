# Documentação do Horlux

Registro das discussões do projeto, divididas por assunto. Conversa de 2026-10-28.

## Cérebro de contexto

Memória persistente compartilhada entre agentes de IA, com prioridade, evidências rastreáveis e integração com o harness.

- [Memória persistente, evidências e verificação](cerebro/README.md): a ideia do Pedro (2026-11-09) e a referência do cérebro.

Estado: protótipo em Rust no app (`src-tauri/src/brain/`): banco SQLite + FTS5, servidor MCP (`horlux mcp`) com `buscar`, `ler` e `salvar`, `horlux stats` e `horlux reindex`. A evolução do modelo de dados segue a ideia acima, começando pela análise do que já existe.

## Projeto (app Tauri)

1. [Componentes da interface](projeto/03-componentes-ui.md): o app como conversa com pets (agentes de IA), direção visual inspirada na Apple, os componentes (Dot, ChatCard, SearchBox, PetHeader, ChatThread, Composer, Avatar, AccountBadge, PetPanel), a ordem de construção e as perguntas já fechadas.
2. [Referência: regras de design da Apple](projeto/04-referencia-apple-regras.md): tipografia, espaçamento, raios, elevação e componentes da análise do design da Apple, sem as cores (decisão do Pedro), e o que isso muda na barra lateral que já construímos.
3. [Sincronização entre PCs](projeto/05-sincronizacao.md): como os PCs se atualizam pela Turso, o que viaja, as regras de conflito e os limites.
4. [Projetos pelo GitHub](projeto/06-projetos-pelo-github.md): como o projeto de um agente chega ao outro PC, inclusive de repositório privado.
5. [Time de agentes](projeto/07-time-de-agentes.md): um contato com vários agentes, os documentos e quem lê cada um, como o app passa o trabalho entre eles e o que segura o gasto de tokens.
