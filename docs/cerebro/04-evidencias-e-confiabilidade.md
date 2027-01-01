# Evidências e confiabilidade

Como uma afirmação é sustentada por evidências e como a confiabilidade é calculada. Parte da [memória persistente](README.md).

## Etapa 4 — Evidências e confiabilidade

Implemente rastreabilidade entre memórias, afirmações e evidências.

Sempre que possível, uma memória deverá possuir referências verificáveis.

A confiabilidade deve considerar:

- Proveniência da informação.
- Tipo de evidência.
- Resultado da verificação.
- Commit ou versão em que a evidência foi observada.
- Atualidade da evidência.
- Existência de evidências contraditórias.

Não trate `last_accessed_at` como prova de confiabilidade.

Não trate `last_verified_at` isoladamente como garantia de validade. Registre contra qual commit ou versão ocorreu a verificação.

Quando necessário, permita dividir uma memória em afirmações menores, para que cada afirmação possua evidências próprias.

## Artefato, afirmação e memória são coisas diferentes

| Conceito  | Exemplo                                                       | Função                   |
| --------- | ------------------------------------------------------------- | ------------------------ |
| Artefato  | Teste `auth.service.spec.ts`                                  | Evidência original       |
| Afirmação | Login valida o JWT antes de autorizar acesso                  | Conhecimento recuperável |
| Memória   | O módulo de autenticação utiliza JWT com validação no backend | Contexto compartilhado   |

O teste não é copiado para a memória. A memória registra a informação relevante e aponta para o artefato que a sustenta. Exemplo:

- **Afirmação:** o endpoint de login valida as credenciais e retorna um JWT.
- **Evidências:** implementação `auth.service.ts`; teste `auth.service.spec.ts`; commit `a81c2f`; última execução com sucesso; ambiente de testes unitários; 18 testes aprovados.

Isso vale mais do que a IA registrar "o login está funcionando".

## Confiabilidade atualizada pelo harness

Uma afirmação ("o endpoint /api/products aceita paginação") tem evidência `products.controller.spec.ts`, verificada no commit `a81c2f` com PASS. Se outro agente altera o controller (commit B), o harness percebe que o arquivo relacionado mudou. A memória não é apagada: a afirmação passa a `NEEDS_VERIFICATION`.

```
MEMÓRIA: Paginação disponível
          |
          v
Evidência vinculada ao commit A
          |
          v
Código alterado no commit B
          |
          v
Evidência antiga?
          |
          v
NEEDS_VERIFICATION
```

Isso evita que uma memória verdadeira ontem seja apresentada como verdade absoluta hoje.

Um teste aprovado prova que o comportamento passou **naquele cenário e ambiente**, não que o sistema todo está correto. Por isso é preciso registrar o **escopo da verificação**.

## Verification é independente da memória

`Verification` (id, project_id, commit_hash, verification_type, command, environment, status, executed_at) registra uma execução. Várias evidências apontam para a **mesma** verificação: se dez afirmações são sustentadas pelos mesmos testes, não se registram dez execuções iguais. Isso permite consultar:

- Quais memórias foram verificadas no último commit?
- Quais afirmações perderam evidência depois de uma alteração?
- Quais testes sustentam determinada decisão arquitetural?
- Quais módulos têm conhecimento sem testes associados?
