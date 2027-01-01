# 04 · Referência: regras de design da Apple

Conversa de 2026-11-08. O Pedro trouxe uma análise do design do site da Apple (texto colado de uma ferramenta de análise de design, não um documento oficial da Apple) para ser a referência do visual do Horlux.

**Decisão do Pedro:** usar as **regras**. **As cores ficam de fora**: a seção de cores da análise foi apagada deste arquivo de propósito e não entra no projeto. O Horlux continua com a paleta própria (tema escuro, materiais translúcidos, e a cor de cada pet). Se a intenção era outra, é só dizer e eu reincluo as cores.

Esta é uma versão **organizada em português** do que foi colado: mantive os números e as regras, e tirei o que é só cor, o que é de marketing (fotografia de produto, loja, rodapé) e a repetição. A origem é uma análise de terceiros do site da Apple, usada como inspiração de princípios, sem copiar marca, imagens ou textos.

## Ideia central

- **A interface some para o conteúdo aparecer.** Sem decoração: sem gradientes, sem molduras, sem sombra em botões, cartões ou texto.
- **Densidade baixa**, muito respiro. O espaço vazio é o pedestal do conteúdo.
- **Um único acento interativo.** Toda ação clicável tem o mesmo tom. Não existe segunda cor de destaque.
- **A profundidade vem da troca de superfície** (claro e escuro) e do **desfoque de fundo** em barras flutuantes, não de sombras.
- **Uma só sombra no sistema inteiro**, e só para a imagem do produto apoiada numa superfície: `rgba(0,0,0,0.22) 3px 5px 30px 0`.

## Tipografia

Fontes: **SF Pro Display** (títulos, acima de cerca de 19px) e **SF Pro Text** (corpo e interface, abaixo de 20px), com `system-ui, -apple-system` como reserva. Fora das plataformas da Apple, a substituta indicada é a **Inter**, com `font-feature-settings: "ss03"`, tracking `-0.01em` nos tamanhos de título e line-height do corpo reduzido em 0,03 (de 1,47 para 1,44).

| Papel | Tamanho | Peso | Line-height | Tracking |
|---|---|---|---|---|
| Hero | 56px | 600 | 1,07 | -0,28px |
| Título grande | 40px | 600 | 1,10 | 0 |
| Título médio | 34px | 600 | 1,47 | -0,374px |
| Destaque (lead) | 28px | 400 | 1,14 | +0,196px |
| Destaque leve | 24px | 300 | 1,5 | 0 |
| Tagline | 21px | 600 | 1,19 | +0,231px |
| Corpo forte | 17px | 600 | 1,24 | -0,374px |
| **Corpo** | **17px** | **400** | **1,47** | **-0,374px** |
| Legenda | 14px | 400 | 1,43 | -0,224px |
| Legenda forte | 14px | 600 | 1,29 | -0,224px |
| Botão utilitário | 14px | 400 | 1,29 | -0,224px |
| Letra miúda / navegação | 12px | 400 | 1,0 | -0,12px |
| Texto legal | 10px | 400 | 1,3 | -0,08px |

Princípios:
- **Tracking negativo** em tudo de 17px para cima (de -0,12 a -0,374px). Nunca em 12px ou menos.
- **Corpo em 17px**, não 16px: ritmo de leitura, não de varredura.
- **Pesos: só 300, 400, 600 (e 700 raramente).** **O 500 não existe.** Peso 300 é raro e reservado para textos grandes e arejados.
- **Títulos em 600**, não 700.
- **Line-height depende do contexto:** títulos 1,07 a 1,19; corpo 1,47; listas de links densas 2,41. Não apertar o corpo abaixo de 1,47.

## Espaçamento e layout

- **Unidade base de 8px.** Tokens: 4 · 8 · 12 · 17 · 24 · 32 · 48 · 80 (seção).
- Padding de cartão: 24px. Padding de botão: 8 a 11px na vertical e 15 a 22px na horizontal.
- Cartões de utilidade em grade, com 20 a 24px de espaço entre eles.
- Largura máxima de conteúdo: cerca de 980px para texto e 1440px para grades.
- **Pontos de quebra:** 1440, 1068, 833, 734, 640 e 480px. Em telas estreitas a grade cai de 5 para 4, 3, 2 e 1 coluna, e o título do hero cai de 56 para 40, 34 e 28px.
- **Alvo de toque mínimo de 44 × 44px** (botão circular exatamente 44px). Links de navegação de desktop podem ser menores.

## Raios de borda

| Token | Valor | Uso |
|---|---|---|
| none | 0 | Seções de página inteira |
| xs | 5px | Chips sutis (raro) |
| sm | 8px | Botões utilitários escuros, imagem interna de cartão |
| md | 11px | Botão "pérola" (cápsula clara) |
| lg | 18px | Cartões de utilidade |
| **pill** | **9999px** | **Botão de ação principal, chips de opção, campo de pesquisa, botão de enviar** |
| full | 9999px ou 50% | Botões circulares sobre fotos |

Regra: **não misturar gramáticas de raio.** Compacto é 8px, cartão é 18px, ação é pílula, e nada no meio (exceto o 11px raro).

## Elevação e profundidade

| Nível | Tratamento | Uso |
|---|---|---|
| Plano | sem sombra e sem borda | Barras, seções, corpo |
| Linha fina | borda de 1px `rgba(0,0,0,0.08)` | Cartões e o separador de barras |
| Desfoque de fundo | `backdrop-filter` sobre cor a 80% | Barras que flutuam sobre o conteúdo |
| Sombra de produto | `rgba(0,0,0,0.22) 3px 5px 30px 0` | Só imagem de produto |

Valor típico para o desfoque de barras flutuantes: `saturate(180%) blur(20px)`. A troca de superfície substitui o divisor e a sombra.

## Componentes (sem as cores)

- **Navegação global:** barra fina de **44px**, texto de 12px, itens a cerca de 20px de distância; colapsa em menu hambúrguer em 833px ou menos.
- **Sub-navegação "fosca":** **52px**, colada logo abaixo, com desfoque de fundo; nome da categoria à esquerda (tagline de 21px) e, à direita, links de 14px e a ação principal.
- **Botão principal:** pílula, texto de 17px, padding **11px × 22px**. **Pressionado: `transform: scale(0.95)`** (a micro-interação de todo o sistema). Foco: contorno de 2px.
- **Botão secundário (pílula fantasma):** mesma forma, só com borda de 1px na cor de ação.
- **Botão utilitário escuro:** raio 8px, texto de 14px, padding 8px × 15px.
- **Botão cápsula clara:** raio 11px, texto de 14px, padding 8px × 14px.
- **Botão de loja grande:** pílula, texto de 18px peso 300, padding 14px × 28px. Uso raro.
- **Botão circular sobre foto:** 44 × 44px, cinza translúcido a cerca de 64% de opacidade.
- **Link de texto:** cor de ação, com variante mais clara sobre fundo escuro.
- **Campo de pesquisa:** pílula, altura **44px**, texto de 17px, padding 12px × 20px, borda de 1px `rgba(0,0,0,0.08)`, ícone de lupa de 14px.
- **Chip de opção:** pílula, 12px × 16px, texto de 14px; selecionado ganha borda de 2px na cor de foco.
- **Barra flutuante inferior:** 64px, padding 12px × 32px, desfoque de fundo, total à esquerda e ação principal à direita.
- **Cartão de utilidade:** raio 18px, borda de 1px, padding 24px, sem sombra, título em 17px peso 600.
- **Seções de página:** altura de cerca de uma tela, padding vertical de 80px (48px em celular), sem espaço entre elas. **A mudança de cor entre claro e escuro é o divisor.**

## O que fazer e o que evitar

**Fazer:**
- Usar o acento único em todo elemento interativo.
- Títulos com tracking negativo; corpo em 17px com line-height de 1,47.
- Pílula para tudo que for "ação"; pressionar com `scale(0.95)`.
- Alternar superfícies para criar ritmo antes de acrescentar qualquer moldura.
- Usar desfoque de fundo só onde algo flutua sobre o conteúdo.

**Evitar:**
- Segundo acento de cor.
- Sombra em cartão, botão ou texto.
- Gradiente decorativo.
- Peso 500 em qualquer lugar.
- Cantos arredondados em seções de página inteira.
- Apertar o line-height do corpo abaixo de 1,47.
- Misturar raios (ver tabela).

## Como isso se aplica ao Horlux

A análise é de um **site de marketing** (vitrine de produto), e o Horlux é um **app de conversa**. Então parte das regras serve direto e parte não faz sentido aqui.

**Já bate com o que construímos na barra lateral:**
- Botões pressionados com `active:scale-95` (o `IconButton`).
- Campo de pesquisa em pílula e botões circulares.
- Linha fina de 1px como separador, em vez de sombra.
- Material translúcido com desfoque de fundo na barra lateral.
- Um acento azul para foco e não lido.

**Conflitava e foi corrigido (2026-11-08):**
- Sombra do menu da conta: removida, ficou linha fina e desfoque.
- Peso 500 nas iniciais do `Avatar`: trocado por 600.
- Desfoque: agora `saturate(180%) blur(20px)` (utilitário `material-translucido`).
- Tracking negativo: -0,224px nos 14px, -0,12px nos 12px, -0,374px nos 17px.
- Fonte Inter empacotada com o app (`@fontsource-variable/inter`, licença OFL), como reserva da SF Pro fora da Apple, com `ss03` ligado.

**Não se aplica ao app de conversa:**
- Fotografia de produto, a sombra do produto, as seções de largura total que alternam claro e escuro, a loja, o configurador e o rodapé.

**Decisões tomadas pelo Pedro:**
1. **Tamanho do texto:** 17px nas mensagens, 14px na lista e nos controles, 12px nas informações secundárias.
2. **Um acento só, com exceção de propósito:** o balão do usuário, o botão de enviar e o Dot usam a cor do pet. O resto (foco, não lido, links, seleção) segue com o azul único.
3. **Alvos de toque:** 32px nos botões é suficiente para o desktop. Subir para 44px só se houver versão de celular.

## Lacunas da própria análise
- Estados de validação e erro de formulário não foram analisados.
- Não há versão escura dos cartões de utilidade; o sistema documentado é a variante clara.
- O raio exato do desfoque de fundo não é um token oficial; `blur(20px)` é só um valor típico.
