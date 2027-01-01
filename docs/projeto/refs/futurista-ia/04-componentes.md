# 04 · Componentes e efeitos

O Horlux usa React 19, Tailwind 4 e Radix, então tudo abaixo é candidato. Ainda **não foi instalado nem testado** no app.

## Estrutura: shadcn/ui

O **AI Elements** da Vercel (`elements.ai-sdk.dev`) avisa que seria descontinuado no fim de novembro de 2026 e mudou para o shadcn/ui. Usar a versão nova: https://ui.shadcn.com/docs/ai-elements. O código é copiado para o projeto.

| Componente | Para quê | No Horlux |
|---|---|---|
| **Trace** | Base das etapas do agente | `activity-line.tsx` |
| **Reasoning** | Raciocínio recolhível | Novo |
| **Tool** / **Terminal** | Ação e saída do comando ao vivo | `activity-line.tsx` |
| **Plan** / **Queue** / **Task** | Passos e progresso | Camada de trabalho |
| **Subagent** | Trabalho de um agente chamado por outro | Mensagens entre pets |
| **Confirmation** | Aprovar ou negar | `approval-card.tsx` |
| **Context** | Uso da janela de contexto | `MedidorContexto` |
| **Prompt Input** / **Model Selector** | Caixa de escrita, modelo e esforço | `composer.tsx` |
| **Message Scroller** | Rolagem estável durante a resposta | `chat-thread.tsx` |
| **Marker** | Divisores entre turnos | `day-separator.tsx` |
| **Checkpoint** / **File Tree** / **Test Results** | Voltar, arquivos, testes | Novo |

## Efeitos

Versão e licença conferidas no npm em 2026-12-23.

| Pacote | O que faz | Licença | No Horlux |
|---|---|---|---|
| **`bot-avatars`** 0.2.2 | 18 formas 3D com rosto vivo, que pulam trabalhando. Canvas comum, sem WebGL e sem dependências | MIT | `dot.tsx` |
| **`thinking-orbs`** 0.3.2 | Orbe de pontos com estados: trabalhando, buscando, resolvendo, ouvindo | MIT | `typing-bubble.tsx` |
| **`border-beam`** 1.4.1 | Luz que corre na borda | MIT | `composer.tsx`, `approval-card.tsx` |
| **`liquid-gooey`** 0.2.2 | Formas que se fundem | MIT | Pets passando trabalho |
| **`@paper-design/shaders-react`** 0.0.84 | Dithering, dot grid, grain, mesh gradient, liquid metal, pulsing border | Apache-2.0 | Login e tela vazia |
| **`motion`** 15.0.3 | Animação geral | MIT | Transições |
| **`cmdk`** 1.1.1 | Paleta ⌘K | MIT | `search-box.tsx` |

Os quatro primeiros são do https://libraries.dev. Alguns estados são pagos, como "Sleeping" nos avatares e "Weaving" e "Shaping" nos orbes.

Outras opções: **ElevenLabs UI** (orbe, texto com brilho, matriz de LED, ondas de voz), **Orbkit** (orbes em WebGL) e **Magic UI** (outro border beam).

## Cuidados no Tauri

- **Testar no Linux primeiro.** Lá o Tauri usa WebKitGTK, e WebGL e `backdrop-filter` podem pesar ou falhar. Dar preferência a CSS e canvas simples.
- **Um efeito por vez na tela**, e só enquanto o agente trabalha. Com 10 pets, nada de 10 animações.
- **Respeitar `prefers-reduced-motion`.**
- **Pausar tudo com a janela escondida**, para não gastar bateria.

## Fontes

- https://ui.shadcn.com/docs/changelog/2026-10-ai-elements
- https://ui.shadcn.com/docs/changelog/2026-06-chat-components
- https://libraries.dev/bots.html · https://libraries.dev/orbs.html · https://libraries.dev/beam.html
- https://shaders.paper.design
- https://ui.elevenlabs.io/docs/components
- https://github.com/zzzzshawn/orbkit
- https://magicui.design/docs/components/border-beam
