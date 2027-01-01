# Sincronização entre PCs

Cada PC tem os bancos completos (`brain.db` e `conversas.db`) e funciona sozinho. A Turso é a caixa de correio: guarda um diário de mudanças que cada PC lê e escreve quando tem internet. Os PCs não precisam estar ligados ao mesmo tempo.

Código: regras em `src-tauri/src/sincronia.rs` (sem rede, testável), Turso e ciclo de vida em `src-tauri/src/nuvem.rs`.

## Como funciona

1. Gatilhos SQLite anotam em `sync_fila` cada linha criada, alterada ou apagada, com as colunas que mudaram.
2. A cada 5 segundos com o app aberto (30 no `horlux mcp`), o PC aplica os eventos novos de `sync_eventos` e envia os seus.
3. Tudo é aplicado em transação, sem trocar arquivos. App e servidores MCP podem ficar abertos.

| Situação | Regra |
| --- | --- |
| Linha nova | Id na faixa do PC (`slot * 1.000.000`), então dois PCs nunca criam o mesmo. Ids abaixo de 1 milhão são de antes. |
| Mesma coluna editada nos dois | Vale a edição mais recente. A outra fica em `sync_perdidas`. |
| Colunas diferentes da mesma linha | As duas valem. |
| Contadores de uso | Somam. |
| Conversa limpa | Some nos dois as mensagens que o PC conhecia ao limpar. |
| App desatualizado | Continua enviando, mas para de receber até atualizar. |

## O que não viaja

- `agents.folder`: a pasta do projeto é de cada PC.
- `sessoes`: a sessão do Claude Code só existe onde foi criada. No outro PC o histórico aparece, mas o agente começa uma sessão nova.
- `metrics` e anexos das conversas.
- `confidence` e `last_verified_at`: recalculados a partir das evidências.

## Primeira vez

Antes de entrar, o PC salva `*-backup-antes-da-sincronizacao-*.db` ao lado de cada banco. O primeiro parte da última cópia inteira deixada pela versão 0.1.15 (se for mais nova que a dele) e publica tudo. Os seguintes partem do diário e somam o que só eles têm; linhas com id repetido ganham um novo.

A trava da versão antiga fica presa de propósito: um app antigo mostra que precisa ser atualizado, em vez de escrever onde ninguém lê.

## Ao mudar o banco

Tabela ou coluna nova numa migração precisa entrar também em `CEREBRO` ou `CONVERSAS` (`sincronia.rs`). Os gatilhos se refazem sozinhos. Em `CONVERSAS`, suba `esquema` à mão; o do cérebro acompanha as migrações. `INSERT` em tabela com id numérico usa `(SELECT id FROM novo_id_<tabela>)`.

## Limites

- "Mais recente" usa o relógio de cada PC. Um relógio errado pode decidir mal entre duas edições feitas sem uma ver a outra.
- O diário só cresce; ainda não há compactação.
