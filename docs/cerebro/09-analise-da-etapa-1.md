# Análise da Etapa 1: o que já existe

Análise feita em 2026-11-09, sobre o código em `src-tauri/src/brain/` e `src-tauri/src/agentes/`. Só leitura: nada estrutural foi alterado. Parte da [memória persistente](README.md).

## Resumo

- **Banco:** SQLite via `rusqlite` (SQL direto, sem ORM), com FTS5. O esquema é uma constante `SCHEMA` em `db.rs`; as migrações são `ALTER TABLE` soltos dentro de `Brain::open`, sem número de versão.
- **Memória hoje:** uma tabela só, `notas`. É o `Memory` da especificação, mas incompleto.
- **Agentes acessam por MCP:** `horlux mcp` (stdio) com `buscar`, `ler` e `salvar`. Cada agente do app ganha o servidor via `--mcp-config`, com o id dele em `HORLUX_AGENTE`.
- **Harness hoje:** o app em Rust (`agentes/mod.rs`) que inicia o `claude -p` e lê o `stream-json`. Já vê cada chamada de ferramenta, mas só mostra como atividade na tela; não grava nada.
- **Não existe:** evidência estruturada, verificação, acesso detalhado, feedback, relação entre notas, prioridade, confiança, captura de Git ou de testes.

## Entidade da especificação contra o que existe

| Entidade | O que existe | Lacuna |
|---|---|---|
| **Memory** | Tabela `notas`: projeto, escopo, tipo, título, resumo, conteúdo, fontes, `commit_ref`, status, `substituida_por`, `criado_em`, `atualizado_em`, agente | Faltam prioridade, confiança, `last_accessed/used/verified_at` e os quatro contadores. Os 8 tipos e os status são outros (ver abaixo) |
| **MemoryEvidence** | Só `fontes` (texto livre) e `commit_ref` (um commit por nota). O grafo já lê `fontes` para ligar notas a arquivos | Falta tabela própria: tipo, arquivo, símbolo ou linha, commit, verificação, o que demonstra, resultado |
| **Verification** | Nada | Tabela nova |
| **MemoryAccess** | Tabela `metricas`: ferramenta, tokens da resposta, ids devolvidos | Falta agente, tarefa, consulta, posição no ranking, score, e a diferença entre "achada" e "enviada ao contexto" |
| **MemoryFeedback** | Nada. O mais próximo é o "item aberto depois da busca" em `horlux stats` | Tabela e ferramenta novas |
| **MemoryRelation** | Só `substituida_por` (equivale a `SUPERSEDES`) | Tabela com os 6 tipos de relação |

### Tipos e status: vocabulários diferentes

| Especificação | Hoje (`TIPOS`) |
|---|---|
| ARCHITECTURE | (nenhum) |
| DECISION | `decisao`, `descartado` |
| CONTRACT | `contrato-api` |
| IMPLEMENTATION | `capacidade` |
| CONVENTION | (nenhum) |
| BUG | `gotcha` |
| TASK | `estado` |
| GENERAL | `pesquisa`, `requisito` |

Status: `ACTIVE` ≈ `ativa`; `SUPERSEDED` ≈ `substituida`. Os outros três (`NEEDS_VERIFICATION`, `INVALIDATED`, `DISPUTED`) não existem. Além disso, a abordagem antiga deixou `pendente` e `descartada`, que a especificação não prevê.

## Pontos de integração do harness

1. **`agentes/mod.rs`, função `executar`:** monta a linha de comando do `claude -p`. É onde se passa o `--mcp-config` e o `--settings` com hooks. Um agente só roda por vez por pet.
2. **`interpretar` (mesmo arquivo):** lê o `stream-json`. Hoje usa as chamadas de ferramenta (`tool_use`) só para a linha de atividade ("Rodou `cargo test`") e **ignora os resultados** (`tool_result`). Com um pequeno acréscimo, daqui sai o comando e o resultado dos testes, sem nenhum custo de token.
3. **Hooks do Claude Code:** já há um `SessionEnd` ligado em todo agente do app (da abordagem antiga). Seria o ponto para `PostToolUse`.
4. **Git:** nada hoje. O `fila.rs` já lê a branch com `git rev-parse`, então há um começo.
5. **MCP (`brain/mcp.rs`):** é onde entraria a ferramenta de relatório do agente (`concluir_tarefa`) e o feedback.
6. **Identidade:** `HORLUX_AGENTE` identifica o agente e vira `notas.agente`. **Não existe o conceito de "tarefa"**: o app tem conversas e sessões do Claude, mas nada que marque o começo e o fim de uma tarefa.

## Riscos e pontos a verificar

- **Concorrência:** cada processo (app, cada `horlux mcp`) abre a própria conexão, em WAL e com `busy_timeout` de 5 s. Isso é a base certa. Mas `salvar` usa uma transação que começa lendo e depois escreve; em WAL isso pode falhar na hora com "banco ocupado" sem respeitar o timeout. **Não testado.** O teste de concorrência da Etapa 9 precisa cobrir isso (a correção costuma ser `BEGIN IMMEDIATE`).
- **Migrações sem versão:** a cada tabela nova, mais `ALTER` soltos. Vale migrar para `PRAGMA user_version`, antes de crescer.
- **Rótulos em português:** a especificação usa nomes em inglês (`ACTIVE`, `CONTRACT`...). Trocar os valores quebraria o MCP, o grafo e as notas já salvas.
- **Ranking:** hoje é só `bm25` do FTS5, com as notas do escopo à frente. Não há score combinado.
- **`SessionEnd` ligado nos agentes:** como o doc novo prefere observar o ambiente, esse hook e a fila, o worker e a coleta ficaram sem uso. Eles ainda rodam a cada sessão (gravam bilhete e disparam um processo).

## Código da abordagem antiga: removido

`fila.rs`, `coleta.rs`, `porteiro.rs`, o hook `SessionEnd` dos agentes e os comandos `horlux hook` e `horlux dossie` foram removidos em 2026-11-09 (eram ideias descartadas). Os 35 testes que sobraram passam. O banco voltou ao esquema anterior, sem as colunas `sessao` e `proposta_substitui`.

## Plano de evolução proposto

Mantém o que existe e segue as 5 fases do [doc 08](08-plano-e-estado.md). Nenhuma tabela é renomeada.

**Fase 0, base: feita (2026-11-09).**
- Migrações versionadas com `PRAGMA user_version` (`MIGRATIONS` em `brain/db.rs`). A versão 1 cria o esquema em inglês e, se existir um banco antigo (`notas`), copia as memórias traduzindo tipos e status.
- Toda escrita abre a transação com `BEGIN IMMEDIATE` e tenta de novo se o banco estiver ocupado. Confirmado com teste: com transação comum, 8 escritores simultâneos falham com `database is locked`; com `BEGIN IMMEDIATE`, não.
- Nomes em inglês de ponta a ponta: tabelas (`memories`, `metrics`), colunas, tipos (`DECISION`, `CONTRACT`...), status (`ACTIVE`, `SUPERSEDED`), ferramentas do MCP (`search`, `read`, `save`, com `type`, `scope`, `supersedes`...), comandos do app (`brain_graph`, `brain_memory`) e a interface do grafo.
- Código antigo removido.
- Testes: 40 passam, incluindo migração de banco antigo, escritores e leitores simultâneos, vários `supersedes` na mesma memória e aberturas simultâneas de um banco antigo.

**Fase 1, evolução das memórias: feita (2026-11-09).**
- Migração 2 em `brain/db.rs`. Colunas novas em `memories`: `priority` (1 a 5, padrão 3), `confidence` (0 a 1, vazia até haver evidências), `last_accessed_at`, `last_used_at`, `last_verified_at`, `access_count`, `use_count`, `successful_use_count`, `rejected_count`.
- Os 5 status existem. A busca mostra `ACTIVE`, e também `NEEDS_VERIFICATION` e `DISPUTED` **com aviso na linha**. `SUPERSEDED` e `INVALIDATED` não aparecem, mas continuam legíveis por id.
- `updated_at` é só alteração de conteúdo (título, resumo, texto, fontes). Acesso, status, prioridade e trocar uma memória por outra não mexem nele. O gatilho do índice de busca agora só dispara quando título, resumo ou conteúdo mudam, então registrar acesso não reescreve o índice.
- Acesso (`last_accessed_at`, `access_count`) é registrado pelo MCP em `search` e `read`, numa instrução só, sem derrubar a chamada se falhar.
- Novos métodos: `edit` (editar texto e prioridade; refaz o resumo se o conteúdo mudar sem resumo novo), `set_status`, `touch_access`. A ferramenta `save` do MCP aceita `priority`.
- **Ainda sem uso:** `use_count`, `successful_use_count`, `rejected_count` e `last_used_at` existem mas só são preenchidos na Fase 4 (feedback). `last_verified_at` e `confidence` vêm com as evidências (Fase 2). Nenhum agente muda status ainda pelo MCP (Fase 5).
- Testes: 49 passam, incluindo upgrade de banco da versão 1 e 120 acessos simultâneos todos contados.

**Fase 2, evidências e verificações: feita (2026-11-09).**
- Migração 3: tabelas `evidences` e `verifications`. As colunas `sources` e `commit_ref` das memórias viraram evidências (declaradas, não verificadas) e foram removidas, para haver uma fonte só. Chaves estrangeiras passaram a ser impostas.
- **Evidência** aponta para o artefato original (arquivo, símbolo ou linha, commit, verificação) e diz o que demonstra; não copia nada. Precisa apontar para algo, exceto `HUMAN_REVIEW` e `AGENT_REPORT`. Resultado: `SUPPORTS`, `CONTRADICTS` ou `INCONCLUSIVE`.
- **Verificação** é uma execução (comando, ambiente, status `PASS`/`FAIL`/`PARTIAL`/`ERROR`, contagem de testes, referência ao log). Os logs ficam fora do banco; campos de texto passam de 500 caracteres só com erro. Várias evidências podem apontar para a mesma verificação.
- Ao ligar uma evidência a uma verificação: o resultado vem dela (PASS sustenta, FAIL contradiz, o resto não conclui), o commit testado é herdado, e uma verificação de outro projeto é recusada. Um resultado declarado que contradiz a verificação é recusado.
- **Declaração do agente nunca vale como verificada.** O `save` do MCP só cria evidências declaradas (`verified_at` vazio). Só quem cria verificações é o harness; o MCP não expõe isso.
- **Confiança** (`brain/trust.rs`) vem só das evidências, sem nota de LLM: cada evidência vale `peso do tipo × fator` (1,0 se verificada, 0,3 se só declarada); as que sustentam somam como probabilidades independentes; as que contradizem reduzem; sem evidências fica vazia. Os pesos ficam num lugar só.
- `read` do MCP mostra a confiança e uma linha por evidência, marcada `declared` ou `verified`. A tela do grafo mostra o mesmo.
- **Ainda não usado:** o commit em que a evidência foi observada é guardado, mas só pesa na revalidação (Fase 5). Não há ferramenta de MCP para o agente acrescentar evidências depois do `save`; isso vem com o relatório da Fase 3.
- Testes: 69 passam, incluindo upgrade de banco da versão 2, 60 evidências e verificações simultâneas, e integridade do banco.

**Fase 3, harness:**
- Passar a ler `tool_result` em `interpretar`, e registrar testes e comandos rodados pelo agente.
- Capturar commits e arquivos alterados do Git.
- Ferramenta `concluir_tarefa` no MCP, validada contra o observado.

**Fase 4, recuperação:**
- Tabela de acessos (substituindo a `metricas`, com compatibilidade) e de feedback.
- Ranking com a fórmula e os pesos num só lugar, configuráveis.
- Tabela de relações.

**Fase 5, revalidação:**
- Detectar arquivo alterado, achar as evidências afetadas e marcar as notas como `NEEDS_VERIFICATION`.

## Decisões (2026-11-09)

1. **Nomes em inglês.** Migrar tudo para os nomes da especificação (`ACTIVE`, `CONTRACT`...), mesmo quebrando o que existe. Não há nada importante salvo.
2. **Tarefa = cada mensagem.** Cada mensagem enviada ao agente e a resposta correspondente formam uma tarefa. O registro é feito ao fim de cada resposta, não só ao fim da sessão, para que queda de energia ou o computador desligado não percam o que foi aprendido.
3. **Código antigo removido** (ver acima).
4. **Começar pela Fase 0.**

### Perguntas respondidas junto

- **ORM:** não. O banco é SQLite embutido e o esquema é pequeno; um ORM em Rust (Diesel, SeaORM) adiciona abstração e dependências sem resolver nenhum dos problemas reais. Fica `rusqlite` com SQL direto e migrações versionadas.
- **Concorrência:** um escritor por vez, com transações curtas. Detalhes na Fase 0.
