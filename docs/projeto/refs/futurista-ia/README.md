# Referências: cara futurista de IA (estilo Grok)

Pesquisa de 2026-12-23. É só referência: nada no app foi alterado.

| Arquivo | O que tem |
|---|---|
| [01-grok.md](01-grok.md) | O visual do Grok medido no site: cores, fonte, raios. E o Grok Bot, o produto da nossa `ref-01` |
| [02-orquestradores.md](02-orquestradores.md) | Apps parecidos com o Horlux e o que aproveitar de cada um |
| [03-termos.md](03-termos.md) | Glossário: os nomes usados na área, para pesquisar e para dar prompt |
| [04-componentes.md](04-componentes.md) | Componentes e efeitos prontos, com licença, ligados aos arquivos do Horlux |

## As 5 conclusões

1. **O Grok não é neon nem preto puro.** É cinza quase preto e levemente quente, texto off-white, botão principal branco. O "futurista" vem da contenção. O nosso fundo atual puxa para o azul (`oklch(0.16 0.005 260)`).
2. **Cor só em quem está vivo.** A interface é cinza; quem tem cor é o agente e o status. Já temos isso nos pets.
3. **O movimento conta o que a IA está fazendo.** Orbe pensando, texto com brilho, borda acesa enquanto trabalha. Parado, nada se mexe.
4. **O trabalho do agente aparece em linhas**, não em balões: "Pensou por 5s", "Rodou `git diff`", "Falhou ao rodar…", cada uma expansível. É a maior diferença entre um chat comum e um app de agentes.
5. **A lista lateral diz quem precisa de você**: em andamento, precisa de você, pronto para revisão.

## Por onde eu começaria

| Ordem | Mudança | Onde no Horlux | Esforço |
|---|---|---|---|
| 1 | Paleta cinza quente e botão principal branco | `src/assets/main.css` | Baixo |
| 2 | Orbe e texto com brilho no "pensando" | `src/ui/typing-bubble.tsx`, `progress-line.tsx` | Baixo |
| 3 | Borda acesa na caixa de escrita enquanto o agente trabalha | `src/ui/composer.tsx` | Baixo |
| 4 | Atividade em linhas expansíveis (Trace) | `src/ui/activity-line.tsx` | Médio |
| 5 | Pets em 3D com estados | `src/ui/dot.tsx` | Médio |
| 6 | Lista lateral agrupada por status | `src/ui/sidebar.tsx` | Médio |

**Para decidir antes:** `docs/projeto/04` adota as regras da Apple (corpo de 17px). Os apps daqui são mais densos, em geral de 14 a 15px. Dá para manter a estrutura da Apple e trocar só paleta, densidade e movimento.

## Limites da pesquisa

- `x.ai` bloqueou o acesso automático. As medidas vêm de `grok.com` (deslogado) e `docs.grok.com`.
- Não há captura do app do Grok Bot por dentro: a descrição vem da documentação oficial e da nossa `ref-01`.
- As capturas eram de terceiros e não são publicadas aqui. Não usar marca, mascote ou fonte deles no produto.
