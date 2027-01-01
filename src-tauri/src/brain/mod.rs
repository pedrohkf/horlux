//! "Cérebro" de contexto: notas sobre os projetos (decisões, pesquisas,
//! capacidades, requisitos…) guardadas num SQLite local com busca FTS5, para
//! a IA consultar por MCP em vez de pesquisar tudo de novo a cada sessão.
//!
//! Ideia e referência em `docs/cerebro/README.md`.

pub mod catalogo;
pub mod comandos;
pub mod contrato;
pub mod db;
pub mod documentos;
pub mod entregas;
pub mod ferramentas;
pub mod git;
pub mod mcp;
pub mod metricas;
pub mod modelos;
pub mod pesquisa;
pub mod preparo;
pub mod ranking;
pub mod refs;
pub mod relatorio;
pub mod repositorio;
pub mod time;
pub mod trabalho;
pub mod trust;
pub mod workspace;

pub use db::{Brain, BrainError};
