use crate::fs_utils::validate_export_extension;
use crate::models::*;
use crate::workspace::{self, WorkspaceService};
use crate::{sync_asset_protocol_scope, ApprovedExportPaths};
use std::path::PathBuf;
#[cfg(desktop)]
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
    let storage = workspace::active_storage()?;
    let svc = WorkspaceService::new(&storage);
    let maps = svc.list_all_maps()?;
    Ok(maps.into_iter().map(|m| svc.wrap_loaded_map(m)).collect())
}

#[tauri::command]
pub fn load_map(slug: String) -> Result<LoadedMap, String> {
    let storage = workspace::active_storage()?;
    let svc = WorkspaceService::new(&storage);
    let m = svc.load_map(&slug)?;
    Ok(svc.wrap_loaded_map(m))
}

#[tauri::command]
pub fn save_map(
    map: MapFile,
    expected_mtime_ms: Option<u64>,
    force: Option<bool>,
) -> Result<SaveMapResult, String> {
    let storage = workspace::active_storage()?;
    let svc = WorkspaceService::new(&storage);
    svc.save_map_checked(map, expected_mtime_ms, force.unwrap_or(false))
}

#[tauri::command]
pub fn merge_and_save_map(local_map: MapFile, disk_map: MapFile) -> Result<SaveMapResult, String> {
    let storage = workspace::active_storage()?;
    let svc = WorkspaceService::new(&storage);
    let merged = workspace::merge_external_maps(&local_map, &disk_map);
    svc.save_map_checked(merged, None, true)
}

#[tauri::command]
pub fn create_map(title: String) -> Result<LoadedMap, String> {
    let storage = workspace::active_storage()?;
    let svc = WorkspaceService::new(&storage);
    let m = svc.create_map(&title)?;
    Ok(svc.wrap_loaded_map(m))
}

#[tauri::command]
pub fn open_or_create_vida_map() -> Result<LoadedMap, String> {
    let storage = workspace::active_storage()?;
    let svc = WorkspaceService::new(&storage);
    let cfg = workspace::load_config();
    let m = svc.create_or_open_vida_map(&cfg.areas)?;
    Ok(svc.wrap_loaded_map(m))
}

#[tauri::command]
pub fn duplicate_map(slug: String) -> Result<LoadedMap, String> {
    let storage = workspace::active_storage()?;
    let svc = WorkspaceService::new(&storage);
    let m = svc.duplicate_map(&slug)?;
    Ok(svc.wrap_loaded_map(m))
}

#[tauri::command]
pub fn rename_map(slug: String, new_title: String) -> Result<LoadedMap, String> {
    let storage = workspace::active_storage()?;
    let svc = WorkspaceService::new(&storage);
    let m = svc.rename_map(&slug, &new_title)?;
    Ok(svc.wrap_loaded_map(m))
}

#[tauri::command]
pub fn delete_map(slug: String) -> Result<(), String> {
    let storage = workspace::active_storage()?;
    WorkspaceService::new(&storage).delete_map(&slug)
}

#[tauri::command]
pub fn save_node_image(
    map_slug: String,
    node_id: String,
    data_url: String,
) -> Result<String, String> {
    let storage = workspace::active_storage()?;
    WorkspaceService::new(&storage).save_node_image(&map_slug, &node_id, &data_url)
}

#[tauri::command]
pub fn read_node_image(map_slug: String, rel_path: String) -> Result<String, String> {
    let storage = workspace::active_storage()?;
    WorkspaceService::new(&storage).read_node_image_data_url(&map_slug, &rel_path)
}

#[tauri::command]
pub fn load_node_page(map_slug: String, node_id: String) -> Result<NodePageData, String> {
    let storage = workspace::active_storage()?;
    WorkspaceService::new(&storage).load_node_page(&map_slug, &node_id)
}

#[tauri::command]
pub fn save_node_page(
    map_slug: String,
    node_id: String,
    body: String,
) -> Result<NodePageData, String> {
    let storage = workspace::active_storage()?;
    WorkspaceService::new(&storage).save_node_page(&map_slug, &node_id, &body)
}

#[tauri::command]
pub fn import_json(raw_json: String) -> Result<Vec<MapFile>, String> {
    let storage = workspace::active_storage()?;
    WorkspaceService::new(&storage).import_json_str(&raw_json)
}

#[tauri::command]
pub fn export_portable_json(map_slug: String) -> Result<String, String> {
    let storage = workspace::active_storage()?;
    WorkspaceService::new(&storage).export_portable_json(&map_slug)
}

#[tauri::command]
pub fn export_map_markdown(map_slug: String) -> Result<String, String> {
    let storage = workspace::active_storage()?;
    WorkspaceService::new(&storage).export_map_markdown(&map_slug)
}

#[tauri::command]
pub fn export_ics() -> Result<String, String> {
    let storage = workspace::active_storage()?;
    WorkspaceService::new(&storage).export_ics()
}

#[cfg(desktop)]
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

#[cfg(mobile)]
#[tauri::command]
pub async fn pick_export_path(
    approved: tauri::State<'_, ApprovedExportPaths>,
    default_name: String,
    _ext_name: String,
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
    let cfg = workspace::load_config();
    let ws_dir = cfg
        .workspace_dir
        .ok_or_else(|| "Nenhuma pasta do MindFlux configurada.".to_string())?;
    let safe_name = crate::fs_utils::safe_segment(&default_name)
        .unwrap_or_else(|_| format!("mindflux-export.{}", allowed[0]));
    let mut path_buf = PathBuf::from(ws_dir).join("exports").join(safe_name);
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
    let ext = validate_export_extension(&target)?;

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

    if ext == "ics" {
        crate::fs_utils::atomic_write_raw_str(&target, &content)
    } else {
        crate::fs_utils::atomic_write_str(&target, &content)
    }
}

#[tauri::command]
pub fn get_execution_summary() -> Result<ExecucaoFile, String> {
    let storage = workspace::active_storage()?;
    let (_, exec) = WorkspaceService::new(&storage).rebuild_index_and_execution()?;
    Ok(exec)
}

#[tauri::command]
pub fn global_search(query: String) -> Result<Vec<SearchResult>, String> {
    let storage = workspace::active_storage()?;
    WorkspaceService::new(&storage).global_search(&query)
}

#[tauri::command]
pub fn read_inbox() -> Result<Vec<InboxItem>, String> {
    let storage = workspace::active_storage()?;
    WorkspaceService::new(&storage).read_inbox()
}

#[tauri::command]
pub fn append_inbox(text: String) -> Result<Vec<InboxItem>, String> {
    let storage = workspace::active_storage()?;
    WorkspaceService::new(&storage).append_inbox(&text)
}

#[tauri::command]
pub fn remove_inbox_line(line_index: usize) -> Result<Vec<InboxItem>, String> {
    let storage = workspace::active_storage()?;
    WorkspaceService::new(&storage).remove_inbox_line(line_index)
}

#[tauri::command]
pub fn list_proposals() -> Result<Vec<ProposalSummary>, String> {
    let storage = workspace::active_storage()?;
    WorkspaceService::new(&storage).list_proposals()
}

#[tauri::command]
pub fn accept_proposal_as_new(slug: String) -> Result<MapFile, String> {
    let storage = workspace::active_storage()?;
    WorkspaceService::new(&storage).accept_proposal_as_new(&slug)
}

#[tauri::command]
pub fn merge_proposal_into_map(slug: String, target_map_slug: String) -> Result<MapFile, String> {
    let storage = workspace::active_storage()?;
    WorkspaceService::new(&storage).merge_proposal_into_map(&slug, &target_map_slug)
}

#[tauri::command]
pub fn discard_proposal(slug: String) -> Result<(), String> {
    let storage = workspace::active_storage()?;
    WorkspaceService::new(&storage).discard_proposal(&slug)
}

#[tauri::command]
pub fn save_weekly_review(payload: WeeklyReviewPayload) -> Result<String, String> {
    let storage = workspace::active_storage()?;
    WorkspaceService::new(&storage).save_weekly_review(&payload)
}
