use crate::models::*;
use crate::workspace;
use std::path::PathBuf;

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
pub fn get_workspace_status() -> WorkspaceStatus {
    let cfg = workspace::load_config();
    workspace::check_workspace_status(&cfg)
}

#[tauri::command]
pub fn set_workspace_dir(path: String) -> Result<WorkspaceStatus, String> {
    let mut cfg = workspace::load_config();
    cfg.workspace_dir = Some(path);
    workspace::save_config(&cfg)?;
    Ok(workspace::check_workspace_status(&cfg))
}

#[tauri::command]
pub fn list_maps() -> Result<Vec<MapFile>, String> {
    let root = workspace::active_workspace_dir()?;
    workspace::list_all_maps_in_dir(&root)
}

#[tauri::command]
pub fn load_map(slug: String) -> Result<MapFile, String> {
    let root = workspace::active_workspace_dir()?;
    workspace::load_map_from_dir(&root, &slug)
}

#[tauri::command]
pub fn save_map(map: MapFile) -> Result<MapFile, String> {
    let root = workspace::active_workspace_dir()?;
    workspace::save_map_in_dir(&root, map, true)
}

#[tauri::command]
pub fn create_map(title: String) -> Result<MapFile, String> {
    let root = workspace::active_workspace_dir()?;
    workspace::create_map_in_dir(&root, &title)
}

#[tauri::command]
pub fn open_or_create_vida_map() -> Result<MapFile, String> {
    let root = workspace::active_workspace_dir()?;
    let cfg = workspace::load_config();
    workspace::create_or_open_vida_map(&root, &cfg.areas)
}

#[tauri::command]
pub fn duplicate_map(slug: String) -> Result<MapFile, String> {
    let root = workspace::active_workspace_dir()?;
    workspace::duplicate_map_in_dir(&root, &slug)
}

#[tauri::command]
pub fn rename_map(slug: String, new_title: String) -> Result<MapFile, String> {
    let root = workspace::active_workspace_dir()?;
    workspace::rename_map_in_dir(&root, &slug, &new_title)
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
pub fn write_export_file(path: String, content: String) -> Result<(), String> {
    crate::fs_utils::atomic_write_str(&PathBuf::from(path), &content)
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
