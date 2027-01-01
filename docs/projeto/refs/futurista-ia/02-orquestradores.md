# 02 · Orquestradores parecidos com o Horlux

| App | O que é | O que aproveitar |
|---|---|---|
| **Conductor** | App de Mac que roda Claude Code, Codex, Cursor e outros em paralelo, um workspace por tarefa | Três colunas: agentes, conversa, arquivos alterados com terminal. "17 tool calls, 3 messages" recolhido em uma linha |
| **Paradev** (ex-Superset) | Workspace de código aberto para qualquer agente, local ou na nuvem | Abas por tarefa. Lateral com Fixados, Trabalhando, projetos e Concluídos |
| **Grok Build** (ex-Cursor) | Janela própria para vários agentes em vários repositórios | Lateral com "Em andamento" e "Pronto para revisão", com `+123 -21` em cada item |
| **Devin** | Engenheiro autônomo na nuvem | Lateral com Bots, "Needs you" e Sessões. PR como cartão, com gravação do teste |
| **ChatGPT / Codex** | Projetos e conversas longas no desktop | Menu "+" com objetivo, modo plano e plugins. Também tem uma seção chamada "Pets" na documentação |
| **Nimbalyst** | Gerenciador MIT para Mac, Windows e Linux | Tarefas que os agentes atualizam sozinhos: perto da nossa camada de trabalho |
| **Linear Agents** | Agentes como colegas dentro do gerenciador de tarefas | "ENG-2844 adicionado ao contexto" como etiqueta na conversa. Fundo `rgb(8,9,10)`, peso 510 |
| **Warp** | Infraestrutura para "fábricas de software" | Título em fonte mono, grade de pontos |
| **Factory** | Agentes de código para empresas | Preto e branco, mono nos botões e rótulos |
| **Vibe Kanban** | Quadro kanban de agentes | O quadro como visão geral. Está sendo encerrado e segue com a comunidade | [site](https://vibekanban.com) |

## O que se repete

1. **Três colunas:** agentes, conversa, resultado (diff, terminal, navegador).
2. **Lateral por status**, e não só por data.
3. **Um espaço isolado por agente**, em geral com worktree do Git.
4. **O resultado é um objeto**: PR, diff ou página como cartão, não texto solto.
5. **Caixa de escrita com controles**: modelo, esforço, permissão e local, logo abaixo do texto.
6. **Escuro neutro.** Nenhum dos escuros medidos usa fundo colorido forte:

| Site | Fundo | Fonte |
|---|---|---|
| Conductor | `rgb(20,17,16)` | do sistema |
| Cursor / Grok Build | `rgb(20,18,11)` | própria e Berkeley Mono |
| Linear | `rgb(8,9,10)` | Inter e Berkeley Mono |
| Nimbalyst | `rgb(10,10,10)` | Inter |
| Paradev | cinza neutro, quase preto | Geist e Geist Mono |

## Fontes

- https://www.conductor.build e https://www.conductor.build/docs
- https://superset.sh
- https://cursor.com/product e https://cursor.com/blog/cursor-3
- https://devin.ai
- https://developers.openai.com/codex/app/features
- https://nimbalyst.com
- https://linear.app/agents
- https://www.warp.dev · https://factory.ai · https://vibekanban.com
