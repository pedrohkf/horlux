# Guia para agentes: as tabelas e como salvar

Como outros agentes devem registrar e recuperar memórias no cérebro. Reflete o código na data de 2026-11-09 (esquema versão 3). Parte da [memória persistente](README.md).

## Onde fica e como acessar

- **Arquivo:** `~/.horlux/brain.db` (SQLite). O caminho muda com a variável `HORLUX_BRAIN_DB`.
- **Pelo agente:** servidor MCP `horlux` (`horlux mcp`), com três ferramentas. No Claude Code elas aparecem como `mcp__horlux__search`, `mcp__horlux__read` e `mcp__horlux__save`.
- **Permissões:** `search` e `read` rodam sem pedir. `save` pede aprovação, a menos que o modo automático do app esteja ligado.
- **Autor:** quem escreve é o agente que lançou o servidor (variável `HORLUX_AGENTE`). O agente não escolhe o autor.
- **Concorrência:** vários agentes podem ler e gravar ao mesmo tempo (WAL, escrita com `BEGIN IMMEDIATE`, nova tentativa em caso de banco ocupado).

## As tabelas

### `memories`: o conhecimento recuperável

| Coluna | Para que serve |
|---|---|
| `id` | Identificador. |
| `project` | Projeto. Memórias de projetos diferentes não se misturam nas buscas por projeto. |
| `scope` | `general` (padrão) ou `feature:<nome>`. Numa busca com escopo, o da feature vem antes do geral. |
| `type` | `ARCHITECTURE`, `DECISION`, `CONTRACT`, `IMPLEMENTATION`, `CONVENTION`, `BUG`, `TASK` ou `GENERAL`. |
| `title`, `summary`, `content` | Título, uma linha de resumo e o texto completo. A busca indexa os três. |
| `status` | `ACTIVE`, `NEEDS_VERIFICATION`, `SUPERSEDED`, `INVALIDATED` ou `DISPUTED`. |
| `superseded_by` | Id da memória que substituiu esta. |
| `priority` | Importância estrutural, de 1 a 5 (padrão 3). Não é relevância para uma consulta nem confiabilidade. |
| `confidence` | De 0 a 1, **calculada pelo sistema** a partir das evidências. Vazia se não há evidência. |
| `created_at`, `updated_at` | Criação e última alteração **do texto**. Acesso, status, prioridade e evidências não mexem em `updated_at`. |
| `last_accessed_at`, `access_count` | Última e total de vezes em que foi recuperada (busca ou leitura). |
| `last_used_at`, `use_count`, `successful_use_count`, `rejected_count` | Para o feedback de utilidade (Fase 4). Hoje ficam vazias ou zeradas. |
| `last_verified_at` | Última verificação ligada a uma evidência dela. |
| `agent` | Id do agente autor. |

### `evidences`: o que sustenta a memória

Cada linha aponta para um artefato original (arquivo, commit, execução). Nunca copia o artefato.

| Coluna | Para que serve |
|---|---|
| `memory_id` | Memória sustentada. Apagar a memória apaga as evidências dela. |
| `type` | `SOURCE_CODE`, `UNIT_TEST`, `INTEGRATION_TEST`, `E2E_TEST`, `SPECIFICATION`, `API_CONTRACT`, `DOCUMENTATION`, `GIT_COMMIT`, `HUMAN_REVIEW` ou `AGENT_REPORT`. |
| `source_path`, `source_ref` | Arquivo e, dentro dele, símbolo ou linha. |
| `commit_hash` | Commit em que a evidência foi observada. |
| `verification_id` | Execução que a sustenta (tabela abaixo). |
| `description` | O que esta evidência demonstra. |
| `result` | `SUPPORTS`, `CONTRADICTS` ou `INCONCLUSIVE`. |
| `verified_at` | Preenchido **só** quando uma verificação ou revisão humana a confirmou. Vazio significa "apenas declarada". |

### `verifications`: execuções de teste ou conferência

Projeto, commit, tipo (`UNIT`, `INTEGRATION`, `E2E`, `LINT`, `BUILD`, `OTHER`), comando, ambiente, status (`PASS`, `FAIL`, `PARTIAL`, `ERROR`), total, aprovados e falhos, `output_ref` (onde estão os logs, que **não** ficam no banco), quem executou e quando. Várias evidências podem apontar para a mesma verificação.

### `goals`, `work_items` e `work_item_deps`: o trabalho

O que falta fazer, com quem está e onde parou. Pendência fica aqui, não em memória `TASK`.

- `work` (sem pedir): `resume` (onde parou), `open`, `ready` (dá para começar já) e `item`.
- `work_update` (sem pedir): `create_goal`, `close_goal`, `create`, `depend`, `claim`, `progress`, `block`, `release` e `submit`.
- `work_approve` (sempre pergunta à pessoa): aprovar, devolver ou cancelar.

Ordem: `claim` antes de começar (uma por vez), `progress` com `next_step` antes de parar, `submit` ao terminar. Prioridade 5 é a mais alta. Informe `verify_command` ao criar: é ele que permite fechar a tarefa sem revisão.

### `metrics`: uso do cérebro

Uma linha por chamada MCP: ferramenta, tokens estimados da resposta e ids devolvidos. Serve para `horlux stats`. `memories_fts` é o índice de busca e se mantém sozinho.

## Como buscar e ler

1. **Antes de pesquisar ou criar algo, chame `search`.** Ela devolve só id, tipo, título e resumo, com pouco custo.
   - `query` (obrigatório): palavras-chave. Aceita `"frase exata"` e termos compostos como `chat-send`.
   - `project`, `type`, `scope`, `limit` (padrão 5, máximo 10).
2. **Abra com `read` só o que interessa.** Ela devolve o texto completo, a confiança e uma linha por evidência, marcada `declared` ou `verified`.
3. **Leia os avisos.** `⚠ NEEDS_VERIFICATION` e `⚠ DISPUTED` significam "não trate como verdade". Memórias `SUPERSEDED` e `INVALIDATED` não aparecem na busca.
4. **Confiança baixa ou evidência só `declared`:** confira no código antes de agir.
5. **Depois de usar uma memória, chame `feedback`** (`USEFUL`, `IRRELEVANT`, `OUTDATED`, `INCORRECT` ou `CONTRADICTORY`, com uma nota curta). Isso alimenta o ranking. Uma opinião sozinha não muda o status da memória.
7. **Ao concluir uma tarefa, chame `finish_task` uma vez** com `summary` e, se couber, `files`, `decisions`, `contracts`, `tests`, `limitations` e `claims`. O app confere com o que observou: teste que ele não viu rodar não conta como resultado, e a resposta lista cada divergência. Cada afirmação vira memória; use `verified_by` com o comando exato do teste que a sustenta para ligá-la à execução observada.
6. **Ligue memórias relacionadas com `relate`** (`SUPPORTS`, `CONTRADICTS`, `DEPENDS_ON`, `RELATED_TO`, `DERIVED_FROM`). Para substituir uma, use `save` com `supersedes`. Uma relação não muda o status de ninguém, e `read` mostra as relações da memória.

### Como a busca ordena

A busca pega as candidatas pelo bm25 e reordena por `0,35 relevância + 0,25 confiança + 0,20 prioridade + 0,10 utilidade + 0,10 recência`. Os pesos e constantes estão em `src-tauri/src/brain/ranking.rs` e são hipóteses a calibrar. Com `scope`, a memória da feature vem antes da geral. `NEEDS_VERIFICATION` e `DISPUTED` perdem posição. Memória sem evidência vale como declaração fraca, e quantas vezes foi só recuperada não conta para a utilidade.

## Como salvar

Chame `save`. Obrigatórios: `project`, `type`, `title` e `content`. Opcionais: `summary`, `scope`, `sources`, `commit`, `supersedes`, `priority`.

**O que vale salvar:** só o que o código não conta. Decisões e o porquê, alternativas descartadas, pesquisas com fonte, contratos entre projetos, armadilhas, convenções, o estado de uma tarefa. Não salve o que dá para ler no código nem opinião sem base.

**Uma afirmação por memória.** Memórias pequenas e específicas se recuperam melhor e podem ser verificadas uma a uma. Prefira três memórias curtas a uma longa.

**Escolha do tipo:**

| Tipo | Use para |
|---|---|
| `ARCHITECTURE` | Como o sistema é dividido e como as partes se ligam. |
| `DECISION` | Uma escolha e o motivo, inclusive o que foi descartado. |
| `CONTRACT` | Interface entre módulos ou serviços (rotas, campos, formatos). |
| `IMPLEMENTATION` | Como algo funciona ou onde está. |
| `CONVENTION` | Padrão ou regra que todos devem seguir. |
| `BUG` | Armadilha, falha conhecida e a solução. |
| `TASK` | Estado, pendência ou próximo passo. |
| `GENERAL` | O resto. |

**Campos:**
- `title`: curto e específico (de 8 a 120 caracteres funciona bem).
- `summary`: uma linha. Se omitir, vira o começo do conteúdo.
- `content`: fato específico e verificável (caminho, commit, motivo). Evite texto genérico.
- `scope`: `general` ou `feature:<nome>`.
- `priority`: 1 a 5. Use 5 só para o que nunca pode ser ignorado.
- `sources`: arquivos em que a memória se baseia, separados por vírgula, ponto e vírgula ou quebra de linha. Cada um vira uma evidência `SOURCE_CODE` **declarada**.
- `commit`: um commit citado. Vira uma evidência `GIT_COMMIT` declarada.
- `supersedes`: id da memória antiga que esta troca. A antiga **não é apagada**: fica `SUPERSEDED`, com o histórico. Use isto em vez de salvar uma duplicata.

**Exemplo:**

```json
{
  "project": "ticket",
  "type": "CONTRACT",
  "scope": "feature:catalogo-evento",
  "title": "GET /e/{slug}: catálogo completo com preço e taxa por lote",
  "content": "GET /e/{slug} devolve catálogo completo + preco_cents/taxa_cents por lote (taxa 10% no módulo fee).",
  "sources": "backend/internal/event/public.go, backend/internal/fee/fee.go",
  "priority": 4
}
```

Antes de salvar, faça uma busca rápida: se já existe uma memória parecida, use `supersedes` ou não salve.

## O que o agente não faz

- **Não cria verificações nem marca algo como verificado.** O que o agente declara entra como evidência `declared`. Só o harness (execução real de testes, git) e a revisão humana criam evidência `verified`. Dizer "os testes passaram" num `save` não vale como prova.
- **Não muda status nem prioridade depois de salvar.** Ainda não há ferramenta para isso (vem com a revalidação, Fase 5).
- **Não apaga memórias.** Para corrigir, salve a nova com `supersedes`.
- **Não escolhe o autor** e não vê memórias `INVALIDATED` ou `SUPERSEDED` na busca.

## Como a confiança é calculada (para o agente saber o que esperar)

Cada evidência vale `peso do tipo × fator`. O fator é 1,0 se foi verificada e 0,3 se só declarada. Evidências que sustentam se somam como probabilidades independentes, e as que contradizem reduzem o total. Sem evidência, a confiança fica vazia. Um agente que só declara fontes obtém confiança baixa (em torno de 0,2 a 0,4); passar disso exige verificação real. Os pesos estão em `src-tauri/src/brain/trust.rs`.

Limite conhecido: a confiança é por memória, não por afirmação. Uma verificação que confirma parte do texto pode elevar a confiança do todo. Por isso uma afirmação por memória é a regra.

## Consultar direto no banco (para pessoas)

```bash
sqlite3 -header -column ~/.horlux/brain.db \
  "select id, type, scope, priority, title, confidence from memories order by id;"

sqlite3 -header -column ~/.horlux/brain.db \
  "select memory_id, type, source_path, result, verified_at from evidences where memory_id = 2;"
```

Leitura direta é segura. Para escrever, prefira sempre o `save`, que valida os dados e recalcula a confiança.

## Revalidação (o que acontece sozinho)

Ao fim de uma tarefa, se um arquivo citado como evidência de uma memória mudou, a memória passa a `NEEDS_VERIFICATION` e aparece na busca com aviso. Se o mesmo comando de teste que a sustentava rodar na tarefa, o resultado decide: passou, volta a `ACTIVE`; falhou, vai a `DISPUTED`. Memória que só tinha fonte declarada, sem teste, fica `NEEDS_VERIFICATION` até alguém conferir. O agente não escolhe esse status, e o histórico fica em `memory_status_events`.
