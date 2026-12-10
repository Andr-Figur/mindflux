mod commands;
pub mod fs_utils;
pub mod markdown;
pub mod models;
pub mod workspace;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            commands::get_config,
            commands::update_config,
            commands::get_workspace_status,
            commands::set_workspace_dir,
            commands::list_maps,
            commands::load_map,
            commands::save_map,
            commands::create_map,
            commands::open_or_create_vida_map,
            commands::duplicate_map,
            commands::rename_map,
            commands::delete_map,
            commands::save_node_image,
            commands::read_node_image,
            commands::load_node_page,
            commands::save_node_page,
            commands::import_json,
            commands::export_portable_json,
            commands::export_map_markdown,
            commands::export_ics,
            commands::write_export_file,
            commands::get_execution_summary,
            commands::global_search,
            commands::read_inbox,
            commands::append_inbox,
            commands::remove_inbox_line,
            commands::list_proposals,
            commands::accept_proposal_as_new,
            commands::merge_proposal_into_map,
            commands::discard_proposal,
            commands::save_weekly_review,
        ])
        .run(tauri::generate_context!())
        .expect("erro ao iniciar MindFlux 2.0");
}
