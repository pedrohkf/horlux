<p align="center">
  <img src="docs/imagens/capa.png" alt="Horlux: um time de agentes de IA no seu computador, com um cérebro que não esquece" width="100%">
</p>

<p align="center">
  <img src="docs/imagens/logo.png" alt="Logo do Horlux: uma foca branca sobre fundo azul-petróleo" width="112">
</p>

<p align="center">
  <img src="https://img.shields.io/badge/versão-0.1.19-b65cf0?style=flat-square&labelColor=16171a" alt="Versão 0.1.19">
  <img src="https://img.shields.io/badge/Tauri-2-12b5d6?style=flat-square&labelColor=16171a" alt="Tauri 2">
  <img src="https://img.shields.io/badge/Rust-2021-ff6a5c?style=flat-square&labelColor=16171a" alt="Rust 2021">
  <img src="https://img.shields.io/badge/React-19-4aa3f0?style=flat-square&labelColor=16171a" alt="React 19">
  <img src="https://img.shields.io/badge/SQLite-FTS5-efcb12?style=flat-square&labelColor=16171a" alt="SQLite com FTS5">
  <a href="LICENSE"><img src="https://img.shields.io/badge/licença-AGPL--3.0-5bd18b?style=flat-square&labelColor=16171a" alt="Licença AGPL 3.0"></a>
</p>

<p align="center">
  <a href="#o-cérebro">Cérebro</a> ·
  <a href="#o-time">Time</a> ·
  <a href="#o-resto-do-app">Telas</a> ·
  <a href="#rodando">Rodando</a> ·
  <a href="#por-dentro">Por dentro</a> ·
  <a href="docs/README.md">Documentação</a> ·
  <a href="CONTRIBUTING.md">Contribuir</a>
</p>

O Horlux é um app de desktop para trabalhar com agentes de IA como quem conversa com um time. Cada agente cuida de um projeto, roda no Claude Code e divide com os outros uma memória só: o que um descobre, todos sabem.

![O cérebro em movimento: passar o mouse acende as ligações, e a pesquisa abre a nota](docs/imagens/cerebro.gif)

## O cérebro

Toda sessão nova de IA começa do zero. Aqui, não: decisões, bugs, contratos e convenções viram notas num SQLite local, e os agentes consultam antes de pesquisar de novo.

![Uma nota aberta, com o texto, as evidências e as ligações no grafo](docs/imagens/nota.webp)

- **Com prova.** A nota guarda de onde veio: arquivo, commit, teste ou link.
- **Desconfia de si mesmo.** Se o arquivo que sustenta uma nota muda, ela vai para a fila de revisão.
- **Acha o que importa.** A busca pesa prioridade, confiança e quanto cada nota já ajudou.
- **Serve fora do app.** `horlux mcp` é um servidor MCP: outras ferramentas podem usar o mesmo cérebro.

<details>
<summary><b>Visão geral: quando ele cresceu e do que é feito</b></summary>
<br>

![Notas ativas, calendário de crescimento, notas por tipo e por projeto](docs/imagens/cerebro-visao-geral.webp)

</details>

## O time

Você fala com um contato só. Por trás há onze papéis: o Maestro planeja e divide, e cada membro faz a sua parte.

![Um pedido de cupom passando por Maestro, Back, Front e QA na mesma conversa](docs/imagens/conversa.webp)

![O Maestro no centro, ligado a Analista, Leitor, PO, TL, Mercado, Dados, Designer, Back, Front e QA](docs/imagens/time.webp)

| Membro | O que faz | Muda arquivos |
|---|---|:---:|
| **Maestro** | Conversa com você, planeja e passa o trabalho | |
| **Analista** | Transforma o que o cliente disse em regras e perguntas | |
| **Leitor** | Lê código e páginas para os outros, num modelo barato | |
| **PO** | Escopo, histórias e critérios de aceite | |
| **TL** | Arquitetura, contratos e divisão técnica | |
| **Mercado** | Diz se vale a pena construir, com provas conferidas | |
| **Designer** | Referências, opções e crítica de tela | |
| **Dados** | Responde com SQL de leitura | |
| **Back** e **Front** | O código de cada camada | sim |
| **QA** | Confere rodando; aprova ou devolve | |

Quem não é chamado não gasta token. Para o que é simples, o modo **Um agente** faz a entrega inteira numa conversa só.

### O app não acredita só na palavra

- **Roda o teste de novo.** O agente diz que passou; o app repete o comando e confere.
- **Confere a fonte.** Na pesquisa de mercado, abre a página e procura o trecho citado.
- **Pede licença.** O que é arriscado vira um cartão de aprovação na conversa.
- **Desfaz.** No modo Time, guarda uma foto do projeto antes e depois de cada tarefa de código.
- **Segura o gasto.** Arquivo grande não entra inteiro na conversa cara: quem lê é o Leitor.

Nas medições do projeto, com duas execuções de cada, o Leitor cortou cerca de **metade do custo** do TL, que em troca demorou quase o dobro. Os números estão em [Time de agentes](docs/projeto/07-time-de-agentes.md).

## O resto do app

<table>
  <tr>
    <td width="50%"><img src="docs/imagens/inicio.webp" alt="Tela inicial"><br><b>Início</b><br>Escreva para um agente ou volte à última conversa.</td>
    <td width="50%"><img src="docs/imagens/metricas.webp" alt="Métricas"><br><b>Métricas</b><br>Quanto cada pedido gastou e o que saiu dele.</td>
  </tr>
  <tr>
    <td><img src="docs/imagens/skills.webp" alt="Marketplace de skills"><br><b>Skills</b><br>Instruções prontas, para todos ou para um agente só.</td>
    <td><img src="docs/imagens/pesquisa.webp" alt="Pesquisa"><br><b>Pesquisa</b> (<kbd>Ctrl</kbd> <kbd>K</kbd>)<br>Conversas, mensagens, projetos e notas.</td>
  </tr>
  <tr>
    <td colspan="2" align="center"><img src="docs/imagens/novo-agente.webp" alt="Criar um agente" width="60%"><br><b>Novo agente</b><br>Modelos com papel, forma, cor e peças.</td>
  </tr>
</table>

**Entre computadores:** com a Turso configurada, notas e conversas sincronizam sozinhas, e cada PC continua funcionando sem internet. O código viaja pelo Git. Veja [Sincronização](docs/projeto/05-sincronizacao.md).

## Rodando

Precisa de Rust estável, Node 22, Git, [Claude Code](https://claude.com/claude-code) já conectado e das [dependências do Tauri](https://v2.tauri.app/start/prerequisites/). No Arch:

```bash
sudo pacman -S webkit2gtk-4.1 base-devel openssl librsvg
```

```bash
git clone https://github.com/pedrohkf/horlux.git
cd horlux
npm install
npm run tauri dev      # abre o app; a primeira compilação demora
npm run tauri build    # gera o instalador
```

O login é com o GitHub: o app copia o código e abre o navegador para você colar.

| Comando | Para quê |
|---|---|
| `horlux mcp` | Servidor MCP do cérebro |
| `horlux stats` | Uso do cérebro, no terminal |
| `horlux reindex` | Refaz o índice da busca |
| `cd src-tauri && cargo test` | Testes do Rust |
| `npm run build` | Confere os tipos e gera o front |

<details>
<summary><b>Testar com dados de exemplo, sem mexer nos seus</b></summary>
<br>

O script cria um cérebro cheio de notas inventadas, como o das imagens desta página. A sincronização fica desligada.

```bash
(cd src-tauri && cargo build)
d=$(mktemp -d)
python3 scripts/dados-exemplo.py $d
XDG_DATA_HOME=$d/dados HORLUX_BRAIN_DB=$d/brain.db npm run tauri dev
```

</details>

**Versão para Windows:** enviar uma tag `v*` dispara o [workflow](.github/workflows/release.yml), que gera o instalador e deixa uma release em rascunho.

## Por dentro

```mermaid
flowchart LR
  UI["Interface<br/>React"] <--> APP["App<br/>Rust + Tauri"]
  APP --> CC["Claude Code<br/>um por agente"]
  CC <-->|MCP| CER[("Cérebro<br/>SQLite + FTS5")]
  APP <--> CER
  APP <--> CONV[("Conversas<br/>SQLite")]
  CER <-.->|opcional| T["Turso"]
  CONV <-.->|opcional| T
```

```text
src/                    interface
  ui/                   telas e componentes
  pets/                 agentes, conversas, time e métricas
  components/           grafo do cérebro e login
src-tauri/src/          app em Rust
  agentes/              sessões do Claude Code, time, provas e aprovações
  brain/                memória, busca, evidências e servidor MCP
  skills/               catálogo de skills
  sincronia.rs          regras da sincronização
  nuvem.rs              conversa com a Turso
scripts/                dados de exemplo
docs/                   decisões, arquitetura e medições
```

Seus dados ficam em `~/.horlux/brain.db` (cérebro) e na pasta de dados do app (conversas). O token do GitHub vai para o chaveiro do sistema; sem chaveiro, para um arquivo que só o seu usuário lê.

## Documentação

- [Memória, evidências e verificação](docs/cerebro/README.md)
- [Guia do cérebro para agentes](docs/cerebro/10-guia-para-agentes.md)
- [Time de agentes](docs/projeto/07-time-de-agentes.md)
- [Projetos pelo GitHub](docs/projeto/06-projetos-pelo-github.md)
- [Índice completo](docs/README.md)

## Contribuir

Ideias, correções e dúvidas são bem-vindas. Comece pelo [CONTRIBUTING.md](CONTRIBUTING.md). Achou uma falha de segurança? Veja o [SECURITY.md](SECURITY.md).

## Licença

[AGPL-3.0](LICENSE). Você pode usar, estudar, mudar e distribuir. Se distribuir uma versão sua, ou oferecer uma versão modificada como serviço pela rede, precisa abrir o código dela com a mesma licença.

Partes de outros projetos mantêm a licença delas:

- [Impeccable](https://github.com/pbakaus/impeccable), de Paul Bakaus: skills de design (Apache 2.0, em [`impeccable/`](src-tauri/src/skills/catalogo/impeccable/AVISO.md))
- grilling, de Matt Pocock: jeito de entrevistar do Analista (MIT, em [`grilling/`](src-tauri/src/brain/modelos/grilling/LICENSE))

<sub>As telas são do app de verdade, com dados de exemplo. O Horlux não é ligado à Anthropic nem ao GitHub.</sub>
