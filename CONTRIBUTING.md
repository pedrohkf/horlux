# Como contribuir

Valeu por querer ajudar. O projeto é em português: código, telas e documentos.

## Antes de programar

- **Erro:** abra uma issue com o que você fez, o que esperava e o que aconteceu. Diga o sistema e a versão.
- **Ideia ou mudança grande:** abra a issue primeiro, para combinar antes de você gastar tempo.
- **Correção pequena:** pode mandar o pull request direto.

## Preparando

Siga [Rodando](README.md#rodando) e use os dados de exemplo, para não mexer no seu cérebro de verdade.

## Antes de enviar

```bash
npm run build                  # tipos e front
(cd src-tauri && cargo test)   # testes do Rust
```

- Um assunto por pull request, com o motivo na descrição.
- Mudou regra no Rust: inclua teste. Mudou tela: inclua print.
- Mudou o banco: leia [Ao mudar o banco](docs/projeto/05-sincronizacao.md#ao-mudar-o-banco). Uma migração roda nos dados reais das pessoas.
- Não envie chave, token, banco nem dado de outra pessoa. Confira os prints também.

## Licença

Ao enviar uma contribuição, você concorda em publicá-la com a [AGPL-3.0](LICENSE), a licença do projeto.
