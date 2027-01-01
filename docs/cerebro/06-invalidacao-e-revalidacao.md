# Invalidação e revalidação

Como detectar memória desatualizada e revalidá-la sem apagar o histórico. Parte da [memória persistente](README.md).

## Etapa 6 — Invalidação e revalidação

Quando arquivos, símbolos ou contratos associados a uma evidência forem modificados:

1. Identifique as evidências afetadas.
2. Identifique as memórias dependentes dessas evidências.
3. Marque as memórias potencialmente desatualizadas como NEEDS_VERIFICATION.
4. Preserve o histórico anterior.
5. Revalide por meio de testes, análise de código ou revisão apropriada.
6. Atualize o status somente quando houver evidência suficiente.

Uma alteração de arquivo não deve invalidar automaticamente toda memória relacionada ao arquivo.

A invalidação deve considerar a relação entre a alteração e a afirmação sustentada.

## Exemplo de invalidação

```
Memória:
"Produtos possuem paginação por página e limite."

Evidência:
products.controller.ts
Commit: A

Novo commit:
products.controller.ts foi alterado.

Ação:
Memória -> NEEDS_VERIFICATION

Próxima etapa:
Executar verificações relevantes.

Se passar:
Memória -> ACTIVE

Se falhar:
Memória -> DISPUTED ou INVALIDATED
```

Mudar um arquivo não prova que a memória ficou falsa; só indica que a evidência pode precisar de revisão. Por isso a evidência é associada a commit e a referência específica (arquivo, símbolo, teste).
