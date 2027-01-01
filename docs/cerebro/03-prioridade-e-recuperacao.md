# Prioridade e recuperação

Como as memórias são ordenadas e quais entram no contexto de uma tarefa. Parte da [memória persistente](README.md).

## Etapa 3 — Sistema de prioridade

Implemente um mecanismo de ranking que considere:

- Relevância contextual.
- Confiabilidade.
- Importância.
- Utilidade histórica.
- Recência.

Utilize inicialmente a seguinte fórmula experimental:

```
Score = 0.35 * Relevância
      + 0.25 * Confiabilidade
      + 0.20 * Importância
      + 0.10 * Utilidade
      + 0.10 * Recência
```

Esses pesos devem ser configuráveis e não devem ficar espalhados pela implementação.

Regras:

- Memórias INVALIDATED não podem ser apresentadas como conhecimento atual.
- Memórias DISPUTED devem carregar sinalização explícita.
- Memórias NEEDS_VERIFICATION podem ser recuperadas com aviso.
- Memórias novas não devem receber penalidade excessiva pela falta de histórico.
- Acessos repetidos não devem aumentar indefinidamente a prioridade.
- Relevância contextual e importância estrutural devem permanecer distintas.

Não confunda prioridade com confiabilidade.

Não utilize uma nota arbitrária gerada por LLM como única fonte de confiabilidade.

## Etapa 7 — Recuperação contextual

Ao recuperar memórias para uma tarefa:

- Considere o projeto.
- Considere a consulta.
- Considere os módulos envolvidos.
- Considere as relações entre memórias.
- Considere a confiabilidade.
- Considere a prioridade.
- Considere a recência.
- Considere o orçamento de tokens.

Retorne apenas informações relevantes.

Inclua referências às evidências e sinalize informações que precisem de verificação.

O mecanismo deve permitir que agentes diferentes recuperem o mesmo conhecimento sem depender de uma sessão específica.
