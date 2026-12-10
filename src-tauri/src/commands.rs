use crate::fs_utils::validate_export_extension;
use crate::models::*;
use crate::{sync_asset_protocol_scope, workspace, ApprovedExportPaths};
use std::path::PathBuf;
use tauri_plugin_dialog::DialogExt;

#[tauri::command]
pub fn get_config() -> AppConfig {
    workspace::load_config()
}

#[tauri::command]
pub fn update_config(config: AppConfig) -> Result<AppConfig, String> {
    workspace::save_config(&config)?;
    Ok(config)
}

#[tauri::command]
pub fn get_workspace_status(app: tauri::AppHandle) -> WorkspaceStatus {
    let cfg = workspace::load_config();
    let status = workspace::check_workspace_status(&cfg);
    if status.accessible {
        sync_asset_protocol_scope(&app, None, status.path.as_deref());
    }
    status
}

#[tauri::command]
pub fn set_workspace_dir(app: tauri::AppHandle, path: String) -> Result<WorkspaceStatus, String> {
    let mut cfg = workspace::load_config();
    let prev = cfg.workspace_dir.clone();
    cfg.workspace_dir = Some(path);
    workspace::save_config(&cfg)?;
    let status = workspace::check_workspace_status(&cfg);
    if status.accessible {
        sync_asset_protocol_scope(&app, prev.as_deref(), status.path.as_deref());
    }
    Ok(status)
}

#[tauri::command]
pub fn list_maps() -> Result<Vec<LoadedMap>, String> {
    let root = workspace::active_workspace_dir()?;
    let maps = workspace::list_all_maps_in_dir(&root)?;
    Ok(maps
        .into_iter()
        .map(|m| workspace::wrap_loaded_map(&root, m))
        .collect())
}

#[tauri::command]
pub fn load_map(slug: String) -> Result<LoadedMap, String> {
    let root = workspace::active_workspace_dir()?;
    let m = workspace::load_map_from_dir(&root, &slug)?;
    Ok(workspace::wrap_loaded_map(&root, m))
}

#[tauri::command]
pub fn save_map(
    map: MapFile,
    expected_mtime_ms: Option<u64>,
    force: Option<bool>,
) -> Result<SaveMapResult, String> {
    let root = workspace::active_workspace_dir()?;
    workspace::save_map_checked_in_dir(&root, map, expected_mtime_ms, force.unwrap_or(false))
}

#[tauri::command]
pub fn merge_and_save_map(local_map: MapFile, disk_map: MapFile) -> Result<SaveMapResult, String> {
    let root = workspace::active_workspace_dir()?;
    let merged = workspace::merge_external_maps(&local_map, &disk_map);
    workspace::save_map_checked_in_dir(&root, merged, None, true)
}

#[tauri::command]
pub fn create_map(title: String) -> Result<LoadedMap, String> {
    let root = workspace::active_workspace_dir()?;
    let m = workspace::create_map_in_dir(&root, &title)?;
    Ok(workspace::wrap_loaded_map(&root, m))
}

#[tauri::command]
pub fn open_or_create_vida_map() -> Result<LoadedMap, String> {
    let root = workspace::active_workspace_dir()?;
    let cfg = workspace::load_config();
    let m = workspace::create_or_open_vida_map(&root, &cfg.areas)?;
    Ok(workspace::wrap_loaded_map(&root, m))
}

#[tauri::command]
pub fn duplicate_map(slug: String) -> Result<LoadedMap, String> {
    let root = workspace::active_workspace_dir()?;
    let m = workspace::duplicate_map_in_dir(&root, &slug)?;
    Ok(workspace::wrap_loaded_map(&root, m))
}

#[tauri::command]
pub fn rename_map(slug: String, new_title: String) -> Result<LoadedMap, String> {
    let root = workspace::active_workspace_dir()?;
    let m = workspace::rename_map_in_dir(&root, &slug, &new_title)?;
    Ok(workspace::wrap_loaded_map(&root, m))
}

#[tauri::command]
pub fn delete_map(slug: String) -> Result<(), String> {
    let root = workspace::active_workspace_dir()?;
    workspace::delete_map_in_dir(&root, &slug)
}

#[tauri::command]
pub fn save_node_image(map_slug: String, node_id: String, data_url: String) -> Result<String, String> {
    let root = workspace::active_workspace_dir()?;
    workspace::save_node_image_in_dir(&root, &map_slug, &node_id, &data_url)
}

#[tauri::command]
pub fn read_node_image(map_slug: String, rel_path: String) -> Result<String, String> {
    let root = workspace::active_workspace_dir()?;
    workspace::read_node_image_data_url(&root, &map_slug, &rel_path)
}

#[tauri::command]
pub fn load_node_page(map_slug: String, node_id: String) -> Result<NodePageData, String> {
    let root = workspace::active_workspace_dir()?;
    workspace::load_node_page_in_dir(&root, &map_slug, &node_id)
}

#[tauri::command]
pub fn save_node_page(map_slug: String, node_id: String, body: String) -> Result<NodePageData, String> {
    let root = workspace::active_workspace_dir()?;
    workspace::save_node_page_in_dir(&root, &map_slug, &node_id, &body)
}

#[tauri::command]
pub fn import_json(raw_json: String) -> Result<Vec<MapFile>, String> {
    let root = workspace::active_workspace_dir()?;
    workspace::import_json_str_in_dir(&root, &raw_json)
}

#[tauri::command]
pub fn export_portable_json(map_slug: String) -> Result<String, String> {
    let root = workspace::active_workspace_dir()?;
    workspace::export_portable_json(&root, &map_slug)
}

#[tauri::command]
pub fn export_map_markdown(map_slug: String) -> Result<String, String> {
    let root = workspace::active_workspace_dir()?;
    let safe = crate::fs_utils::safe_segment(&map_slug)?;
    let path = root.join("mapas").join(&safe).join("mapa.md");
    std::fs::read_to_string(&path).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn export_ics() -> Result<String, String> {
    let root = workspace::active_workspace_dir()?;
    workspace::export_ics_in_dir(&root)
}

#[tauri::command]
pub async fn pick_export_path(
    app: tauri::AppHandle,
    approved: tauri::State<'_, ApprovedExportPaths>,
    default_name: String,
    ext_name: String,
    extensions: Vec<String>,
) -> Result<Option<String>, String> {
    let allowed: Vec<String> = extensions
        .into_iter()
        .map(|e| e.trim().trim_start_matches('.').to_ascii_lowercase())
        .filter(|e| matches!(e.as_str(), "json" | "md" | "ics"))
        .collect();
    if allowed.is_empty() {
        return Err("Nenhuma extensão de exportação permitida (.json, .md, .ics).".into());
    }

    let allowed_clone = allowed.clone();
    let picked = tauri::async_runtime::spawn_blocking(move || {
        let ext_refs: Vec<&str> = allowed_clone.iter().map(|s| s.as_str()).collect();
        app.dialog()
            .file()
            .set_file_name(&default_name)
            .add_filter(&ext_name, &ext_refs)
            .blocking_save_file()
    })
    .await
    .map_err(|e| format!("Falha ao abrir diálogo de salvamento: {}", e))?;

    let Some(file_path) = picked else {
        return Ok(None);
    };
    let mut path_buf = file_path
        .into_path()
        .map_err(|e| format!("Caminho inválido retornado pelo diálogo: {}", e))?;

    if validate_export_extension(&path_buf).is_err() {
        path_buf.set_extension(&allowed[0]);
    }
    validate_export_extension(&path_buf)?;

    if let Ok(mut guard) = approved.0.lock() {
        guard.insert(path_buf.clone());
    }

    Ok(Some(path_buf.to_string_lossy().to_string()))
}

#[tauri::command]
pub fn write_export_file(
    approved: tauri::State<'_, ApprovedExportPaths>,
    path: String,
    content: String,
) -> Result<(), String> {
    let target = PathBuf::from(&path);
    validate_export_extension(&target)?;

    let authorized = approved
        .0
        .lock()
        .map_err(|_| "Erro interno de estado de exportação.".to_string())?
        .remove(&target);
    if !authorized {
        return Err(
            "Gravação bloqueada: o caminho de exportação deve ser escolhido no diálogo de salvamento."
                .into(),
        );
    }

    crate::fs_utils::atomic_write_str(&target, &content)
}

#[tauri::command]
pub fn get_execution_summary() -> Result<ExecucaoFile, String> {
    let root = workspace::active_workspace_dir()?;
    let (_, exec) = workspace::rebuild_index_and_execution(&root)?;
    Ok(exec)
}

#[tauri::command]
pub fn global_search(query: String) -> Result<Vec<SearchResult>, String> {
    let root = workspace::active_workspace_dir()?;
    workspace::global_search_in_dir(&root, &query)
}

#[tauri::command]
pub fn read_inbox() -> Result<Vec<InboxItem>, String> {
    let root = workspace::active_workspace_dir()?;
    workspace::read_inbox_in_dir(&root)
}

#[tauri::command]
pub fn append_inbox(text: String) -> Result<Vec<InboxItem>, String> {
    let root = workspace::active_workspace_dir()?;
    workspace::append_inbox_in_dir(&root, &text)
}

#[tauri::command]
pub fn remove_inbox_line(line_index: usize) -> Result<Vec<InboxItem>, String> {
    let root = workspace::active_workspace_dir()?;
    workspace::remove_inbox_line_in_dir(&root, line_index)
}

#[tauri::command]
pub fn list_proposals() -> Result<Vec<ProposalSummary>, String> {
    let root = workspace::active_workspace_dir()?;
    workspace::list_proposals_in_dir(&root)
}

#[tauri::command]
pub fn accept_proposal_as_new(slug: String) -> Result<MapFile, String> {
    let root = workspace::active_workspace_dir()?;
    workspace::accept_proposal_as_new_in_dir(&root, &slug)
}

#[tauri::command]
pub fn merge_proposal_into_map(slug: String, target_map_slug: String) -> Result<MapFile, String> {
    let root = workspace::active_workspace_dir()?;
    workspace::merge_proposal_into_map_in_dir(&root, &slug, &target_map_slug)
}

#[tauri::command]
pub fn discard_proposal(slug: String) -> Result<(), String> {
    let root = workspace::active_workspace_dir()?;
    workspace::discard_proposal_in_dir(&root, &slug)
}

#[tauri::command]
pub fn save_weekly_review(payload: WeeklyReviewPayload) -> Result<String, String> {
    let root = workspace::active_workspace_dir()?;
    workspace::save_weekly_review_in_dir(&root, &payload)
}
