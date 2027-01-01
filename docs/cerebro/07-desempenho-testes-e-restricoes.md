# Desempenho, testes e restrições

Custo, testes exigidos, restrições arquiteturais e o que deve ser entregue. Parte da [memória persistente](README.md).

## Etapa 8 — Desempenho e custo

O sistema deve priorizar operações determinísticas.

Não execute chamadas de LLM para cada arquivo, teste ou commit.

Evite armazenar logs completos, resultados repetidos e grandes documentos diretamente nas tabelas SQL.

Utilize referências aos artefatos originais quando possível.

Considere processamento assíncrono para eventos, agregação de métricas e atualização de contadores.

Evite escritas desnecessárias no caminho crítico de execução dos agentes.

Garanta que falhas no serviço de memória não interrompam a execução normal dos agentes ou dos testes.

## Etapa 9 — Testes e validação

Crie testes para:

- Criação e atualização de memórias.
- Atualização correta dos timestamps.
- Registro de evidências.
- Associação de evidências a verificações.
- Registro de commits.
- Registro de testes aprovados e falhos.
- Registro de acessos.
- Registro de feedback.
- Atualização de prioridade.
- Invalidação de evidências.
- Revalidação de memórias.
- Recuperação por projeto.
- Recuperação por contexto.
- Isolamento entre projetos.
- Concorrência entre agentes.

Verifique especialmente se múltiplos agentes conseguem registrar e recuperar informações sem sobrescrever ou corromper dados.

## Restrições arquiteturais

- Preserve a arquitetura existente.
- Não acople a memória a um modelo específico.
- Não crie dependência obrigatória de um provedor de LLM.
- Não introduza infraestrutura complexa sem necessidade.
- Priorize SQL e os recursos existentes.
- Não implemente um banco de grafos nesta etapa.
- Não implemente embeddings ou busca vetorial sem avaliar primeiro o mecanismo atual.
- Não copie conteúdo completo de artefatos que já possuem referência persistente.
- Não permita que uma declaração do agente seja tratada automaticamente como evidência verificada.

## Entrega esperada

Ao concluir:

1. Apresente a arquitetura implementada.
2. Apresente as alterações no modelo de dados.
3. Explique os fluxos de gravação e recuperação.
4. Explique a integração do harness.
5. Apresente os testes executados e resultados reais.
6. Documente como outros agentes devem registrar e recuperar memórias.
7. Identifique limitações e melhorias futuras.

Implemente de forma incremental, mantendo compatibilidade com os recursos existentes.

**Importante:** não comece criando todas as tabelas imediatamente. Primeiro analise o sistema atual, identifique o que já existe e apresente um plano de evolução. Só então implemente cada etapa e valide seus resultados.
