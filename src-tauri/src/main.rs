// Impede que o Windows abra um console junto da janela em builds de release.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // `horlux mcp`, `stats` e `reindex` rodam o cérebro no terminal, sem janela.
    match std::env::args().nth(1).as_deref() {
        Some("mcp") => horlux_lib::brain::mcp::run(),
        Some("aprovacao") => horlux_lib::agentes::aprovacao::cliente(),
        Some("porteiro") => horlux_lib::agentes::porteiro::porteiro(),
        Some("retomada") => horlux_lib::brain::trabalho::hook(),
        Some("stats") => horlux_lib::brain::mcp::imprimir_stats(),
        Some("reindex") => horlux_lib::brain::mcp::reindexar(),
        Some("nuvem") => horlux_lib::nuvem::cli(),
        _ => horlux_lib::run(),
    }
}
