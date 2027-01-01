pub mod agentes;
mod auth;
pub mod brain;
pub mod nuvem;
pub mod sincronia;
pub mod skills;

use auth::AuthState;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .manage(AuthState::default())
        .manage(agentes::AgentesState::default())
        .manage(nuvem::NuvemState::default())
        .setup(|app| {
            let h = app.handle().clone();
            let n = std::thread::spawn(move || nuvem::iniciar_no_app(&h)).join().ok();
            *app.state::<nuvem::NuvemState>().0.lock().unwrap() = n;
            brain::workspace::descobrir_em_segundo_plano();
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            auth::auth_get_user,
            auth::auth_login,
            auth::auth_cancel,
            auth::auth_logout,
            brain::comandos::brain_graph,
            brain::comandos::brain_titles,
            brain::comandos::brain_overview,
            brain::metricas::metricas_painel,
            brain::metricas::metricas_avaliar,
            brain::metricas::metricas_avaliar_pedido,
            brain::comandos::brain_memory,
            brain::entregas::brain_pointers,
            brain::ferramentas::brain_tool_forget,
            brain::comandos::agents_list,
            brain::comandos::agents_create,
            brain::comandos::agents_archive,
            brain::comandos::agents_set_skills,
            brain::comandos::agents_templates,
            brain::workspace::projeto_resolver,
            brain::workspace::projeto_baixar,
            brain::catalogo::repositorios_listar,
            brain::workspace::projeto_preparo,
            brain::workspace::projeto_instalar,
            brain::comandos::brain_review_queue,
            brain::comandos::brain_review_resolve,
            brain::documentos::docs_painel,
            brain::documentos::docs_guardar_texto,
            brain::documentos::docs_apagar_texto,
            brain::documentos::docs_aprovar_regra,
            brain::documentos::docs_aprovar_regras,
            brain::documentos::docs_remover_regra,
            brain::documentos::docs_responder,
            brain::documentos::docs_dispensar_pergunta,
            brain::documentos::docs_aprovar,
            brain::documentos::docs_exportar,
            brain::comandos::refs_list,
            brain::comandos::refs_save,
            brain::comandos::refs_mover,
            brain::comandos::refs_remove,
            brain::comandos::refs_ler_arquivo,
            brain::comandos::refs_imagem,
            agentes::pet_enviar,
            agentes::pet_parar,
            agentes::aprovacao::aprovacao_responder,
            agentes::aprovacao::aprovacao_modo_auto,
            agentes::cerebro::cerebro_abrir,
            agentes::cerebro::cerebro_salvar,
            agentes::historico::historico_carregar,
            agentes::historico::historico_gravar,
            agentes::historico::historico_limpar,
            skills::skills_listar,
            skills::skills_instalar,
            skills::skills_salvar,
            skills::skills_remover,
            nuvem::nuvem_status,
            nuvem::nuvem_sincronizar,
            nuvem::nuvem_config_ler,
            nuvem::nuvem_config_salvar,
            nuvem::nuvem_config_remover,
        ])
        .build(tauri::generate_context!())
        .expect("error while running horlux")
        .run(|app, evento| {
            // Envia o que falta ao fechar.
            if let tauri::RunEvent::Exit = evento {
                let n = app.state::<nuvem::NuvemState>().0.lock().ok().and_then(|mut g| g.take());
                if let Some(n) = n {
                    let _ = std::thread::spawn(move || n.encerrar()).join();
                }
            }
        });
}
