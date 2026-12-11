mod commands;
pub mod fs_utils;
pub mod markdown;
pub mod models;
pub mod storage;
pub mod workspace;

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::Manager;

pub struct ApprovedExportPaths(pub Mutex<HashSet<PathBuf>>);

pub fn sync_asset_protocol_scope(app: &tauri::AppHandle, prev_dir: Option<&str>, new_dir: Option<&str>) {
    let scope = app.asset_protocol_scope();
    if let Some(old) = prev_dir {
        if new_dir != Some(old) {
            let _ = scope.forbid_directory(Path::new(old), true);
        }
    }
    if let Some(dir) = new_dir {
        let p = Path::new(dir);
        if p.exists() {
            let _ = scope.allow_directory(p, true);
        }
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(ApprovedExportPaths(Mutex::new(HashSet::new())))
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let config_dir = app.path().app_config_dir().ok();
            let data_dir = app.path().app_data_dir().ok();
            workspace::set_app_dirs(config_dir, data_dir);
            let cfg = workspace::load_config();
            sync_asset_protocol_scope(app.handle(), None, cfg.workspace_dir.as_deref());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_config,
            commands::update_config,
            commands::get_workspace_status,
            commands::set_workspace_dir,
            commands::list_maps,
            commands::load_map,
            commands::save_map,
            commands::merge_and_save_map,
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
            commands::pick_export_path,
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
