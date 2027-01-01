# 01 · Grok

## Medidas

Lidas do CSS e dos pixels em 2026-12-23, no tema escuro.

| Papel | grok.com | docs.grok.com |
|---|---|---|
| Fundo na tela | `#1d1d1d` (pixel) | `#141211` (pixel), `rgb(19,18,17)` (CSS) |
| Caixa de escrita | `#181818` (pixel): **mais escura** que o fundo | |
| Superfícies | | `rgb(27,26,24)`, `rgb(29,28,27)`, `rgb(32,31,29)`, `rgb(46,43,41)` |
| Texto | cerca de `rgb(230,229,227)` | `rgb(252,252,252)` |
| Texto secundário | o mesmo a 65% e 47% | `rgb(194,194,194)`, `rgb(143,143,143)` |
| Botão principal | `rgb(254,254,252)`, texto escuro | |
| Fonte | X-VF, própria | xVf, própria |
| Pesos | 425 e 525 | 400, 500, 525, 550 |
| Tamanhos | 15px na interface, 28px na saudação | 14px, 12,5px, 15px |
| Raios | 999px em botões, 26px na caixa de escrita | 6, 12 e 16px |

A fonte é própria deles. A alternativa que já temos é a **Inter Variable**, que aceita peso 425 e 525. Para um ar mais técnico, a **Geist** e a **Geist Mono** aparecem em Paradev, Factory, ElevenLabs UI e shadcn/ui.

## Por que parece futurista

- **Vazio:** uma saudação, uma caixa de escrita, e nada mais.
- **Sem cor de marca:** o destaque é branco.
- **Degraus de cinza quase iguais** no lugar de bordas e sombras.
- **Pesos quebrados** (425/525), que dão um texto firme sem parecer negrito.
- **Pílula** nas ações e raio de 26px na caixa de escrita.

## Proposta de paleta (minha, a partir das medidas)

```css
.dark {
  --background: #141312;
  --sidebar: #1a1918;
  --card: #1d1c1b;
  --popover: #201f1d;
  --foreground: #e6e5e3;
  --muted-foreground: #9c9a96;
  --hairline: rgb(252 252 252 / 8%);
  --primary: #fefefc;
  --primary-foreground: #1a1918;
}
```

## Grok Bot, o produto da nossa `ref-01`

A documentação oficial descreve quase o mesmo conceito do Horlux: cada Bot é um colega com nome, função, conversa própria e memória. O que vale estudar:

| No Grok Bot | No Horlux |
|---|---|
| Criar um Bot: nome, forma e cor, e já abre a conversa | `new-agent-dialog.tsx` |
| **Bot principal**, que coordena os outros e é o seu contato | Não vi na interface: ideia forte para o orquestrador |
| Bots passam trabalho entre si e entregam para você aprovar | Pets que conversam entre si |
| Fixar Bots e juntá-los em seções na lateral | `pinned-pets.tsx`; faltariam as seções |
| Atividade, arquivos, perguntas e aprovações dentro da conversa | `activity-line.tsx`, `approval-card.tsx` |
| Rascunho editável com selo "precisa de aprovação" | `approval-card.tsx`: hoje só permite ou nega |
| Mensagem nova redireciona o trabalho em andamento | `composer.tsx` |
| `@` para citar Bot, grupo, rotina ou app | `composer.tsx` |
| Personagem, imagem gerada ou enviada como foto | `dot.tsx`, `avatar.tsx` |

O site do Cursor agora se apresenta como **Grok Build**.

## Fontes

- https://grok.com
- https://docs.x.ai/grok-bot (redireciona para docs.grok.com)
- https://docs.x.ai/grok-bot/bots
- https://docs.x.ai/grok-bot/chat-and-collaboration
- https://cursor.com/product
