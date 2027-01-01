# 03 · Componentes da interface (planejamento)

Conversa de 2026-11-08. Só planejamento: nada disto foi implementado. A ideia é criar a nossa própria camada de componentes (em `src/ui/`, no lugar dos arquivos de `src/components/ui/` que vieram do shadcn), com identidade própria. Distribuir como registry e site fica para depois.

## O que o app é (decisões do Pedro)

- O Horlux é um app de **conversa com agentes**, que aqui se chamam **pets**.
- **Vários pets por projeto.** Cada projeto tem o seu grupo de pets.
- Cada pet é **um agente de verdade**: ele fala com uma IA de código como **Claude Code, Codex, Gemini** e outras. Pets diferentes podem usar IAs diferentes.
- **Os pets conversam entre si.**
- Todos usam o **cérebro** (o SQLite com notas e o grafo), que já existe.
- **Por enquanto não há várias janelas.** A tela é uma só: lista de conversas e a conversa aberta. Só os agentes importam agora.
- **Estrutura de mensagem** como a do WhatsApp (lista de conversas, balões, separador de dia), mas a **estética segue os padrões da Apple**, que são a inspiração e o foco principal do projeto.

## Referências

Duas capturas de tela de um vídeo do YouTube sobre um time de agentes de IA (não publicadas aqui). Elas são de outro produto, então servem de inspiração de **estrutura**, não para copiar a marca, os mascotes ou o texto. As fotos são da tela e estão borradas, então a leitura abaixo é aproximada.

O que se vê e vale aproveitar:

- **Janela estilo macOS**, escura, com fundo translúcido (material "vibrancy"), botões de fechar, minimizar e maximizar no canto, e cantos bem arredondados.
- **Barra lateral esquerda** com, de cima para baixo:
  - um botão de **lupa** (pesquisa) e um botão de **+** (novo pet);
  - uma **fileira de pets fixados**, com o pet grande e o nome embaixo;
  - a **lista de conversas**: pet à esquerda, nome em negrito, última mensagem em uma linha embaixo, **bolinha azul** à direita quando há mensagem não lida; a conversa aberta fica num **destaque translúcido arredondado**;
  - no canto inferior, a **conta**: avatar redondo, nome e um botão pequeno ao lado.
- **Os pets são blobs com dois olhinhos**, cada um com forma e cor próprias (círculo, gota, triângulo arredondado, quadrado arredondado, na cor verde, vermelha, rosa, laranja). Esse é o "Dot".
- **Topo da conversa:** o pet e o nome centralizados.
- **Separador de dia:** "Hoje 13:39", pequeno e centralizado.
- **Balões:** os do pet são translúcidos, sem rabinho, alinhados à esquerda; os do usuário são **na cor do pet**.
- **Linha de atividade** entre as mensagens: uma ação do agente (por exemplo "Criar 4 agentes…"), com horário e botões de gostei e não gostei.
- **Origem da mensagem entre pets:** uma etiqueta "Mensagem de [pet]" antes do balão, e "Mensagem para 4 pets" quando vai para vários.
- **Caixa de escrita:** uma pílula arredondada embaixo, com **+** à esquerda, o texto de apoio "Mensagem para [pet]" e um botão redondo de enviar **na cor do pet**.
- **Painel direito** (na segunda captura): o pet em destaque com abas. O texto está ilegível na foto.

## Direção visual: padrões da Apple

Decisões para a fase de design:

- **Tipografia:** pilha de fontes do sistema (`-apple-system`, `system-ui`). A fonte SF só pode ser usada em plataformas da Apple, então no Linux e no Windows cai para uma fonte neutra, e precisamos escolher uma de licença aberta como reserva (por exemplo Inter).
- **Materiais translúcidos:** fundo com desfoque (`backdrop-filter`) e camadas por profundidade, em vez de cinzas chapados.
- **Cantos contínuos e generosos**, sombras suaves, bastante respiro.
- **Escuro por padrão**, com tema claro. As duas referências são escuras.
- **Movimento:** transições curtas com curva de mola, sem exagero. Respeitar "reduzir movimento".
- **Ícones:** os SF Symbols são da Apple e não podem ser usados fora dela. Usar um conjunto aberto de linhas finas, com traço semelhante.
- **Acessibilidade:** contraste, foco visível, teclado, leitor de tela (o Radix cuida da base).
- **Ressalva técnica:** o Pedro usa Linux, e o desfoque de janela e os botões estilo macOS dependem do sistema. No Tauri, o fundo translúcido da janela é bem suportado no macOS e **limitado no Linux**. Precisamos testar cedo, e ter um visual que funcione bem **sem** o desfoque do sistema (cor translúcida simulada dentro da própria página). A barra de título provavelmente será desenhada por nós.

## Modelo de dados (resumo)

```
Projeto 1 ── N Pet
Pet:       nome, forma, cor, ia (claude-code | codex | gemini | ...), projeto
Conversa:  uma por pet; mensagens do usuário, do pet e de outros pets
Cérebro:   notas por projeto, compartilhadas pelos pets daquele projeto
```

O cérebro já guarda `projeto` em cada nota, então os pets do mesmo projeto enxergam as mesmas notas. Quem escreveu a nota (qual pet) ainda não é registrado. Fica como campo a acrescentar quando os pets existirem.

## Componentes

### 1. Dot (o pet)
Blob em SVG com **forma, cor e dois olhos**. Aparece em todo lugar onde o pet aparece.
- **Props:** `forma`, `cor`, `tamanho`, `estado`.
- **Estados:** parado, pensando e falando, mostrados nos olhos (piscar, olhar para o lado, boca ou movimento sutil).
- **Decidido:** o desenho é **nosso**, original, e não imita os mascotes das referências. A escolha de forma e cor é do usuário ao criar o pet, com uma sugestão gerada a partir do nome. A paleta precisa funcionar nos temas claro e escuro.
- **Fica para o desenho:** o conjunto de formas, a paleta e as animações. Será uma etapa própria.
- Até lá, o Dot provisório é um círculo colorido com dois pontos.

### 2. PinnedPets (pets fixados)
Fileira de pets grandes no topo da barra lateral, com o nome embaixo e um selo opcional de status. Serve de acesso rápido aos pets mais usados.

### 3. ChatCard (item da lista de conversas)
- **Conteúdo:** Dot à esquerda, **nome em negrito**, **última mensagem do pet** em uma linha, cortada com reticências.
- **Não lida:** bolinha azul à direita. **Não mostra horário** na primeira versão, como na referência.
- **Estados:** normal, hover, selecionado (destaque translúcido arredondado) e pensando (o Dot anima).
- **Fixar:** a conversa fixada sobe para a fileira de PinnedPets.

### 4. SearchBox (pesquisa)
- A lupa no topo da barra lateral abre o campo de pesquisa. Atalho `Ctrl/⌘+K`.
- **Decidido:** pesquisa o **texto completo** das conversas, não só o nome e a última mensagem. Reaproveita o FTS5 do SQLite que o cérebro já usa. Mostra o trecho encontrado com o termo destacado, e ao clicar abre a conversa na mensagem.
- Os botões de lupa e de **+** (novo pet) ficam juntos no topo, como na referência.

### 5. PetHeader (pet que está falando)
- Dot e nome, **centralizados** no topo da conversa.
- Mostra o estado (pensando, digitando) e a IA que o pet usa (Claude Code, Codex, Gemini). Clicar abre o PetPanel, quando existir.

### 6. ChatThread (a conversa)
- **DaySeparator:** na primeira mensagem de cada dia mostra o dia e o horário ("Hoje 13:39"). Cada mensagem também guarda o seu horário.
- **MessageBubble:** o do pet é translúcido e sem rabinho; o do usuário é **na cor do pet**.
- **Conteúdo:** **Markdown e blocos de código com cópia**, porque os pets são agentes de código. A resposta chega em **streaming**, aos pedaços.
- **ActivityLine:** linha compacta com a ação do agente (o que ele está fazendo ou fez), o horário e o feedback (gostei e não gostei). É o que mostra, sem poluir, que o pet usou ferramentas.
- **MessageSource:** etiqueta "Mensagem de [pet]" quando a mensagem veio de outro pet, para ficar claro quem falou com quem.
- **Rolagem:** automática para o fim, e um botão "ir para o fim" quando o usuário subiu a leitura.
- **Anexos** aparecem dentro do balão (imagem em miniatura, arquivo como cartão).

### 7. Composer (escrever no chat)
- Pílula de uma linha que cresce com o texto até um limite, e depois rola.
- **AttachButton (+):** abre a escolha de arquivos e imagens. Também aceita **colar imagem** e **arrastar e soltar**.
- **AttachmentChip:** miniatura do anexo acima da caixa, com botão de remover, antes de enviar.
- **SendButton:** redondo, **na cor do pet**.
- **Teclado:** Enter envia, Shift+Enter quebra linha.
- Texto de apoio: "Mensagem para [nome do pet]".
- **Fora da primeira versão:** botão de microfone (a referência tem).

### 8. Avatar
Círculo com a imagem da conta do GitHub (`avatarUrl`). Sem imagem, mostra as **iniciais**. Tamanhos pequeno, médio e grande.

### 9. AccountBadge (conta)
No **canto inferior da barra lateral**: Avatar, nome da conta e um botão pequeno ao lado. Clicar abre um menu com **Sair** e as opções da conta. Substitui a aba Perfil atual.

### 10. PetPanel (painel do pet, fase 2)
Painel à direita, que abre pelo PetHeader. Mostra o Dot, o nome, a IA usada, o projeto, o estado e o acesso às **notas do cérebro** daquele projeto (onde o grafo que já existe entra). Fica fora da primeira versão.

## Base (tokens e primitivos)

Antes dos componentes acima precisa existir a fundação:
- **Tokens:** cores, materiais translúcidos, raio, espaçamento, tipografia, sombras, movimento e os dois temas.
- **Primitivos:** `Button`, `IconButton`, `Input`, `Tooltip`, `Menu`, `Separator`, `ScrollArea`.
- **Comportamento acessível** vem do Radix (foco, teclado, leitor de tela). Não vamos reescrever isso.

## Já existente e a migrar
- `Button`, `Card`, `Field`, `Label`, `Separator` (de `src/components/ui/`), usados no `LoginForm`.
- `BrainGraph` (aba Cérebro): as cores dos nós são hex fixos e precisam passar a seguir os tokens. Na nova estrutura, o grafo vira o conteúdo do PetPanel ou uma seção própria.
- As abas Perfil e Cérebro do `App.tsx` somem na nova estrutura: o perfil vira o AccountBadge.

## Ordem sugerida
1. Tokens, materiais translúcidos e os temas. **Testar o desfoque no Linux logo no começo.**
2. Primitivos (`Button`, `IconButton`, `Input`, `Tooltip`, `Menu`).
3. `Avatar` e `AccountBadge` (os mais simples, já temos os dados do GitHub).
4. `Dot` provisório; depois o desenho de verdade dos pets.
5. Barra lateral: `SearchBox`, `PinnedPets` e `ChatCard`.
6. Conversa: `PetHeader`, `ChatThread` e `Composer`, com mensagens falsas para validar o visual.
7. Migrar `LoginForm` e `BrainGraph` e remover o que vier do shadcn.

## Perguntas fechadas

| Pergunta | Resposta |
|---|---|
| Vários pets ao mesmo tempo? | Sim, vários pets por projeto. |
| O pet é agente de verdade? | Sim: fala com Claude Code, Codex, Gemini e outras. |
| Os pets conversam entre si? | Sim. |
| Como o cérebro se conecta? | Todos usam o cérebro SQL; os pets de um projeto compartilham as notas dele. |
| WhatsApp ou Apple? | Estrutura de mensagem como a do WhatsApp; estética segue os padrões da Apple. |
| Várias janelas? | Não por enquanto, só os agentes. |
| Decisões de detalhe (horário no card, pesquisa em texto completo, Markdown, streaming, colar e arrastar anexos, menu da conta, microfone) | Fechadas nas seções acima. São propostas minhas a partir das referências e dá para rever. |

## O que fica para o planejamento técnico, sem bloquear a interface

Estas questões surgiram ao fechar as anteriores e pedem um documento próprio antes de implementar os pets de verdade:

- **Como o Horlux conversa com cada IA:** abrir o Claude Code, o Codex e o Gemini como processos, ler a saída em streaming e enviar o que o usuário escreve. Cada um tem uma interface diferente, e esta é a parte mais pesada do projeto.
- **Como um pet fala com outro:** por uma ferramenta própria (por exemplo, via o MCP do Horlux) ou pelo próprio app, que repassa a mensagem. Precisa de regras para evitar conversas em laço entre pets.
- **Permissões e segurança:** o que cada pet pode fazer na máquina, e quem aprova ações perigosas.
- **Onde ficam as conversas:** no mesmo SQLite do cérebro ou em outro banco.
- **Qual pet escreveu cada nota** do cérebro (novo campo).
