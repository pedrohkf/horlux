# Memória persistente, evidências e verificação

Ideia do Pedro, passada em 2026-11-09 em três textos. **É a referência do cérebro.** Substitui os documentos antigos de `docs/cerebro/` (captura por transcript, fila e revisão), que foram apagados e continuam no histórico do Git.

Sistema de memória compartilhada entre agentes de IA (Frontend, Backend, QA e outros): persistente, com prioridade, evidências rastreáveis e integração com o harness, independente de modelo e de sessão.

## Por assunto

1. [Visão e arquitetura](01-visao-e-arquitetura.md): contexto, objetivos, princípios e o desenho geral.
2. [Modelo de dados](02-modelo-de-dados.md): as seis entidades e as decisões de modelagem.
3. [Prioridade e recuperação](03-prioridade-e-recuperacao.md): fórmula de ranking, regras de status e recuperação contextual.
4. [Evidências e confiabilidade](04-evidencias-e-confiabilidade.md): artefato, afirmação e memória; verificações compartilhadas.
5. [Harness e captura](05-harness-e-captura.md): o que é capturado, relatório declarativo e a decisão de observar o ambiente.
6. [Invalidação e revalidação](06-invalidacao-e-revalidacao.md): detectar o que ficou desatualizado.
7. [Desempenho, testes e restrições](07-desempenho-testes-e-restricoes.md): custo, testes, limites e entrega.
8. [Plano e estado](08-plano-e-estado.md): análise inicial, fases e o código que já existe.
9. [Análise da Etapa 1](09-analise-da-etapa-1.md): o que o código já tem contra a especificação, riscos, plano e decisões pendentes.
10. [Guia para agentes](10-guia-para-agentes.md): as tabelas como estão no banco e como um agente deve buscar e salvar memórias.

## Decisões tomadas

- **Captura:** o harness observa o ambiente (testes, terminal, Git) e o agente entrega um relatório só ao concluir a tarefa. Ver [05](05-harness-e-captura.md).
- **Começar pelas fases 1 e 2** (memórias, evidências e verificações), antes da captura automática. Ver [08](08-plano-e-estado.md).

## Próximo passo

Responder as 4 decisões pendentes no fim do [doc 09](09-analise-da-etapa-1.md). Só depois disso começa qualquer alteração estrutural.
