# Plano de implementação e estado

Análise inicial, ordem das fases e o estado do código quando a ideia chegou. Parte da [memória persistente](README.md).

## Etapa 1 — Análise do projeto existente

Antes de implementar qualquer coisa:

- Analise a arquitetura atual.
- Identifique o banco SQL e o ORM utilizados.
- Identifique as entidades e tabelas existentes.
- Localize o mecanismo atual de criação e recuperação de memórias.
- Identifique como os agentes acessam o sistema.
- Analise o harness existente e seus pontos de integração.
- Identifique funcionalidades já implementadas que possam ser reutilizadas.

Não recrie funcionalidades existentes.

Não substitua a arquitetura atual sem justificativa técnica.

Apresente um plano de implementação antes de realizar alterações estruturais.

## Ordem de implementação recomendada

Não implementar tudo de uma vez. Cinco entregas:

| Fase | Entrega                   | Resultado                                    |
| ---- | ------------------------- | -------------------------------------------- |
| 1    | Evolução das memórias     | Prioridade, datas, status e confiabilidade   |
| 2    | Evidências e verificações | Specs, testes e commits rastreáveis          |
| 3    | Harness                   | Captura automática e relatórios declarativos |
| 4    | Recuperação               | Ranking, feedback e relações                 |
| 5    | Revalidação               | Detecção de conhecimento desatualizado       |

Começar pelas fases 1 e 2, antes da captura automática: primeiro como o conhecimento é representado, depois conectar o harness. Assim não se constrói um coletor que registra muitos eventos mas não sabe transformá-los em conhecimento útil.

Próximo passo prático: pedir ao agente só a análise da Etapa 1 e um plano de migração compatível com o banco e o harness atuais.

## Estado do código (quando esta ideia chegou)

Em `src-tauri/src/brain/`: SQLite + FTS5, servidor MCP (`horlux mcp`) com `buscar`, `ler` e `salvar`, `horlux stats` e `horlux reindex`, grafo no app. Também existem, vindos da abordagem antiga e ainda sem ligação com esta ideia: `coleta.rs` (dossiê de transcript), `fila.rs` (hook `SessionEnd` e fila) e `porteiro.rs` (status `pendente`). Falta decidir o que fica e o que sai.

## Estado em 2026-11-11

- **Fase 4, primeira fatia feita:** ranking pela fórmula da Etapa 3 (`brain/ranking.rs`), tabela `memory_feedback` (migração v6) e ferramenta MCP `feedback`, que alimenta a utilidade.
- **Fase 4, completa:** `memory_access` (cada busca registra o que foi achado, a posição, a nota e se foi enviado ao agente) e `memory_relations` (os 6 tipos, migração v7; as trocas de versão antigas viraram `SUPERSEDES`). Ferramenta MCP `relate`.
- **Fase 4, ainda não usa as relações no ranking:** `read` mostra as relações, mas a busca não as considera.
- **Fora do plano original:** tabela `agents` (migração v5), formulário de novo agente e as ferramentas MCP `agent_templates` e `create_agent`.
- **Fase 3, feita:** commits da tarefa (`task_commits`: hash, mensagem, autor, data, branch e arquivos, lidos do Git ao fechar a tarefa; `brain/git.rs`) e relatório `finish_task` no MCP (`brain/relatorio.rs`, tabela `task_reports`, migração v8). O relatório é conferido contra o observado: teste sem execução observada não conta, arquivo declarado precisa ter mudado no Git, e cada afirmação vira memória ligada à execução observada (`verified_by`).
- **Fase 5, feita:** ao fechar cada tarefa, `Brain::revalidate_task` marca `NEEDS_VERIFICATION` as memórias antigas e ativas do projeto cuja evidência aponta para um arquivo que mudou; se o mesmo comando de teste que as sustentava rodou na tarefa, o resultado decide (passou: `ACTIVE`; falhou: `DISPUTED`, com a reexecução ligada como evidência). Memória escrita durante a tarefa nunca é marcada. Cada mudança fica em `memory_status_events` (migração v9). Limite: a comparação é por caminho de arquivo, não por símbolo ou linha.
- **Todo agente recebe as regras do harness** (`INSTRUCOES_HARNESS` em `agentes/mod.rs`): usar `search` e `feedback` e chamar `finish_task` ao concluir.
- **Fila de revisão:** aba "Revisão" no painel do cérebro (`src/ui/review-queue.tsx`) lista as memórias `NEEDS_VERIFICATION` e `DISPUTED` com o motivo e as evidências. "Ainda vale" grava uma evidência `HUMAN_REVIEW` que sustenta e volta a `ACTIVE`; "Não vale mais" grava uma que contradiz e vai a `INVALIDATED` (sai das buscas, continua legível por id). Comandos `brain_review_queue` e `brain_review_resolve`.

## Camada de trabalho (2026-12-22, migração v12)

- **O que é:** objetivos (`goals`), tarefas (`work_items`) e dependências (`work_item_deps`). `tasks` continua sendo a tentativa (uma mensagem e a resposta) e ganhou `work_item_id`. Código em `brain/trabalho.rs`.
- **Retomada:** o app passa ao Claude Code um hook `SessionStart` (`horlux retomada`) por `--settings`. Sessão nova, limpa ou compactada começa com um bloco de até 3.200 caracteres; retomada com `--resume` não repete, e projeto sem trabalho aberto não recebe nada.
- **Pronta só com prova:** `submit` fecha a tarefa se a última execução do `verify_command`, vista pelo app depois do `claim`, passou e rodou algum teste. Senão ela fica em `REVIEW`. `work_approve` sempre pergunta à pessoa, mesmo no modo automático.
- **`alwaysLoad`:** o servidor `horlux` carrega as ferramentas direto. Sem isso o Claude Code as adiava e o agente só via os nomes.
- **Limites:** ainda sem tela; a reserva só é atômica dentro de um PC; PC com versão antiga do app envia, mas só volta a receber depois de atualizar; no terminal comum o hook não está instalado.

## Pendências (anotadas em 2026-11-11)

**Não verificado na prática**
- Telas: formulário "+", aba Revisão e animação da barra lateral passaram no TypeScript, mas ninguém as viu rodando além do Pedro. A aba Revisão fica vazia até uma tarefa mudar um arquivo citado por uma memória.
- Fluxo com agente real: `create_agent`, `finish_task`, `feedback` e `relate` só rodaram em testes com banco temporário. Teste sugerido: o Orion edita um arquivo, roda `cargo test` e conclui a tarefa; depois conferir `task_commits`, `task_reports` e `memory_status_events`.

**Decisões do Pedro**
- `save`, `relate` e `finish_task` pedem aprovação a cada uso (só `search`, `read` e `feedback` estão liberadas). Liberar `save` e `finish_task` tiraria o atrito; risco baixo, pois só gravam no banco local.

**Lacunas**
- Agentes: criar e trocar as peças (skills de cada agente, coluna `agents.skills`, migração v13). Falta botão para arquivar, renomear e editar o resto (o comando `agents_archive` existe, sem tela). Codex e Gemini aparecem como "em breve".
- Ranking: pesos são hipóteses a calibrar com uso real, e as relações entre memórias ainda não entram na busca.
- `memory_access` grava tudo, mas nenhuma tela ou comando mostra isso; `horlux stats` ainda lê só `metrics`.
- Revalidação compara por arquivo, não por símbolo; memória sem teste só sai da fila por revisão humana. Pode haver corrida pequena entre a gravação da última verificação e o fechamento da tarefa.

**Organização**
- O trabalho de 2026-11-11 foi commitado. A sincronização por registro (2026-12-22) está em [Sincronização entre PCs](../projeto/05-sincronizacao.md).
- `docs/README.md` e o "Próximo passo" de `docs/cerebro/README.md` ainda falam das 4 decisões pendentes da Etapa 1.
- Warning antigo: `github_login` em `src-tauri/src/auth.rs` nunca é usada.

**Ordem sugerida:** teste real com o Orion, depois commits, depois arquivar agente e limpar os docs.
