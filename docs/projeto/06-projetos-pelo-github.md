# Projetos dos agentes pelo GitHub

## Problema

O agente guarda a pasta do projeto como caminho absoluto, como `/home/ana/projetos/loja/backend`. No outro PC ela não existe, e o chat não funciona.

## Decisões

- O código viaja pelo **Git**, não pela Turso. `node_modules` e afins ficam em cada PC.
- Repositório privado funciona com o login do GitHub que o Horlux já faz.
- O token só vai para `github.com`, por HTTPS. Não aparece na URL, nos argumentos do processo, no `.git/config`, em log, em mensagem de erro nem na Turso, e não chega ao agente.
- Instalar dependências roda scripts do projeto: o app pergunta antes.
- O `.env` não viaja. O app avisa quando há `.env.example` sem `.env`.

## Como ficou

- **Endereço:** `src-tauri/src/brain/repositorio.rs` valida e limpa tudo que entra em `repo_url`. A subpasta vai no próprio endereço, depois de `#` (`https://github.com/ana/loja.git#backend`), sem migração. O app 0.1.16 não entende o `#` no `/baixar`.
- **Descoberta:** ao abrir o app e ao criar um agente (pela tela ou por MCP). Só preenche endereço vazio.
- **Escolha:** `src-tauri/src/brain/catalogo.rs` lista os repositórios da pessoa (login do Horlux e, se houver, GitHub CLI). O cartão já marca o que tem o mesmo nome do projeto; a tela de novo agente também permite escolher.
- **Destino:** `<raiz>/<repositório>`, dividido entre os agentes do mesmo repositório. Se o nome já for de outra coisa, `<raiz>/<dono>-<repositório>`. Um projeto que já está em `<raiz>/<projeto>` continua valendo.
- **Clone:** numa pasta `.baixando-*` da raiz, renomeada no fim. Primeiro com o login do Horlux; se faltar acesso, com o Git do PC.
- **Token:** fica só no ambiente do processo do clone. Um credential helper o entrega, e só para `https://github.com`. Os helpers do PC são desligados nesse processo, senão guardariam o token.
- **Preparo:** `src-tauri/src/brain/preparo.rs` detecta dependências e `.env`; o cartão do chat (`src/ui/project-card.tsx`) mostra o comando e pergunta.
- **Limite:** o login do Horlux vale para baixar. Quando o agente faz `git push` ou `git pull`, usa o login do Git daquele PC.
