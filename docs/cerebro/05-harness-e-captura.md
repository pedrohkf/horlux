# Harness e captura

O que o harness captura do ambiente, o relatório do agente e a decisão de como capturar. Parte da [memória persistente](README.md).

## O harness como camada de persistência (terceiro documento, 2026-11-09)

O harness não só controla os agentes: ele transforma o trabalho que eles já fazem em conhecimento persistente e verificável. Não há processo paralelo pedindo à IA que documente tudo (custo maior, mais etapas, provavelmente ignorado). O harness **captura o que já existe** e não pede ao agente que reescreva a tarefa.

```
              AGENTE
                 |
                 v
           Executa tarefa
                 |
                 v
        Produz artefatos normais
                 |
                 v
          HARNESS CAPTURA
                 |
        +--------+--------+
        |        |        |
       Specs   Testes   Commits
        |        |        |
        +--------+--------+
                 |
                 v
        PROCESSAMENTO
                 |
                 v
       MEMÓRIA COMPARTILHADA
                 |
        +--------+--------+
        |        |        |
      Claims   Evidências Relações
        |        |        |
        +--------+--------+
                 |
                 v
        OUTROS AGENTES CONSULTAM
```

## Etapa 5 — Integração com o harness

O harness deverá capturar informações já produzidas durante o desenvolvimento.

Não crie etapas desnecessárias que obriguem o agente a repetir informações.

### Captura de Git

Identificar:

- Commits.
- Hash.
- Mensagem.
- Branch.
- Autor.
- Arquivos modificados.
- Relação com a tarefa atual.

### Captura de testes

Identificar:

- Comando executado.
- Framework.
- Resultado.
- Quantidade de testes.
- Falhas.
- Relatório de execução.
- Commit testado.

### Captura de specs e contratos

Identificar arquivos e artefatos relevantes, incluindo:

- Specs técnicas.
- OpenAPI.
- DTOs.
- Schemas.
- Interfaces.
- Contratos de API.
- Documentação técnica.

Não copie arquivos completos desnecessariamente para a memória. Preserve referências aos artefatos originais e extraia somente conhecimento relevante.

### Relatório declarativo do agente

Permita que o agente informe ao harness, ao concluir uma tarefa:

- O que foi implementado.
- Quais arquivos foram modificados.
- Quais decisões técnicas foram tomadas.
- Quais contratos foram criados ou modificados.
- Quais testes foram executados.
- Quais testes passaram ou falharam.
- Quais limitações permanecem.
- Quais afirmações devem ser registradas na memória.

O relatório deve utilizar uma estrutura validada e documentada.

Sempre que possível, valide os dados declarados pelo agente contra os eventos observados pelo harness.

Não aceite como resultado de teste uma declaração do agente sem evidência correspondente.

## Fluxo de captura

```
Agente implementa funcionalidade
              |
              v
       Harness observa eventos
              |
       +------+------+
       |      |      |
      Git   Testes  Specs
       |      |      |
       +------+------+
              |
              v
      Consolida evidências
              |
              v
       Recebe relatório
        do agente
              |
              v
      Extrai afirmações
              |
              v
      Registra memórias
              |
              v
      Vincula evidências
              |
              v
      Atualiza relações
```

O harness prefere processamento determinístico: sem chamada de LLM por arquivo ou teste. A IA entra só para interpretar decisões, extrair afirmações ou estabelecer relações semânticas.

Eventos que o harness captura: specs e contratos (OpenAPI, schemas, DTOs, interfaces); testes (comando, resultado, quantidade, falhas, relatório); Git (hash, mensagem, autor, arquivos, branch, relação com tarefas); alterações de código (arquivos e símbolos modificados, para achar memórias e evidências que podem ter ficado velhas); relatório estruturado do agente (decisões, funcionalidades, contratos, limitações).

## Custo: a persistência é determinística

O raciocínio pesado já aconteceu durante a implementação. Não há nova chamada de LLM para cada teste, arquivo ou commit.

| Operação                               | Responsável           | Custo adicional esperado |
| -------------------------------------- | --------------------- | ------------------------ |
| Capturar resultado de teste            | Harness               | Muito baixo              |
| Capturar commit                        | Harness               | Muito baixo              |
| Identificar arquivos alterados         | Git/Harness           | Muito baixo              |
| Registrar evidências                   | SQL                   | Muito baixo              |
| Extrair afirmações de specs existentes | Harness ou agente     | Depende da estratégia    |
| Relacionar afirmações semanticamente   | IA, quando necessário | Variável                 |
| Revalidar evidências                   | CI/testes             | Depende da execução      |

## Decisão em aberto: como o harness captura

- **A. Captura por eventos:** o harness observa o ambiente (criação de arquivos, execução de testes, commits, alterações em specs, resultado de comandos).
- **B. Captura declarativa:** o agente termina a tarefa e entrega um relatório estruturado (o que alterou, quais afirmações foram estabelecidas, quais testes rodou, quais evidências sustentam cada uma).

Recomendação do texto: **combinar os dois.** Eventos automáticos para fatos objetivos; relatório declarativo para contexto, decisões e afirmações; verificação independente para validar o que puder. A arquitetura fica desacoplada de Claude, Codex ou qualquer modelo.

Pergunta que ficou aberta: o harness observa diretamente o ambiente (Git, terminal, testes, arquivos), ou cada agente também tem uma ferramenta explícita, como `memory.register_evidence()`? Essa escolha muda a divisão de responsabilidades entre agente, harness e banco.

## Decisão (2026-11-09): observar o ambiente, com uma ferramenta só para o que não dá para observar

**Base: o harness observa o ambiente.** Fatos objetivos (teste, comando, código de saída, commit, arquivos alterados) vêm da observação, não do agente.

- Não depende de o agente lembrar de chamar algo.
- É mais confiável: resultado visto pelo harness é evidência; declaração do agente é só `AGENT_REPORT` e nunca vale como resultado de teste sozinha.
- Custa zero token.
- Funciona com qualquer modelo.

**Complemento: uma ferramenta do agente, só para o que o ambiente não mostra.** O ambiente diz o que aconteceu, não o porquê. Decisões, limitações e as afirmações que valem virar memória vêm de um relatório estruturado, entregue **uma vez, ao concluir a tarefa** (por exemplo `concluir_tarefa`, no MCP). O harness confere o relatório contra o que ele mesmo observou.

**Quando capturar:** no momento do evento, não só no fim. Observar apenas no final repete o problema do histórico incompleto ou atrasado. Captura-se no evento e consolida-se no fim da tarefa.

**Como ficaria no Horlux (a confirmar na análise da Etapa 1):**

- Testes e terminal: hooks do Claude Code (`PostToolUse` em comandos Bash) registram comando, código de saída e resultado.
- Git: o harness lê commit, branch, autor e arquivos do repositório.
- Relatório declarativo: ferramenta no servidor MCP, validada contra o observado.
