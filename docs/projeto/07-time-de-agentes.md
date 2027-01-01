# Time de agentes

Feito em 2026-12-23. Um contato só na conversa, com três carinhas no espaço de uma (a de quem trabalha sempre aparece). A ideia veio de um time de agentes que o Pedro já usava no Claude Code, trocando o Claude pelo app no papel de quem decide o próximo passo.

## Um agente ou time (2026-12-24)

Embaixo da caixa de mensagem de um time, a pessoa escolhe quem trabalha. **Um agente** é o padrão. A escolha fica no PC, por contato (`pets/modo.ts`).

- **Um agente** (`agentes/solo.rs`, `modelos/time-solo.md`): a entrega inteira numa conversa só, no modelo padrão da pessoa. Os papéis de produto e arquitetura são skills (`skills/catalogo/papel-*.md`), que ele abre se precisar.
- **Plano:** o documento `plano`, um por projeto. Não espera aprovação. Com a conversa em 120 mil tokens (`CONVERSA_MAX`), ele grava o plano e o app abre outra a partir dele.
- **Prova:** ele termina com `PROVA: comando`. O app só repete comando que viu rodar, e devolve o erro até 3 vezes. Se só mudou documento, não há prova.
- **QA:** só em mudança de risco, pelo que ele declara (`RISCO:`) ou pelo caminho do arquivo (login, pagamento, migração...). Reprovou: volta para a mesma conversa, até 2 vezes.
- **Trocar de modo** começa outra conversa: o prompt e as ferramentas são outros. O botão "Passar para o Analista" sempre usa o time.
- **Não tem, e o time tem:** desfazer uma entrega, bloqueio automático de regra não aprovada (aqui é só instrução) e pesquisa de mercado com provas.

Uma execução de cada, mesmo pedido e mesmo commit do `acena`:

| | Custo | Tokens no total | Escreveu | Documentos |
|---|---|---|---|---|
| Time (Opus e Sonnet) | US$ 2,23 | 1,51 mi | 41 mil | 2 arquivos, 21,8 KB, mais 2 pareceres |
| Um agente (Opus) | US$ 1,85 | 0,90 mi | 24 mil | 3 arquivos, 16,3 KB |

Com os mesmos tokens, em Sonnet custaria cerca de US$ 0,92 (conta, não medição). A primeira conversa chegou a 120 mil tokens só lendo: ler demais ainda é o maior gasto.

## Quem é quem

| Membro | Faz | Modelo | Escreve arquivo? |
|---|---|---|---|
| Maestro | conversa, planeja e divide | o padrão da pessoa | não |
| Analista | transforma o que o cliente disse em regras numeradas e perguntas | Sonnet | não |
| Leitor | lê no lugar dos outros: acha onde mexer, responde sobre o código, busca na web, extrai trechos de páginas e separa texto longo em fatos | Haiku | não |
| PO | escopo, histórias e critérios | Sonnet | não |
| TL | arquitetura, contratos e divisão técnica | o padrão da pessoa | não |
| Mercado | veredito (Construir, Testar antes, Não construir) com provas conferidas | Sonnet | não |
| Designer | pesquisa referências, traz opções, guarda fichas e avalia prints | Sonnet | não |
| Dados | responde com SQL de leitura | Sonnet | não |
| Back, Front | código da sua camada | Sonnet | sim |
| QA | confere rodando, aprova ou devolve | Sonnet | não |

Quem não é chamado não gasta token. Time criado com três membros ganha os outros ao ser lido (`completar`).

- **Veredito em campos** (`--json-schema`): APROVADO, REPROVADO, DUVIDA ou BLOQUEADO. "Aprovado com ressalvas" não existe.
- **QA aprovou sem rodar nada, ou com teste ou build falhando:** o app cobra uma vez; se ele insistir, a pessoa decide. Uma falha antiga do projeto cai aqui.
- **QA de tarefa antiga:** `reviews`, no `team_plan`, liga o QA a tarefas prontas de outro plano. Se ele reprova sem nenhuma tarefa de dev ligada, a dele fica parada e o Maestro planeja a correção.
- **QA reprovou:** o app reabre a tarefa citada na mesma sessão do dev e depois o QA confere de novo. Na terceira reprovação a tarefa fica bloqueada e o Maestro avisa a pessoa.
- **Dados:** usa `DADOS_DATABASE_URL`, do ambiente em que o Horlux foi aberto. Cada comando pede permissão, mesmo no automático, e o Postgres abre em modo leitura (`PGOPTIONS`). Isso não substitui um usuário só de leitura no banco.
- **Parecer** de PO, TL, Mercado, Dados e QA: até 1.900 caracteres, na conversa e na tarefa.

## Perguntas ao Leitor (2026-12-30)

Todos os que leem o projeto, menos o Dados, perguntam "como funciona X?" (`code_ask`) e o Leitor lê o código no lugar deles (`agentes/leitura.rs`, `modelos/time-leitura.md`). O que ele abre não entra na conversa cara. A ideia veio do [artigo do Spotify](https://engineering.atspotify.com/2026/9/portal-by-spotify-cut-my-claude-code-token-usage-by-90).

- **Um membro, cinco trabalhos.** O Leitor juntou o antigo Pesquisador. Cada trabalho tem permissão própria: o do cliente (`leitor`) não vê o projeto; o mapa (`contexto`) lê código e documentos; a pergunta (`leitura`) lê só código, porque quem pergunta pode não ter acesso aos documentos; as buscas (`buscas`) só têm o WebSearch, e as páginas (`paginas`) não têm ferramenta nenhuma.
- **Caminho:** `horlux mcp` → porta local da aprovação → a rodada em curso. Gasto e botão de parar são os da mesma mensagem.
- **O app confere:** procura cada trecho no arquivo, acha a linha, apaga o que não existe e copia o código em volta. Ele confere o trecho, não a explicação.
- **Trava** (`horlux porteiro`, um hook do Claude Code, em `agentes/porteiro.rs`): Maestro, PO, TL, QA, Designer, Mercado e o Analista no terminal dele não abrem inteiro um arquivo de código com mais de 150 linhas; trechos de até 80 linhas passam. Back, Front e Um agente têm a mesma trava, com trechos de até 100 (`horlux porteiro edita`). Antes dela, 59% do que o Front abriu com `Read` e 42% do que o Um agente abriu eram arquivos que eles nem editaram. Só com a instrução, o TL perguntava e depois relia tudo.
- **Onde mexer:** quem acha o ponto é o Leitor. Back, Front e Um agente não abrem arquivo grande, nem em trecho, antes da primeira pergunta da conversa; depois abrem só o trecho apontado. Se o Leitor falhar, a trava solta.
- **Trechos somam:** de um mesmo arquivo grande, por mensagem, até 240 linhas para quem planeja, 400 para o QA e 800 para quem edita. A conta fica em `~/.horlux/porteiro/`.
- **O Leitor também tem teto:** 15 arquivos e 25 buscas por pergunta, trechos de até 400 linhas e 1.200 por arquivo.
- **Linha repetida:** se o trecho aparece mais de uma vez no arquivo, vale o mais perto da linha que o Leitor disse, e a resposta avisa.
- **Trava no Grep** (os mesmos): recusa padrão que casa com tudo (`.`) e mais de 20 linhas em volta de cada achado.
- **Trava no terminal** (Back, Front, Um agente e QA): `cat`, `head`, `tail` e `sed -n` que despejam mais de 200 linhas no total são recusados. `git show main:arquivo`, `grep` que casa com tudo e `| cat` também contam. Com filtro de verdade (`| grep nome`), com `>` ou com algo que só o shell resolve, passa. O texto deles já dizia "não com cat"; mesmo assim, no `acena`, ler arquivo pelo terminal era 57% do que entrou no contexto do Back e do Um agente e 33% no do Front (de 1 a 3 conversas de cada). O que escapa: `awk` e script. **O efeito ainda não foi medido.**
- **Sem mapa para Maestro, PO e TL.** Com ele, o TL abria os arquivos apontados e nunca perguntava.
- **QA:** o que a tarefa mudou, ele mesmo confere; a resposta do Leitor é pista, não prova.
- **Analista no time não pergunta:** ele lê o texto do cliente e não vê o projeto.
- **Limites:** sessão nova a cada pergunta, US$ 0,05 e 3 minutos cada, 8 por rodada. Falhou: quem perguntou procura sozinho.
- **Repetida:** a mesma pergunta, com as mesmas palavras, volta sem gastar até um arquivo citado mudar ou o app fechar.

Custo total em US$, com o Leitor incluído, no `acena`. Duas execuções de cada; "antes" é o mapa sem perguntas:

| Pedido | Antes | Com perguntas | Tempo antes | Tempo depois |
|---|---|---|---|---|
| TL (Opus) explica a busca e os riscos | 0,569 e 0,587 | 0,322 e 0,237 | 80 e 81 s | 158 e 134 s |
| PO (Sonnet) define o mínimo de uma ideia | 0,155 e 0,111 | 0,090 e 0,097 | 41 e 46 s | 46 e 52 s |

Metade do custo no TL e uns 30% a menos no PO, mas o TL demora quase o dobro. Nas respostas do TL, os três riscos principais foram os mesmos; a versão sem perguntas achou algumas falhas menores a mais. São poucas execuções, sem nota de qualidade. `TIME_SEM_LEITOR=1` volta ao jeito anterior nos testes de `time_real.rs`.

### Buscas e páginas para o Mercado e o Designer (2026-12-30)

O Mercado escreve as buscas, escolhe a fonte e julga; o Leitor busca (`web_find`, `modelos/time-buscas.md`) e lê (`web_read`, `modelos/time-paginas.md`).

- **Buscas:** até 6 por vez. Voltam até 5 links de cada, com uma linha, e as palavras do setor. O app apaga link que não veio na busca. Era o maior peso: `WebSearch` foi 56% do que entrou no contexto do Mercado, e abrir páginas, 11%.

- **Como funciona:** o Mercado manda até 8 links e o que procurar. O app baixa as páginas (só site público, como nas provas), manda ao Leitor as partes que têm as palavras procuradas e confere cada trecho na página em que ele diz estar.
- **Página grande:** vão até 24 mil caracteres, com o começo e os pedaços que mais têm as palavras. O corte é marcado com `[...]`.
- **Trava:** o app recusa o `WebSearch` e o `WebFetch` dos dois, menos quando o Leitor não conseguiu buscar ou ler aquilo.
- **Permissão:** um cartão por lote, com todos os links. O `evidence_save` continua abrindo a página de novo e pedindo o dele.
- **Ainda não foi testado com o Claude de verdade nem medido.** O ganho tende a ser menor que no código, porque o `WebFetch` já costuma resumir com um modelo pequeno.

## Mapa do Leitor (2026-12-24)

A porta de entrada (`agentes/contexto.rs`, `modelos/time-contexto.md`). Antes de um agente caro começar uma conversa, ele procura no projeto e põe no pedido um mapa com até 10 pontos (`PONTOS_MAX`).

- **Quando entra:** só em conversa nova, no modo Um agente e nas tarefas e nos terminais de Back e Front. Pedido com menos de 3 palavras pula. Agente fora de time não usa.
- **Limites:** só leitura e até US$ 0,05 por mapa. O app tira do mapa os caminhos que não existem.
- **É atalho, não trava:** se falhar ou não achar nada, o trabalho segue sem mapa.
- **Espera:** 18 a 36 segundos antes de o agente principal começar.
- **Gasto:** aparece nas métricas como `<time>--leitor`. O que foi gravado como `--contexto` conta junto.

Custo total em US$, já com o mapa, no `acena`, com um agente em Opus. Duas execuções de cada:

| Pedido | Sem mapa | Com mapa |
|---|---|---|
| Mudança pequena de código | 0,254 e 0,271 | 0,176 e 0,179 |
| Pergunta ampla | 0,357 e 0,591 | 0,337 e 0,393 |

No código, cerca de 32% a menos. Na pergunta os valores se cruzam: não é conclusivo. A qualidade das respostas não foi comparada, e o modo Time não foi medido sem mapa. Com 17 pontos no mapa, o agente caro abria quase tudo e gastava mais: por isso o teto. Para comparar de novo, `TIME_SEM_MAPA=1` desliga o mapa nos testes de `time_real.rs`.

**PCs na 0.1.18** continuam mostrando o Pesquisador separado, até atualizar. O time funciona nos dois.

## Como funciona

1. A pessoa fala com o time. Quem responde é o Maestro, que só lê o projeto.
2. Se houver trabalho, ele chama `team_plan` (MCP) uma vez, com todas as tarefas: camada (`area`), critérios, comando de prova, dependências e se é crítica.
3. O app (`agentes/time.rs`) pega a próxima tarefa livre e abre uma sessão nova com o Back ou o Front. Isto não gasta token.
4. O app viu o agente rodar o comando de prova, espera ele terminar e **roda de novo por conta própria** (`agentes/prova.rs`). Passou: tarefa pronta. Sem comando, sem contagem de testes legível ou só build: o QA confere ou, sem QA, a pessoa, mesmo no modo automático. Não passou: volta à mesma sessão, até 3 vezes, com a saída do erro.
5. A resposta final de quem fez vira o recado para a tarefa seguinte.
6. Acabou a fila, o Maestro recebe só o resumo. Se algo parou, ele pode replanejar, até 4 rodadas por mensagem.

Tarefa crítica (login, pagamento, dado pessoal, migração destrutiva, concorrência) pede autorização antes de começar e usa o modelo padrão da pessoa em vez do Sonnet.

### O que o app confere na prova

- Só repete um comando que o agente já rodou naquela tarefa, porque a permissão da pessoa valeu para ele. De outros pedaços da linha, só aproveita `cd pasta &&`.
- Limite de 10 minutos. Se não der para rodar (programa não encontrado, tempo), a tarefa não fecha sozinha: vai para o QA ou para a pessoa.
- **Teste que já existia e mudou ou sumiu:** a tarefa também não fecha sozinha, e o aviso vai no recado. Precisa de git. Não enxerga teste escrito dentro do arquivo do código (comum em Rust), nem mudança feita antes de uma interrupção.

## Pesquisa de mercado

A IA procura; o app confere (`brain/pesquisa.rs`). O roteiro é a skill `mercado-pesquisa`: traduzir a ideia, descobrir as palavras do setor e pesquisar por seis ângulos (concorrente, cliente, dinheiro, tentou, mercado e contra).

- **Caderno de provas (`evidence_save`).** O app abre cada página e procura o trecho. Achou: "conferido". O site barrou ou precisa de navegador: "não conferido". O trecho não está lá, ou a página não existe: recusado, com o pedaço mais parecido. Ele confere que o trecho existe, não que a conclusão tirada dele está certa.
- **`doc_write` recusa** documento sem veredito, com ângulo sem prova, com prova que não existe ou com linha de preço, porcentagem, volume ou link sem `[P]` nem "estimativa". "Construir" pede uma prova conferida de que alguém paga. A lista de provas no fim é escrita pelo app.
- **"Procurei e não achei" vale**, com pelo menos duas buscas. O app confia nos termos informados; não confere se foram buscados.
- **A entrega** só fecha se o veredito da resposta for o do documento gravado naquela tarefa. "Pergunta pontual", na descrição da tarefa, dispensa o documento.
- **Permissão:** conferir abre links escolhidos pela IA, então pede permissão, como o WebFetch, num cartão por lote. Só site público: rede local é recusada, também em redirecionamento.
- **Tamanho** (rápida 8 buscas, normal 20, funda 40) é instrução da skill, não trava do app. Os números são ponto de partida e ainda não foram medidos.
- O caderno (`findings`) fica neste PC; o documento sincroniza com as provas que cita.

## Quando algo dá errado

- **Desfazer:** antes e depois de cada tarefa de Back e Front o app fotografa o projeto (`agentes/pontos.rs`), em `refs/horlux/`, sem mexer nos commits, na branch nem no que está preparado para commit. A pessoa pede "desfaz a T3", o Maestro chama `team_undo` e um cartão mostra os arquivos; o Auto não responde esse. Se algum arquivo mudou depois da tarefa, nada é desfeito: a mais nova vem primeiro. Precisa de git. Não volta o que o `.gitignore` ignora, commit feito, banco de dados nem pacote instalado. O que a pessoa editar **enquanto** a tarefa roda entra na foto. As fotos duram 30 dias e guardam também arquivo não ignorado e ainda sem commit; um `git push --mirror` as enviaria.
- **O QA vê só o que a tarefa mudou:** recebe o `git diff` entre as duas fotos, com arquivo novo incluído.
- **Pedido novo pausa a sobra do anterior.** Tarefa que ficou na fila vira parada, com o motivo; o Maestro é avisado e a traz de volta em `retry`. `team_plan` vazio só retoma a fila.
- **Conexão ou serviço falhou, ou 30 minutos sem sinal:** tenta de novo na mesma sessão, até 2 vezes (15 e 60 segundos). Limite do plano do Claude não entra: o time para, e "continua" retoma.
- **O Maestro fica sabendo** do que andou depois da última resposta dele, mesmo que um erro, uma parada ou o app fechado tenham interrompido.
- **Teto de gasto por tarefa e por mensagem** (`GASTO_TAREFA` e `GASTO`, em dólar a preço de tabela): o app para entre uma chamada e outra e pergunta se segue. É um freio, não uma conta: não vê os resumos da conversa.

## Documentos: quem lê o quê

A ideia é a de uma empresa: o desenvolvedor recebe a regra pronta, nunca a reunião. O app recusa a leitura (`pode_ler`, em `brain/documentos.rs`); não depende só do prompt.

| Documento | Dono | Quem lê |
|---|---|---|
| O que o cliente disse (cru) | a pessoa | Analista; o Leitor recebe as páginas do app |
| Regras e requisitos (RN, RF, RNF, FORA) | Analista | Maestro, PO, TL e QA; Back e Front, só as da tarefa |
| Escopo | PO | Maestro, Analista, TL, QA, Mercado, Designer |
| Arquitetura | TL | Maestro, QA; Back e Front, sem a seção um do outro |
| Pesquisa de mercado | Mercado | Maestro, PO |

A esteira: perguntas do Analista → a pessoa cola as respostas em Documentos → regras em rascunho → a pessoa aprova → PO e TL → código → QA regra por regra.

- **O cru não sincroniza.** `raw_notes`, `raw_facts` e `rule_sources` ficam fora de `sincronia::CEREBRO`. A fala do Leitor ao separar também não vai para a conversa (`Canal.mudo`). Regras, perguntas, dúvidas e respostas do Analista sincronizam: ele é instruído a não pôr nelas trecho literal nem dado pessoal, mas o app não confere isso.
- **Trecho conferido pelo app.** Fato ou regra com trecho que não existe no original é recusado. O que o Leitor não usou aparece para o Analista. Regra sem trecho entra como suposição.
- **Aprovação.** `team_plan` recusa tarefa de Back ou Front que cite regra em rascunho. Mudar regra aprovada cria uma versão nova em rascunho; antes de o código seguir, aparece um cartão com o antes e o depois.
- **Leitor só em texto acima de 40 mil caracteres** (`CRU_CURTO`). Num texto de 10 mil, abrir o Leitor custou mais do que o Analista ler direto.
- **Limite:** um agente com terminal pode tentar abrir o arquivo do banco. Com o Auto desligado, esse comando pede permissão; com ele ligado, não.

### Dúvidas

O agente responde `DÚVIDA:` com todas as perguntas. O app guarda a sessão dele e leva o texto, sem mudar nada, ao Leitor, com os documentos que aquele papel já podia ler. A resposta só vale se citar uma regra ou um trecho que existe neles. Senão, vai ao Analista, que lê o cru e corrige a regra. Se o cliente não disse, a parte dele vira pergunta em Documentos, pronta para mandar, e a tarefa para; o que o Analista já respondeu volta com ela. São até 2 dúvidas por tarefa; na terceira, vai para a pessoa. `BLOQUEADO:` continua sendo o que é técnico, e volta para o Maestro.

## O que segura o gasto

- Um agente por vez, e sessão nova a cada tarefa.
- `--tools` só com o que o papel usa: sem subagentes. `--strict-mcp-config`: sem os servidores MCP da pessoa.
- Recado de até 1.200 caracteres. Janela de 200 mil tokens (`CLAUDE_CODE_AUTO_COMPACT_WINDOW`), resumida perto de 167 mil; no Haiku, 100 mil, porque acima disso ele custa 5 vezes mais. Resumir cedo sai caro: grava o cache de novo, a 40 vezes o preço de reler.
- Trava imposta pelo Claude Code, não pelo prompt: leitura em páginas de 8 mil tokens. O agente ainda pode pedir o arquivo inteiro de propósito (`allow_large`); aí quem segura é o freio.
- Freio em dólar, a preço de tabela: pergunta à pessoa a cada US$ 0,60 numa tarefa (US$ 1,20 no modelo padrão) e a cada US$ 3,00 numa mensagem.
- Só as skills do papel e do projeto: as do Claude Code e da conta claude.ai somavam uns 6 mil tokens por partida.
- Os tokens de cada tentativa ficam em `tasks` (`tokens_*`), também para os agentes comuns.

## Medição (uma execução, projeto de 3 arquivos, 2026-12-23)

Mesmo pedido: campo e botão para criar tarefa, com a API recusando título vazio.

| | Cache gravado | Cache lido | Saída | Tempo |
|---|---|---|---|---|
| Time (Maestro Opus, Back e Front Sonnet) | 38,6k | 160,8k | 7,4k | 67 s |
| Um agente só (Opus) | 19,6k | 157,4k | 4,8k | 38 s |

Em pedido pequeno o time gasta mais. A vantagem esperada é em trabalho longo, onde a conversa única cresce, e **ainda não foi medida**.

## Onde fica

- Banco: migração v14 (`agents.team`, `work_items.area` e `critical`, `tasks.tokens_*`), em `brain/time.rs`.
- Documentos: migração v15 em `brain/documentos.rs`; tela em `ui/documents-view.tsx` e `pets/documentos.ts`.
- Papéis: `brain/modelos/time-*.md`; os de apoio têm o texto em `APOIO`, em `agentes/time.rs`.
- Interface: `src/ui/rosto.tsx` (as três carinhas). O evento `pet:evento` traz `autor`, o membro que fala.
- Teste com o Claude de verdade: `agentes/time_real.rs` (ignorado por padrão, gasta tokens).

## Terminais

Botão "Terminais" no topo da conversa do time (antes, "Ao vivo"). Serve para duas coisas: ver o time trabalhar e **falar direto com uma função**.

### Falar direto com uma função

Com o terminal de um membro aberto, a caixa de escrita manda para ele, sem Maestro no meio (`agentes/terminal.rs`, `modelos/terminal*.md`). Só o Maestro (é a conversa do time) fica de fora.

- **O que já vem pronto:** as skills, o modelo e o texto que a pessoa escreveu para aquele membro. O texto base é outro: aqui quem pede e quem lê é a pessoa, então ele pergunta direto a ela.
- **Ferramentas:** as do time, com duas diferenças. O Analista entrevista, lê o projeto e grava o `plano` (não vê o texto cru do cliente). O Leitor lê o projeto. Só Back e Front editam arquivos.
- **Entrevista do Analista:** é a skill `grilling` (a que a `grill-me` chama), de Matt Pocock, copiada sem mudanças em `modelos/grilling/` do commit `688f28b` de `mattpocock/skills`. O que é nosso fica em volta, em `terminal-analista.md`. Para atualizar, troque o `SKILL.md`.
- **Conversa própria:** mensagens, sessão, gasto e botão de parar ficam no id do membro (`time--front`). Dois terminais podem trabalhar juntos no mesmo projeto, na mesma pasta: o texto avisa cada um, mas não há trava.
- **Passar trabalho:** por dois documentos, que valem sem aprovação. O `plano` (Analista) chega ao Designer, ao Back e ao Front. O `visual` (Designer) chega ao Front. Eles vão no começo da conversa e quando a mensagem fala neles.
- **Memória:** ao terminar, cada terminal deixa um relatório com ponteiros (veja abaixo).
- **Skills de design:** o Designer decide (planejar, crítica, auditoria, layout, cores, tipografia e referências) e o Front constrói com as da área dele, menos a de planejar.
- **Não tem:** desfazer, repetição da prova pelo app e troca automática de conversa quando ela fica grande (vale a compactação do Claude Code).

### Relatório de cada terminal

Para um terminal não reler o que outro já sabe (`brain/entregas.rs`, ferramenta `report_save`).

- **O que é:** uma memória comum, de escopo `entrega`: pedido, resultado e se funcionou, decisões, o que falta e até 8 ponteiros. Entra na busca, na tela do Cérebro e na sincronização. Não criou tabela.
- **Ponteiro:** arquivo, símbolo e o hash de blob do Git. A linha, o estado (`igual`, `mudou`, `sumiu`) e o link do GitHub saem na leitura. O link só existe quando aquela versão já foi enviada.
- **O app confere:** recusa ponteiro que não existe, e junta os arquivos editados que faltaram e o último resultado de cada teste que viu rodar. "Funcionou" é a palavra do agente; "O app viu passar" é prova.
- **Sem relatório:** se ele mudou arquivo e não gravou, o app grava a resposta final e os arquivos. Não gasta modelo.
- **Quem recebe:** conversa nova, em qualquer terminal, no Maestro e no Um agente: até 4 parecidos com o pedido e os 2 últimos. Conversa em andamento, só nos terminais: até 3 que outros entregaram desde a última resposta.
- **Quem não grava:** o Maestro, as tarefas do time e o Um agente.
- Mudança de arquivo não põe relatório na fila de revisão: o próprio ponteiro avisa.

### Contrato das rotas (2026-12-26)

O que o Back entrega ao Front no lugar do código dele (`brain/contrato.rs`): método e caminho, quem pode chamar, o que faz em uma frase, o que recebe, o JSON de retorno e os erros.

- **Terminal:** vai em `routes`, no `report_save`. O app recusa relatório do Back sem esse campo; lista vazia diz que nenhuma rota mudou. Com `replaces`, só as rotas novas trocam as antigas.
- **Time:** o Back termina a resposta com `CONTRATO:`. Se editou arquivo de rota e não mandou, ou mandou incompleto, o app cobra uma vez por tarefa, na mesma sessão. Faltou de novo: a tarefa segue, com aviso.
- **O Front recebe o contrato inteiro**, sem os ponteiros para o código do Back, e é instruído a não abri-lo. Não é trava. Se um arquivo de rota apontado mudou depois, vem um aviso.
- **Tetos:** 20 rotas e 12 mil caracteres. Passou, o app recusa; nunca corta no meio. Numa mensagem, os contratos somam até 12 mil; o que não couber fica para o `read`.
- **Terminal que mudou rota e não deixou relatório:** o app só avisa a pessoa, porque cobrar releria a conversa inteira.
- "Arquivo de rota" é palpite pelo nome e pelas marcas dos frameworks comuns (`define_rota`).
- O app confere a forma, não se o JSON é o que a rota devolve de verdade. A economia **ainda não foi medida**.

### Ferramentas prontas

O que deu certo e serve de novo (`brain/ferramentas.rs`, ferramenta `tool_save`).

- **O que é:** uma memória de escopo `ferramenta`, de três tipos: **script** (código e como rodar), **receita** (como pesquisar num site, por exemplo) e **componente** (ponteiros para o código do projeto). Vale no projeto ou, com `everywhere`, em todos (projeto `ferramentas`).
- **Quem grava:** os terminais e o Um agente. O mesmo nome troca a versão anterior.
- **Quem recebe:** conversa nova, até 4 com a ver com o pedido e as 2 que mais deram certo. No meio da conversa, só as que têm duas palavras em comum com o pedido. Só nome e quando usar; o resto sai com `read`. Papel sem Bash não recebe script.
- **O app conta:** vê o script rodar e anota se deu certo ou se quebrou. Terminar com código 1 sem quebrar ("achei problema") não conta. Receita e componente dependem do `feedback` do agente. Com 3 falhas a mais que acertos, sai da lista.
- **Script:** o agente diz qual arquivo rodou e o app copia, só do projeto ou da pasta temporária.
- **Segurança:** o script só vira arquivo quando alguém abre (`ferramentas/`, ao lado do banco). Rodar passa pela aprovação, que mostra o código; no modo automático, como todo comando, roda sem perguntar. Chave de formato conhecido é recusada.
- **Esquecer:** no Cérebro, abrindo a nota da ferramenta.

### Quadro

 Cada membro é um bloco ligado ao Maestro por um cabo; a luz corre para quem recebeu a tarefa e volta quando ele termina. Clicar no bloco abre o terminal dele, com abas para os outros. As linhas juntam o que ele fez no time e a conversa direta.

- `ui/team-board.tsx` (quadro), `ui/team-cables.tsx` e `lib/cabo.ts` (cabos em canvas, parados quando ninguém trabalha), `ui/member-terminal.tsx`.
- `pets/time.ts` monta estado, tarefa e linhas a partir das mensagens. Ele lê os avisos de `agentes/time.rs` ("Passou a T1 para Back: ..."): mudou o texto lá, mude aqui.
- O evento `saida` traz a saída dos comandos e as linhas trocadas (até 6 mil caracteres). Fica só na memória: ao reabrir o app, sobram as ações e as falas.

### Cérebro do agente

Botão "Cérebro" no topo do terminal, ao lado do estado. No lugar da saída aparece o que aquele membro carrega, como pasta de arquivos: papel, texto do time, ferramentas, skills, as memórias que ele escreveu e os documentos que pode ler.

- `agentes/cerebro.rs` monta a lista com as mesmas funções que o motor usa (`prompt_do_papel`, `pecas_do_papel`), `ui/agent-brain.tsx` mostra e `pets/cerebro.ts` guarda o que ainda não foi salvo (até fechar o app).
- Editar e salvar (Ctrl S) pedem confirmação, com o alcance da mudança: `papel.md` é só daquele membro, `time.md` é do time, a skill é de todos os agentes do PC e a memória aparece na busca dos outros. Ferramentas e documentos são só leitura.
- O papel trocado fica em `agents.team` (`Membro.prompt`) e sincroniza. Enquanto estiver trocado, ele **não recebe** as melhorias que o app fizer no texto original; "Trazer o original" volta a acompanhar.
- Se o arquivo mudou enquanto a pessoa editava, o app recusa gravar por cima.

## Métricas

Tela "Métricas" no menu: gasto, entregas, qualidade, comparação entre agentes, nota de cada tarefa e memória do cérebro. Nenhum modelo opina: tudo sai do que o app observou.

- `brain/metricas.rs` (contas, notas, diagnóstico e a migração v16), `pets/metricas.ts` e `ui/metrics-view.tsx`.
- A v16 grava o modelo e o erro de cada execução (`tasks.model`, `error`), quantas vezes o QA devolveu a tarefa e a opinião da pessoa (`work_items.reproved`, `rating`). Execução cortada ou parada também guarda os tokens que gastou.
- O dólar é o preço de tabela da API, em `PRECOS`. Modelo novo precisa entrar lá: sem preço, a execução aparece como "sem medição".
- Nota: ruim se parou, foi desfeita, voltou do QA 2 vezes ou a pessoa não gostou; atenção se voltou 1 vez, foi cancelada, teve aviso do app ou custou 3 vezes a mediana do papel. Uma tarefa pausada por pedido novo não conta.
- O diagnóstico só acusa um agente com 3 tarefas encerradas ou 5 execuções.
- **Pedido por pedido** serve de benchmark: junta tudo o que uma mensagem fez rodar (`tasks.request`, v18) e mostra o gasto em quatro partes (entrada, gravar no cache, reler, escrever), as chamadas ao modelo, os resumos, a maior conversa e a parte de cada agente. Marcar dois compara um com o outro. O que não foi medido aparece como traço, não como zero. Execução anterior à v18 entra no pedido pela hora (`COLADO`) ou pelo objetivo.
- As seis medidas principais do pedido (v19, `tasks.activity` e `request_rating`), vistas em `agentes/atividade.rs`:
  - **Gasto total**, **chamadas de ferramentas** e **arquivos lidos** (diferentes, dentro do projeto; entende `cat` encadeado, `cd`, `{a,b}` e `*`).
  - **Aparecem no resultado**: lidos que foram editados ou citados no que os agentes escreveram. É um sinal de "precisava ler", não prova.
  - **Repetições**: o mesmo trecho lido de novo, um arquivo que outra execução do pedido já tinha lido, ou a mesma busca. Se o arquivo mudou no meio, não conta.
  - **Qualidade**: a opinião da pessoa sobre o pedido e, sem ela, o que falhou (tarefa parada, teste falhando, QA). O app não diz que ficou bom sozinho.
  - É contagem mínima: arquivo aberto dentro de laço ou script não aparece.
- "Escreveu" é o que o contador do Claude Code mostra enquanto trabalha. O total soma também a conversa relida a cada chamada, por isso é muito maior.

### Cache de 5 minutos

Quem recebe tarefa roda com `CLAUDE_CODE_PROMPT_CACHE_TTL=5m` (`CACHE_DO_MEMBRO`): gravar custa 1,25 vez a entrada, contra 2 vezes no de 1 hora. O Maestro e o agente sozinho ficam com 1 hora. Se um membro parar mais de 5 minutos (esperando uma permissão, ou retomado depois do QA), a conversa dele é gravada de novo. A economia estimada, de 19 a 23% no pedido de 2026-12-24, **ainda não foi medida**.

## O que falta

- Designer (protótipo) e DevOps (entrega).
- QA abrir a tela de verdade.
- Dois agentes em paralelo, opcional.
- Trocar nome, cor e modelo dos membros pela interface.
- PC com versão antiga do app só volta a receber da nuvem depois de atualizar.

## Skills por área e referências visuais

- **Área da skill:** `todos`, `front` ou `back`, no `horlux.json` dela (ou no `CATALOGO`). Num time, Back e Front levam só as da própria área (`skills::pecas_da_area`), mesmo que a lista do time tenha as duas. As de design são do Front. Agente sozinho não tem área: usa a lista dele.
- **Referências:** cada ref é de um projeto (`ref:<projeto>:<nome>`) ou de todos (`ref:<nome>`), e a busca de um agente não mostra as de outro projeto. O projeto `design`, do Designer, vê todas. A skill `design-referencias` guarda uma ficha por assunto (Dashboard, Login) com espaçamento, cores e tipografia, pela ferramenta `ref_save`. As imagens ficam em `~/.horlux/refs/`. O Front procura a ficha só em tarefa visual e abre a imagem só se ela não responder. No time o Front apenas lê: quem pesquisa e guarda é o Designer do time (com permissão da pessoa, em `ref_save`), que leva sempre as mesmas skills (`PECAS_DO_DESIGNER`). As opções dele voltam ao Maestro, que espera a escolha da pessoa antes de chamar o Front.
