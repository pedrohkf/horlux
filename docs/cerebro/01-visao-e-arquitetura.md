# Visão e arquitetura

O que o sistema é, o que precisa fazer e como as peças se encaixam. Parte da [memória persistente](README.md).

## Contexto

Estamos desenvolvendo um sistema de memória compartilhada entre múltiplos agentes de IA, como Frontend Agent, Backend Agent, QA Agent e outros.

O objetivo é permitir que esses agentes compartilhem conhecimento persistente sobre um projeto, independentemente do modelo utilizado ou da sessão de execução.

A memória não deve ser apenas um conjunto de resumos. Ela deve funcionar como uma camada de conhecimento operacional, com prioridade, confiabilidade, histórico de utilização, evidências rastreáveis e integração com o ambiente de desenvolvimento.

O sistema deve reduzir a necessidade de reler arquivos, repetir explicações e reconstruir o contexto a cada nova sessão.

## Objetivos principais

Implementar:

1. Sistema de memórias com prioridade e ciclo de vida.
2. Registro de evidências associadas às memórias.
3. Histórico de recuperação e utilização.
4. Feedback sobre a utilidade das memórias.
5. Registro de execuções de testes e verificações.
6. Captura de specs, contratos e documentação técnica.
7. Captura de commits e alterações do Git.
8. Identificação de memórias potencialmente desatualizadas.
9. Relações entre memórias.
10. Integração de todas essas funcionalidades com o harness.

## Princípios

- Persistência independente das sessões.
- Recuperação contextual e priorizada.
- Evidências rastreáveis.
- Confiabilidade baseada em verificações reais.
- Histórico de mudanças e versões.
- Baixo custo adicional de processamento.
- Integração por meio de um harness.

## Arquitetura geral

```
                  PROJETO
                     |
          +----------+----------+
          |                     |
     Backend Agent         Frontend Agent
          |                     |
          +----------+----------+
                     |
                  HARNESS
                     |
       +-------------+-------------+
       |             |             |
   Captura       Registro       Recuperação
   de eventos    declarativo    contextual
       |             |             |
       +-------------+-------------+
                     |
              MEMORY ENGINE
                     |
       +-------------+-------------+
       |             |             |
    Memórias      Evidências     Relações
       |             |             |
       +-------------+-------------+
                     |
              BANCO SQL
                     |
          Recuperação híbrida
                     |
              Outros agentes
```

O harness integra o ambiente de desenvolvimento com a memória: captura informações automaticamente e também recebe registros estruturados dos agentes.
