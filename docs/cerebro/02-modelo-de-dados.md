# Modelo de dados

As entidades (Memory, MemoryEvidence, Verification, MemoryAccess, MemoryFeedback, MemoryRelation) e as decisões de modelagem. Parte da [memória persistente](README.md).

## Etapa 2 — Modelo de dados

Evolua o modelo de dados para suportar as seguintes entidades conceituais:

### Memory

Representa uma memória recuperável.

Deve suportar:

- Identificador.
- Projeto.
- Título.
- Conteúdo.
- Tipo de memória.
- Prioridade/importância.
- Confiança estimada, quando aplicável.
- Status.
- Data de criação.
- Data da última alteração semântica.
- Data da última recuperação.
- Data da última utilização.
- Data da última verificação.
- Contador de recuperações.
- Contador de utilizações.
- Contador de utilizações bem-sucedidas.
- Contador de rejeições.

Tipos de memória:

ARCHITECTURE, DECISION, CONTRACT, IMPLEMENTATION, CONVENTION, BUG, TASK e GENERAL.

Status:

ACTIVE, NEEDS_VERIFICATION, SUPERSEDED, INVALIDATED e DISPUTED.

A atualização de metadados de acesso não deve alterar `updated_at`. Esse campo representa alteração semântica do conteúdo.

### MemoryEvidence

Armazena evidências que sustentam afirmações ou memórias.

Deve suportar:

- Memória relacionada.
- Tipo da evidência.
- Caminho do arquivo.
- Referência específica, como símbolo ou linha.
- Hash do commit.
- Referência a uma verificação.
- Descrição do que a evidência demonstra.
- Resultado.
- Data de criação.
- Data da última verificação.

Tipos possíveis:

SOURCE_CODE, UNIT_TEST, INTEGRATION_TEST, E2E_TEST, SPECIFICATION, API_CONTRACT, DOCUMENTATION, GIT_COMMIT, HUMAN_REVIEW e AGENT_REPORT.

Uma evidência deve sustentar uma afirmação específica. Não considere que a existência de um teste comprova automaticamente todo o conteúdo de uma memória.

### Verification

Registra execuções de testes e verificações.

Deve conter:

- Projeto.
- Commit.
- Tipo de verificação.
- Comando executado.
- Ambiente.
- Status.
- Total de testes.
- Testes aprovados.
- Testes falhos.
- Referência aos logs completos.
- Agente ou processo responsável.
- Data da execução.

Status possíveis: PASS, FAIL, PARTIAL e ERROR.

### MemoryAccess

Registra eventos de recuperação de memórias.

Deve conter:

- Memória.
- Agente.
- Tarefa.
- Consulta utilizada.
- Data da recuperação.
- Indicação se foi incluída no contexto.
- Posição no ranking.
- Score de relevância.
- Custo aproximado em tokens.

Diferencie uma memória encontrada pelo mecanismo de busca de uma memória realmente enviada ao agente.

### MemoryFeedback

Registra feedback sobre o uso de memórias.

Tipos:

USEFUL, IRRELEVANT, OUTDATED, INCORRECT e CONTRADICTORY.

Deve permitir associar o feedback ao agente, tarefa e memória.

### MemoryRelation

Permite relacionar memórias.

Tipos:

SUPPORTS, CONTRADICTS, SUPERSEDES, DEPENDS_ON, RELATED_TO e DERIVED_FROM.

Não implemente um banco de grafos nesta etapa. Utilize relações persistidas no banco SQL.

## Decisões de modelagem

- **Não usar uma tabela só.** Memória, evidência, execução de testes e histórico de acesso são entidades diferentes.
- **`priority`, `confidence` e `status` não são a mesma coisa.** Uma memória pode ter prioridade alta e estar desatualizada; pode ser confiável e pouco relevante para a tarefa.
- **Evidência indica exatamente o que sustenta.** Um teste existir não prova a memória inteira.
- **Logs grandes ficam fora do SQL.** Armazenamento de objetos, com a referência no SQL (`output_reference`).
- **Acesso não é utilidade.** Uma memória pode ser recuperada centenas de vezes sem ajudar. Por isso `MemoryAccess` (encontrada vs. enviada ao contexto) e `MemoryFeedback` são separados.
- **Relações em SQL agora, grafo depois.** `MemoryRelation` deixa evoluir para recuperação em grafo sem começar por um banco de grafos.
- **Status:** `ACTIVE` (disponível), `NEEDS_VERIFICATION` (revalidar), `SUPERSEDED` (substituída), `INVALIDATED` (evidência ou informação invalidada), `DISPUTED` (evidências conflitantes).
- **Pesos da fórmula são hipóteses**, a calibrar com tarefas reais. R = relevância, C = confiabilidade, I = importância, U = utilidade, T = recência.
