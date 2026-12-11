use crate::fs_utils::{
    atomic_write_str, now_iso, safe_image_rel_path, safe_segment, slugify, today_ymd,
};
use crate::markdown::{build_mapa_md, render_node_page, split_frontmatter};
use crate::models::*;
use crate::storage::{LocalFsStorage, StorageBackend};
use base64::Engine;
use chrono::{DateTime, Duration, Local, NaiveDate, TimeZone, Utc};
use directories::ProjectDirs;
use serde_json::Value;
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use uuid::Uuid;

static APP_CONFIG_DIR: OnceLock<PathBuf> = OnceLock::new();
static APP_DATA_DIR: OnceLock<PathBuf> = OnceLock::new();

pub fn set_app_dirs(config_dir: Option<PathBuf>, data_dir: Option<PathBuf>) {
    if let Some(c) = config_dir {
        let _ = APP_CONFIG_DIR.set(c);
    }
    if let Some(d) = data_dir {
        let _ = APP_DATA_DIR.set(d);
    }
}

pub fn current_platform() -> &'static str {
    #[cfg(target_os = "android")]
    {
        "android"
    }
    #[cfg(target_os = "ios")]
    {
        "ios"
    }
    #[cfg(target_os = "windows")]
    {
        "windows"
    }
    #[cfg(target_os = "macos")]
    {
        "macos"
    }
    #[cfg(not(any(
        target_os = "android",
        target_os = "ios",
        target_os = "windows",
        target_os = "macos"
    )))]
    {
        "linux"
    }
}

// ---------- Config & OS-specific default workspace suggestion ----------

pub fn config_path() -> PathBuf {
    if let Some(dir) = APP_CONFIG_DIR.get() {
        return dir.join("config.json");
    }
    if let Some(proj) = ProjectDirs::from("com", "andrefigur", "MindFlux") {
        proj.config_dir().join("config.json")
    } else {
        PathBuf::from("mindflux-config.json")
    }
}

pub fn fallback_local_workspace_path() -> Option<String> {
    APP_DATA_DIR
        .get()
        .map(|d| d.join("MindFlux").to_string_lossy().to_string())
}

#[cfg(target_os = "windows")]
pub fn detect_suggested_drive_path() -> Option<String> {
    let candidates = [r"G:\Meu Drive\MindFlux", r"G:\My Drive\MindFlux"];
    for c in candidates {
        if Path::new(c).exists() {
            return Some(c.to_string());
        }
    }
    for parent in [r"G:\Meu Drive", r"G:\My Drive"] {
        if Path::new(parent).exists() {
            return Some(Path::new(parent).join("MindFlux").to_string_lossy().to_string());
        }
    }
    None
}

#[cfg(target_os = "macos")]
pub fn detect_suggested_drive_path() -> Option<String> {
    let home = std::env::var_os("HOME")?;
    let cloud_storage = PathBuf::from(home).join("Library/CloudStorage");
    let entries = fs::read_dir(&cloud_storage).ok()?;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.starts_with("GoogleDrive-") {
            continue;
        }
        let base = entry.path();
        for drive_name in ["Meu Drive", "My Drive"] {
            let drive_root = base.join(drive_name);
            if drive_root.exists() {
                return Some(drive_root.join("MindFlux").to_string_lossy().to_string());
            }
        }
    }
    None
}

#[cfg(target_os = "android")]
pub fn detect_suggested_drive_path() -> Option<String> {
    // Standard folder on Android internal storage for DriveSync / FolderSync bidirectional sync
    Some("/storage/emulated/0/Documents/MindFlux".into())
}

#[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "android")))]
pub fn detect_suggested_drive_path() -> Option<String> {
    // On Linux and other platforms, let the user choose the data directory manually.
    None
}

pub fn load_config() -> AppConfig {
    let path = config_path();
    if let Ok(raw) = fs::read_to_string(&path) {
        if let Ok(mut cfg) = serde_json::from_str::<AppConfig>(&raw) {
            if cfg.areas.is_empty() {
                cfg.areas = default_areas();
            }
            return cfg;
        }
    }
    let mut cfg = AppConfig::default();
    if let Some(suggested) = detect_suggested_drive_path() {
        if Path::new(&suggested).exists() {
            cfg.workspace_dir = Some(suggested);
            let _ = save_config(&cfg);
        }
    }
    cfg
}

pub fn save_config(cfg: &AppConfig) -> Result<(), String> {
    let path = config_path();
    let json = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    atomic_write_str(&path, &json)
}

pub fn check_workspace_status(cfg: &AppConfig) -> WorkspaceStatus {
    let suggested = detect_suggested_drive_path();
    let fallback_local = fallback_local_workspace_path();
    let platform = current_platform().to_string();
    let Some(dir) = &cfg.workspace_dir else {
        return WorkspaceStatus {
            configured: false,
            accessible: false,
            path: None,
            suggested_drive_path: suggested,
            fallback_local_path: fallback_local,
            platform,
            error: None,
        };
    };

    let p = Path::new(dir);
    if !p.exists() {
        if let Some(parent) = p.parent() {
            if parent.exists() && fs::create_dir_all(p).is_ok() {
                let storage = LocalFsStorage::new(p);
                let _ = WorkspaceService::new(&storage).ensure_layout();
                return WorkspaceStatus {
                    configured: true,
                    accessible: true,
                    path: Some(dir.clone()),
                    suggested_drive_path: suggested,
                    fallback_local_path: fallback_local,
                    platform,
                    error: None,
                };
            }
        }
        let hint = if platform == "android" {
            format!(
                "Não foi possível acessar '{}'. No Android, libere 'Acesso a todos os arquivos' nas configurações do app MindFlux (para usar com DriveSync/FolderSync) ou escolha a pasta interna do app.",
                dir
            )
        } else {
            format!(
                "A pasta '{}' não está acessível no momento (o Google Drive já terminou de montar?).",
                dir
            )
        };
        return WorkspaceStatus {
            configured: true,
            accessible: false,
            path: Some(dir.clone()),
            suggested_drive_path: suggested,
            fallback_local_path: fallback_local,
            platform,
            error: Some(hint),
        };
    }

    let storage = LocalFsStorage::new(p);
    match WorkspaceService::new(&storage).ensure_layout() {
        Ok(()) => WorkspaceStatus {
            configured: true,
            accessible: true,
            path: Some(dir.clone()),
            suggested_drive_path: suggested,
            fallback_local_path: fallback_local,
            platform,
            error: None,
        },
        Err(e) => WorkspaceStatus {
            configured: true,
            accessible: false,
            path: Some(dir.clone()),
            suggested_drive_path: suggested,
            fallback_local_path: fallback_local,
            platform,
            error: Some(e),
        },
    }
}

pub fn active_storage() -> Result<LocalFsStorage, String> {
    let cfg = load_config();
    let dir = cfg
        .workspace_dir
        .ok_or_else(|| "Nenhuma pasta do MindFlux configurada ainda.".to_string())?;
    let p = PathBuf::from(&dir);
    if !p.exists() {
        return Err(format!("Pasta do MindFlux inacessível: {}", dir));
    }
    let storage = LocalFsStorage::new(&p);
    WorkspaceService::new(&storage).ensure_layout()?;
    Ok(storage)
}

// ---------- Helpers ----------

fn new_uid() -> String {
    Uuid::new_v4().to_string()
}

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn decode_data_url_image(data_url: &str) -> Option<(Vec<u8>, &'static str)> {
    let rest = data_url.strip_prefix("data:image/")?;
    let (meta, b64) = rest.split_once(',')?;
    if !meta.contains(";base64") {
        return None;
    }
    let ext = if meta.starts_with("png") {
        "png"
    } else if meta.starts_with("webp") {
        "webp"
    } else if meta.starts_with("gif") {
        "gif"
    } else {
        "jpg"
    };
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(b64.trim())
        .ok()?;
    Some((bytes, ext))
}

fn normalize_status(s: &str) -> String {
    match s.trim().to_lowercase().as_str() {
        "ideia" | "duvida" | "decidido" | "fora" | "fazendo" | "feito" => {
            s.trim().to_lowercase()
        }
        _ => "ideia".into(),
    }
}

fn normalize_kind(s: &str) -> String {
    match s.trim().to_lowercase().as_str() {
        "ideia" | "objetivo" | "projeto" | "tarefa" => s.trim().to_lowercase(),
        _ => "ideia".into(),
    }
}

fn normalize_align(s: &str) -> String {
    match s.trim().to_lowercase().as_str() {
        "left" | "center" | "right" | "justify" => s.trim().to_lowercase(),
        _ => "left".into(),
    }
}

fn populate_derived_graph_fields(map: &mut MapFile) {
    let by_id: HashMap<String, String> = map
        .nodes
        .iter()
        .map(|n| (n.id.clone(), n.text.clone()))
        .collect();

    map.connections = map
        .edges
        .iter()
        .filter(|e| by_id.contains_key(&e.from) && by_id.contains_key(&e.to))
        .map(|e| ConnectionSummary {
            id: e.id.clone(),
            from: e.from.clone(),
            to: e.to.clone(),
            from_text: by_id.get(&e.from).cloned().unwrap_or_default(),
            to_text: by_id.get(&e.to).cloned().unwrap_or_default(),
        })
        .collect();

    let mut rels = Vec::new();
    for n in &map.nodes {
        let mut to_list = Vec::new();
        let mut from_list = Vec::new();
        for e in &map.edges {
            if e.from == n.id {
                to_list.push(e.to.clone());
            }
            if e.to == n.id {
                from_list.push(e.from.clone());
            }
        }
        if !to_list.is_empty() || !from_list.is_empty() {
            rels.push(RelatedNodeSummary {
                node_id: n.id.clone(),
                related_to: to_list,
                related_from: from_list,
            });
        }
    }
    map.related_to = rels;
    map.ai_hints = AiHints::default();
}

fn parse_ymd(s: &str) -> Option<NaiveDate> {
    let prefix: String = s.chars().take(10).collect();
    NaiveDate::parse_from_str(&prefix, "%Y-%m-%d").ok()
}

fn value_to_iso_timestamp(v: Option<&Value>, fallback: &str) -> String {
    match v {
        Some(Value::String(s)) if !s.trim().is_empty() => s.clone(),
        Some(Value::Number(n)) => {
            if let Some(ms) = n.as_i64() {
                if let Some(dt) = DateTime::from_timestamp_millis(ms) {
                    return Local
                        .from_utc_datetime(&dt.naive_utc())
                        .to_rfc3339_opts(chrono::SecondsFormat::Secs, false);
                }
            }
            fallback.into()
        }
        _ => fallback.into(),
    }
}

pub fn merge_external_maps(local: &MapFile, disk: &MapFile) -> MapFile {
    let mut merged = disk.clone();
    if !local.title.trim().is_empty() && local.title != disk.title {
        merged.title = local.title.clone();
    }
    merged.view = local.view.clone();

    let mut disk_idx: HashMap<String, usize> = merged
        .nodes
        .iter()
        .enumerate()
        .map(|(i, n)| (n.id.clone(), i))
        .collect();

    for ln in &local.nodes {
        if let Some(&idx) = disk_idx.get(&ln.id) {
            let dn = &mut merged.nodes[idx];
            for t in &ln.tags {
                if !dn.tags.contains(t) {
                    dn.tags.push(t.clone());
                }
            }
            for l in &ln.links {
                if !dn.links.contains(l) {
                    dn.links.push(l.clone());
                }
            }
            dn.x = ln.x;
            dn.y = ln.y;
            dn.width = ln.width;
            dn.collapsed = ln.collapsed;
            if ln.text != dn.text && !ln.text.trim().is_empty() {
                dn.text = ln.text.clone();
                dn.html = ln.html.clone();
            }
            if dn.area.is_none() && ln.area.is_some() {
                dn.area = ln.area.clone();
            }
            if dn.due.is_none() && ln.due.is_some() {
                dn.due = ln.due.clone();
            }
            if dn.start.is_none() && ln.start.is_some() {
                dn.start = ln.start.clone();
            }
            if dn.image.is_none() && ln.image.is_some() {
                dn.image = ln.image.clone();
            }
            if dn.page.is_none() && ln.page.is_some() {
                dn.page = ln.page.clone();
            }
            if ln.next {
                dn.next = true;
            }
        } else {
            let new_idx = merged.nodes.len();
            merged.nodes.push(ln.clone());
            disk_idx.insert(ln.id.clone(), new_idx);
        }
    }

    let mut edge_pairs: HashSet<(String, String)> = merged
        .edges
        .iter()
        .map(|e| (e.from.clone(), e.to.clone()))
        .collect();
    for le in &local.edges {
        if disk_idx.contains_key(&le.from)
            && disk_idx.contains_key(&le.to)
            && !edge_pairs.contains(&(le.from.clone(), le.to.clone()))
        {
            edge_pairs.insert((le.from.clone(), le.to.clone()));
            merged.edges.push(le.clone());
        }
    }

    merged
}

pub fn compute_index_and_execution(
    maps: &[MapFile],
) -> (IndexFile, ExecucaoFile, HashMap<(String, String), u8>) {
    let now = now_iso();
    let today = Local::now().date_naive();
    let week_ahead = today + Duration::days(7);
    let week_ago = today - Duration::days(7);

    let mut index_maps = Vec::new();
    for m in maps {
        let mut status_counts: HashMap<String, usize> = HashMap::new();
        for st in ["ideia", "duvida", "decidido", "fora", "fazendo", "feito"] {
            status_counts.insert(st.into(), 0);
        }
        let mut tag_set: HashSet<String> = HashSet::new();
        for n in &m.nodes {
            *status_counts.entry(n.status.clone()).or_insert(0) += 1;
            for t in &n.tags {
                let clean = t.trim();
                if !clean.is_empty() {
                    tag_set.insert(clean.to_string());
                }
            }
        }
        let mut tags: Vec<String> = tag_set.into_iter().collect();
        tags.sort();
        index_maps.push(IndexMapEntry {
            id: m.id.clone(),
            title: m.title.clone(),
            tags,
            nodes: m.nodes.len(),
            status: status_counts,
            updated_at: m.updated_at.clone(),
        });
    }
    let index = IndexFile {
        updated_at: now.clone(),
        maps: index_maps,
    };

    type NodeKey = (String, String);
    let mut all_nodes: HashMap<NodeKey, (&MapFile, &Node)> = HashMap::new();
    let mut graph_adj: HashMap<NodeKey, Vec<NodeKey>> = HashMap::new();

    for m in maps {
        for n in &m.nodes {
            all_nodes.insert((m.id.clone(), n.id.clone()), (m, n));
        }
        for e in &m.edges {
            graph_adj
                .entry((m.id.clone(), e.from.clone()))
                .or_default()
                .push((m.id.clone(), e.to.clone()));
        }
        for n in &m.nodes {
            let from_key = (m.id.clone(), n.id.clone());
            for link in &n.links {
                if let Some((target_map, target_node)) = link.split_once('/') {
                    let to_key = (target_map.to_string(), target_node.to_string());
                    graph_adj
                        .entry(from_key.clone())
                        .or_default()
                        .push(to_key.clone());
                    graph_adj.entry(to_key).or_default().push(from_key.clone());
                }
            }
        }
    }

    let mut hoje = Vec::new();
    let mut atrasadas = Vec::new();
    let mut semana = Vec::new();
    let mut proximos_passos = Vec::new();
    let mut objetivos = Vec::new();
    let mut feitos_semana = Vec::new();
    let mut computed_progress: HashMap<NodeKey, u8> = HashMap::new();

    for m in maps {
        for n in &m.nodes {
            let task_item = ExecTaskItem {
                mapa: m.id.clone(),
                mapa_titulo: m.title.clone(),
                id: n.id.clone(),
                texto: n.text.clone(),
                area: n.area.clone(),
                status: n.status.clone(),
                due: n.due.clone(),
                start: n.start.clone(),
                priority: n.priority,
                next: n.next,
                done_at: n.done_at.clone(),
            };

            if n.status == "feito" {
                if let Some(done_str) = &n.done_at {
                    if let Some(d) = parse_ymd(done_str) {
                        if d >= week_ago && d <= today {
                            feitos_semana.push(task_item.clone());
                        }
                    }
                }
            }

            if n.status != "feito" && n.status != "fora" {
                let due_date = n.due.as_deref().and_then(parse_ymd);
                let is_actionable = n.kind == "tarefa" || due_date.is_some() || n.next;
                if is_actionable {
                    if let Some(d) = due_date {
                        if d < today {
                            atrasadas.push(task_item.clone());
                        } else if d == today {
                            hoje.push(task_item.clone());
                        } else if d <= week_ahead {
                            semana.push(task_item.clone());
                        }
                    } else if n.next {
                        hoje.push(task_item.clone());
                    }
                }
            }

            let is_vida_root = n.id == "vida-root";
            if (n.kind == "objetivo" || n.kind == "projeto") && !is_vida_root {
                let start_key = (m.id.clone(), n.id.clone());
                let mut visited: HashSet<NodeKey> = HashSet::new();
                let mut queue: VecDeque<NodeKey> = VecDeque::new();
                visited.insert(start_key.clone());
                queue.push_back(start_key.clone());

                let mut total_tasks = 0usize;
                let mut done_tasks = 0usize;
                let mut first_next: Option<(&MapFile, &Node)> = None;

                while let Some(curr) = queue.pop_front() {
                    if let Some(neighbors) = graph_adj.get(&curr) {
                        for nb in neighbors {
                            if visited.contains(nb) {
                                continue;
                            }
                            let Some(&(nb_map, nb_node)) = all_nodes.get(nb) else {
                                continue;
                            };
                            if (nb_node.kind == "objetivo" || nb_node.id == "vida-root")
                                && *nb != start_key
                            {
                                continue;
                            }
                            visited.insert(nb.clone());
                            if nb_node.kind == "tarefa" && nb_node.status != "fora" {
                                total_tasks += 1;
                                if nb_node.status == "feito" {
                                    done_tasks += 1;
                                }
                            }
                            if nb_node.next
                                && nb_node.status != "feito"
                                && nb_node.status != "fora"
                                && first_next.is_none()
                            {
                                first_next = Some((nb_map, nb_node));
                            }
                            queue.push_back(nb.clone());
                        }
                    }
                }

                let progress = if total_tasks > 0 {
                    ((done_tasks * 100) / total_tasks) as u8
                } else if n.status == "feito" {
                    100
                } else {
                    0
                };

                computed_progress.insert(start_key, progress);

                if n.kind == "objetivo" {
                    let (next_step, next_step_ref) = if let Some((pm, pn)) = first_next {
                        proximos_passos.push(ExecNextStepItem {
                            mapa: m.id.clone(),
                            id: n.id.clone(),
                            objetivo: n.text.clone(),
                            passo: pn.text.clone(),
                            passo_mapa: pm.id.clone(),
                            passo_id: pn.id.clone(),
                        });
                        (Some(pn.text.clone()), Some(format!("{}/{}", pm.id, pn.id)))
                    } else {
                        (None, None)
                    };

                    objetivos.push(ExecObjectiveItem {
                        mapa: m.id.clone(),
                        mapa_titulo: m.title.clone(),
                        id: n.id.clone(),
                        texto: n.text.clone(),
                        area: n.area.clone(),
                        status: n.status.clone(),
                        progress,
                        due: n.due.clone(),
                        next_step,
                        next_step_ref,
                        total_tasks,
                        done_tasks,
                    });
                }
            }
        }
    }

    let sort_tasks = |list: &mut Vec<ExecTaskItem>| {
        list.sort_by(|a, b| {
            a.priority
                .cmp(&b.priority)
                .then_with(|| a.due.cmp(&b.due))
                .then_with(|| a.texto.cmp(&b.texto))
        });
    };
    sort_tasks(&mut atrasadas);
    sort_tasks(&mut hoje);
    sort_tasks(&mut semana);

    let execucao = ExecucaoFile {
        updated_at: now,
        hoje,
        atrasadas,
        semana,
        proximos_passos,
        objetivos,
        feitos_semana,
    };

    (index, execucao, computed_progress)
}

// ---------- Storage-agnostic Workspace Service ----------

pub struct WorkspaceService<'a> {
    storage: &'a dyn StorageBackend,
}

impl<'a> WorkspaceService<'a> {
    pub fn new(storage: &'a dyn StorageBackend) -> Self {
        Self { storage }
    }

    pub fn ensure_layout(&self) -> Result<(), String> {
        self.storage.ensure_dir("mapas")?;
        self.storage.ensure_dir("propostas")?;
        self.storage.ensure_dir("revisoes")?;
        if !self.storage.exists("inbox.md") {
            self.storage.write_text("inbox.md", "# Inbox MindFlux\n\n")?;
        }
        self.storage.cleanup_stale_tmp("", false);
        self.storage.cleanup_stale_tmp("mapas", true);
        Ok(())
    }

    fn unique_slug(&self, desired: &str, exclude_slug: Option<&str>) -> String {
        let base = slugify(desired);
        let mut candidate = base.clone();
        let mut counter = 2usize;
        loop {
            let is_excluded = exclude_slug.map(|e| e == candidate).unwrap_or(false);
            if is_excluded || !self.storage.exists(&format!("mapas/{}", candidate)) {
                return candidate;
            }
            candidate = format!("{}-{}", base, counter);
            counter += 1;
        }
    }

    fn normalize_map(&self, map: &mut MapFile, map_rel_dir: Option<&str>) {
        map.version = MAP_VERSION;
        if map.title.trim().is_empty() {
            map.title = "Sem título".into();
        }
        if map.created_at.trim().is_empty() {
            map.created_at = now_iso();
        }
        if map.updated_at.trim().is_empty() {
            map.updated_at = map.created_at.clone();
        }

        for node in &mut map.nodes {
            if node.id.trim().is_empty() {
                node.id = new_uid();
            }
            if node.width <= 0.0 {
                node.width = DEFAULT_NODE_WIDTH;
            }
            if node.color.trim().is_empty() {
                node.color = "#7c6af7".into();
            }
            if node.font_family.trim().is_empty() {
                node.font_family = "DM Sans".into();
            }
            if node.font_size <= 0.0 {
                node.font_size = 14.0;
            }
            node.align = normalize_align(&node.align);
            node.status = normalize_status(&node.status);
            node.kind = normalize_kind(&node.kind);
            if node.priority < 1 || node.priority > 3 {
                node.priority = 2;
            }
            if node.html.is_empty() && !node.text.is_empty() {
                node.html = escape_html(&node.text);
            }
            if node.status == "feito" && node.done_at.is_none() {
                node.done_at = Some(today_ymd());
            }
            if node.status != "feito" {
                node.done_at = None;
            }

            if let (Some(dir), Some(img)) = (map_rel_dir, node.image.clone()) {
                if img.starts_with("data:image/") {
                    if let Some((bytes, ext)) = decode_data_url_image(&img) {
                        let safe_id = safe_segment(&node.id).unwrap_or_else(|_| slugify(&node.id));
                        let rel = format!("imagens/{}.{}", safe_id, ext);
                        if self.storage.write_bytes(&format!("{}/{}", dir, rel), &bytes).is_ok() {
                            node.image = Some(rel);
                        }
                    }
                }
            }
        }

        let valid_ids: HashSet<String> = map.nodes.iter().map(|n| n.id.clone()).collect();
        map.edges
            .retain(|e| valid_ids.contains(&e.from) && valid_ids.contains(&e.to));
        populate_derived_graph_fields(map);
    }

    fn read_all_pages_for_map(&self, map_rel_dir: &str) -> HashMap<String, String> {
        let mut out = HashMap::new();
        let pages_rel = format!("{}/paginas", map_rel_dir);
        let Ok(entries) = self.storage.list_entries(&pages_rel) else {
            return out;
        };
        for entry in entries {
            if !entry.is_regular_file || !entry.name.ends_with(".md") {
                continue;
            }
            let stem = entry.name.trim_end_matches(".md").to_string();
            if let Ok(content) = self.storage.read_text(&format!("{}/{}", pages_rel, entry.name)) {
                out.insert(stem, content);
            }
        }
        out
    }

    fn cleanup_removed_node_assets(
        &self,
        map_rel_dir: &str,
        prev_nodes: &[Node],
        current_nodes: &[Node],
    ) {
        let keep_ids: HashSet<&str> = current_nodes.iter().map(|n| n.id.as_str()).collect();
        let removed_ids: HashSet<&str> = prev_nodes
            .iter()
            .map(|n| n.id.as_str())
            .filter(|id| !keep_ids.contains(id))
            .collect();
        if removed_ids.is_empty() {
            return;
        }

        for id in &removed_ids {
            if let Ok(safe_id) = safe_segment(id) {
                let page_rel = format!("{}/paginas/{}.md", map_rel_dir, safe_id);
                if self.storage.exists(&page_rel) {
                    let _ = self.storage.remove_file(&page_rel);
                }
            }
        }

        let imgs_rel = format!("{}/imagens", map_rel_dir);
        if let Ok(entries) = self.storage.list_entries(&imgs_rel) {
            for entry in entries {
                if !entry.is_regular_file {
                    continue;
                }
                if let Some(stem) = Path::new(&entry.name).file_stem().and_then(|s| s.to_str()) {
                    if removed_ids.contains(stem) {
                        let _ = self.storage.remove_file(&format!("{}/{}", imgs_rel, entry.name));
                    }
                }
            }
        }
    }

    pub fn map_mtime_ms(&self, slug: &str) -> Option<u64> {
        let safe = safe_segment(slug).ok()?;
        self.storage.mtime_ms(&format!("mapas/{}/mapa.json", safe))
    }

    pub fn wrap_loaded_map(&self, map: MapFile) -> LoadedMap {
        let mtime = self.map_mtime_ms(&map.id);
        LoadedMap {
            map,
            disk_mtime_ms: mtime,
        }
    }

    pub fn load_map(&self, slug: &str) -> Result<MapFile, String> {
        let safe = safe_segment(slug)?;
        let map_rel = format!("mapas/{}", safe);
        let raw = self.storage.read_text(&format!("{}/mapa.json", map_rel))?;
        let mut map: MapFile = serde_json::from_str(&raw)
            .map_err(|e| format!("JSON inválido em '{}/mapa.json': {}", map_rel, e))?;
        map.id = safe;
        self.normalize_map(&mut map, Some(&map_rel));
        Ok(map)
    }

    pub fn list_all_maps(&self) -> Result<Vec<MapFile>, String> {
        self.ensure_layout()?;
        let mut maps = Vec::new();
        for entry in self.storage.list_entries("mapas")? {
            if entry.is_dir
                && self
                    .storage
                    .exists(&format!("mapas/{}/mapa.json", entry.name))
            {
                if let Ok(m) = self.load_map(&entry.name) {
                    maps.push(m);
                }
            }
        }
        maps.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        Ok(maps)
    }

    pub fn save_map(&self, mut map: MapFile, rebuild_global: bool) -> Result<MapFile, String> {
        self.ensure_layout()?;
        let safe_id = safe_segment(&map.id)?;
        map.id = safe_id.clone();
        map.updated_at = now_iso();

        let map_rel = format!("mapas/{}", safe_id);
        self.storage.ensure_dir(&map_rel)?;

        if let Ok(prev_map) = self.load_map(&safe_id) {
            self.cleanup_removed_node_assets(&map_rel, &prev_map.nodes, &map.nodes);
        }

        self.normalize_map(&mut map, Some(&map_rel));

        let mut pages = self.read_all_pages_for_map(&map_rel);
        for node in &mut map.nodes {
            let page_rel = format!("paginas/{}.md", node.id);
            let full_page_rel = format!("{}/{}", map_rel, page_rel);
            if self.storage.exists(&full_page_rel) {
                node.page = Some(page_rel);
                if let Some(raw) = pages.get(&node.id).cloned() {
                    let (_, body) = split_frontmatter(&raw);
                    let synced = render_node_page(node, &body);
                    if synced != raw {
                        let _ = self.storage.write_text(&full_page_rel, &synced);
                        pages.insert(node.id.clone(), synced);
                    }
                }
            } else if node.page.is_some() {
                node.page = None;
            }
        }

        let json = serde_json::to_string_pretty(&map).map_err(|e| e.to_string())?;
        self.storage.write_text(&format!("{}/mapa.json", map_rel), &json)?;

        let md = build_mapa_md(&map, &pages);
        self.storage.write_text(&format!("{}/mapa.md", map_rel), &md)?;

        if rebuild_global {
            let _ = self.rebuild_index_and_execution();
            if let Ok(refreshed) = self.load_map(&safe_id) {
                return Ok(refreshed);
            }
        }

        Ok(map)
    }

    pub fn save_map_checked(
        &self,
        map: MapFile,
        expected_mtime_ms: Option<u64>,
        force: bool,
    ) -> Result<SaveMapResult, String> {
        self.ensure_layout()?;
        let safe_id = safe_segment(&map.id)?;
        let json_rel = format!("mapas/{}/mapa.json", safe_id);

        if !force {
            if let (Some(expected), Some(actual)) =
                (expected_mtime_ms, self.storage.mtime_ms(&json_rel))
            {
                if actual != expected {
                    let disk_map = self.load_map(&safe_id)?;
                    return Ok(SaveMapResult {
                        status: "conflict".into(),
                        map,
                        disk_map: Some(disk_map),
                        disk_mtime_ms: Some(actual),
                    });
                }
            }
        }

        let saved = self.save_map(map, true)?;
        let mtime = self.storage.mtime_ms(&json_rel);
        Ok(SaveMapResult {
            status: "saved".into(),
            map: saved,
            disk_map: None,
            disk_mtime_ms: mtime,
        })
    }

    pub fn create_map(&self, title: &str) -> Result<MapFile, String> {
        self.ensure_layout()?;
        let clean_title = if title.trim().is_empty() {
            "Novo mapa"
        } else {
            title.trim()
        };
        let slug = self.unique_slug(clean_title, None);
        let now = now_iso();
        let root_node = Node {
            id: "n1".into(),
            text: clean_title.into(),
            html: escape_html(clean_title),
            x: 380.0,
            y: 260.0,
            width: DEFAULT_NODE_WIDTH,
            color: "#7c6af7".into(),
            collapsed: false,
            font_family: "DM Sans".into(),
            font_size: 15.0,
            align: "left".into(),
            status: "ideia".into(),
            tags: Vec::new(),
            page: None,
            image: None,
            links: Vec::new(),
            kind: "ideia".into(),
            area: None,
            due: None,
            start: None,
            next: false,
            priority: 2,
            progress: None,
            done_at: None,
        };

        let map = MapFile {
            version: MAP_VERSION,
            id: slug,
            title: clean_title.into(),
            created_at: now.clone(),
            updated_at: now,
            view: MapView::default(),
            nodes: vec![root_node],
            edges: Vec::new(),
            connections: Vec::new(),
            related_to: Vec::new(),
            ai_hints: AiHints::default(),
        };
        self.save_map(map, true)
    }

    pub fn create_or_open_vida_map(&self, areas: &[String]) -> Result<MapFile, String> {
        self.ensure_layout()?;
        if self.storage.exists("mapas/vida/mapa.json") {
            return self.load_map("vida");
        }
        let now = now_iso();
        let mut nodes = vec![Node {
            id: "vida-root".into(),
            text: "Vida: Objetivos do Ano".into(),
            html: "Vida: Objetivos do Ano".into(),
            x: 100.0,
            y: 280.0,
            width: DEFAULT_NODE_WIDTH,
            color: "#7c6af7".into(),
            collapsed: false,
            font_family: "DM Sans".into(),
            font_size: 16.0,
            align: "left".into(),
            status: "decidido".into(),
            tags: vec!["vida".into()],
            page: None,
            image: None,
            links: Vec::new(),
            kind: "ideia".into(),
            area: None,
            due: None,
            start: None,
            next: false,
            priority: 1,
            progress: None,
            done_at: None,
        }];

        let palette = ["#3b82f6", "#ec4899", "#3ecf8e", "#f5a524", "#06b6d4", "#7c6af7"];
        let mut edges = Vec::new();
        let area_list: Vec<String> = if areas.is_empty() {
            default_areas()
        } else {
            areas.to_vec()
        };

        for (i, area) in area_list.iter().enumerate() {
            let id = format!("o-{}", slugify(area));
            let label = format!("Objetivo: {}", area);
            nodes.push(Node {
                id: id.clone(),
                text: label.clone(),
                html: escape_html(&label),
                x: 440.0,
                y: 60.0 + (i as f64) * 115.0,
                width: DEFAULT_NODE_WIDTH,
                color: palette[i % palette.len()].into(),
                collapsed: false,
                font_family: "DM Sans".into(),
                font_size: 14.0,
                align: "left".into(),
                status: "ideia".into(),
                tags: vec![area.clone()],
                page: None,
                image: None,
                links: Vec::new(),
                kind: "objetivo".into(),
                area: Some(area.clone()),
                due: None,
                start: None,
                next: false,
                priority: 2,
                progress: Some(0),
                done_at: None,
            });
            edges.push(Edge {
                id: new_uid(),
                from: "vida-root".into(),
                to: id,
            });
        }

        let map = MapFile {
            version: MAP_VERSION,
            id: "vida".into(),
            title: "Vida".into(),
            created_at: now.clone(),
            updated_at: now,
            view: MapView::default(),
            nodes,
            edges,
            connections: Vec::new(),
            related_to: Vec::new(),
            ai_hints: AiHints::default(),
        };
        self.save_map(map, true)
    }

    pub fn duplicate_map(&self, source_slug: &str) -> Result<MapFile, String> {
        let src = self.load_map(source_slug)?;
        let copy_title = format!("{} (cópia)", src.title);
        let new_slug = self.unique_slug(&copy_title, None);

        let src_rel = format!("mapas/{}", src.id);
        let dst_rel = format!("mapas/{}", new_slug);
        self.storage.ensure_dir(&dst_rel)?;

        for sub in ["imagens", "paginas"] {
            let s = format!("{}/{}", src_rel, sub);
            if self.storage.is_dir(&s) {
                let d = format!("{}/{}", dst_rel, sub);
                self.storage.ensure_dir(&d)?;
                for entry in self.storage.list_entries(&s)? {
                    if entry.is_regular_file {
                        if let Ok(safe_name) = safe_segment(&entry.name) {
                            if let Ok(bytes) =
                                self.storage.read_bytes(&format!("{}/{}", s, safe_name))
                            {
                                let _ = self
                                    .storage
                                    .write_bytes(&format!("{}/{}", d, safe_name), &bytes);
                            }
                        }
                    }
                }
            }
        }

        let mut copy = src;
        copy.id = new_slug;
        copy.title = copy_title;
        copy.created_at = now_iso();
        copy.updated_at = copy.created_at.clone();
        self.save_map(copy, true)
    }

    pub fn rename_map(&self, slug: &str, new_title: &str) -> Result<MapFile, String> {
        let mut map = self.load_map(slug)?;
        let clean = new_title.trim();
        if clean.is_empty() {
            return Err("Nome do mapa não pode ficar vazio.".into());
        }
        map.title = clean.into();
        self.save_map(map, true)
    }

    pub fn delete_map(&self, slug: &str) -> Result<(), String> {
        let safe = safe_segment(slug)?;
        self.storage.remove_dir_all(&format!("mapas/{}", safe))?;
        let _ = self.rebuild_index_and_execution();
        Ok(())
    }

    pub fn save_node_image(
        &self,
        map_slug: &str,
        node_id: &str,
        data_url: &str,
    ) -> Result<String, String> {
        let safe_map = safe_segment(map_slug)?;
        let safe_node = safe_segment(node_id)?;
        let (bytes, ext) = decode_data_url_image(data_url).ok_or_else(|| {
            "Formato de imagem inválido (esperado data:image/...;base64,...)".to_string()
        })?;

        let rel = format!("imagens/{}.{}", safe_node, ext);
        let map_rel = format!("mapas/{}", safe_map);
        for old_ext in ["png", "jpg", "jpeg", "webp", "gif"] {
            if old_ext != ext {
                let old_rel = format!("{}/imagens/{}.{}", map_rel, safe_node, old_ext);
                if self.storage.exists(&old_rel) {
                    let _ = self.storage.remove_file(&old_rel);
                }
            }
        }
        self.storage
            .write_bytes(&format!("{}/{}", map_rel, rel), &bytes)?;
        Ok(rel)
    }

    pub fn read_node_image_data_url(
        &self,
        map_slug: &str,
        rel_path: &str,
    ) -> Result<String, String> {
        let safe_map = safe_segment(map_slug)?;
        let safe_rel = safe_image_rel_path(rel_path)?;
        let rel_str = safe_rel.to_string_lossy().replace('\\', "/");
        let bytes = self
            .storage
            .read_bytes(&format!("mapas/{}/{}", safe_map, rel_str))?;
        let mime = match safe_rel
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("png")
            .to_lowercase()
            .as_str()
        {
            "jpg" | "jpeg" => "image/jpeg",
            "webp" => "image/webp",
            "gif" => "image/gif",
            _ => "image/png",
        };
        let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
        Ok(format!("data:{};base64,{}", mime, b64))
    }

    pub fn load_node_page(&self, map_slug: &str, node_id: &str) -> Result<NodePageData, String> {
        let safe_map = safe_segment(map_slug)?;
        let safe_node = safe_segment(node_id)?;
        let rel = format!("paginas/{}.md", safe_node);
        let full_rel = format!("mapas/{}/{}", safe_map, rel);
        if !self.storage.exists(&full_rel) {
            return Ok(NodePageData {
                map_id: safe_map.clone(),
                node_id: safe_node,
                path: rel,
                body: String::new(),
                exists: false,
                disk_mtime_ms: self.map_mtime_ms(&safe_map),
            });
        }
        let raw = self.storage.read_text(&full_rel)?;
        let (_, body) = split_frontmatter(&raw);
        Ok(NodePageData {
            map_id: safe_map.clone(),
            node_id: safe_node,
            path: rel,
            body,
            exists: true,
            disk_mtime_ms: self.map_mtime_ms(&safe_map),
        })
    }

    pub fn save_node_page(
        &self,
        map_slug: &str,
        node_id: &str,
        body: &str,
    ) -> Result<NodePageData, String> {
        let safe_map = safe_segment(map_slug)?;
        let safe_node = safe_segment(node_id)?;
        let mut map = self.load_map(&safe_map)?;
        let rel = format!("paginas/{}.md", safe_node);

        let node = map
            .nodes
            .iter_mut()
            .find(|n| n.id == safe_node)
            .ok_or_else(|| {
                format!(
                    "Caixa '{}' não encontrada no mapa '{}'",
                    safe_node, safe_map
                )
            })?;

        let rendered = render_node_page(node, body);
        self.storage
            .write_text(&format!("mapas/{}/{}", safe_map, rel), &rendered)?;

        node.page = Some(rel.clone());
        self.save_map(map, true)?;

        Ok(NodePageData {
            map_id: safe_map.clone(),
            node_id: safe_node,
            path: rel,
            body: body.to_string(),
            exists: true,
            disk_mtime_ms: self.map_mtime_ms(&safe_map),
        })
    }

    pub fn rebuild_index_and_execution(&self) -> Result<(IndexFile, ExecucaoFile), String> {
        let mut maps = self.list_all_maps()?;
        let (index, execucao, computed_progress) = compute_index_and_execution(&maps);

        for map in &mut maps {
            let mut changed = false;
            for node in &mut map.nodes {
                if let Some(&prog) = computed_progress.get(&(map.id.clone(), node.id.clone())) {
                    if node.progress != Some(prog) {
                        node.progress = Some(prog);
                        changed = true;
                    }
                }
            }
            if changed {
                let _ = self.save_map(map.clone(), false);
            }
        }

        let index_json = serde_json::to_string_pretty(&index).map_err(|e| e.to_string())?;
        self.storage.write_text("indice.json", &index_json)?;

        let exec_json = serde_json::to_string_pretty(&execucao).map_err(|e| e.to_string())?;
        self.storage.write_text("execucao.json", &exec_json)?;

        Ok((index, execucao))
    }

    fn parse_any_map_value(&self, val: &Value) -> Result<MapFile, String> {
        let now = now_iso();
        let title = val
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or("Mapa importado")
            .to_string();
        let preferred_slug = val
            .get("id")
            .and_then(|v| v.as_str())
            .filter(|s| s.len() <= 48 && !s.contains(' ') && safe_segment(s).is_ok())
            .map(slugify)
            .unwrap_or_else(|| slugify(&title));
        let slug = self.unique_slug(&preferred_slug, None);

        let created_at = value_to_iso_timestamp(val.get("createdAt"), &now);
        let updated_at = value_to_iso_timestamp(val.get("updatedAt"), &created_at);

        let view = val
            .get("view")
            .and_then(|v| serde_json::from_value::<MapView>(v.clone()).ok())
            .unwrap_or_default();

        let mut nodes = Vec::new();
        if let Some(arr) = val.get("nodes").and_then(|v| v.as_array()) {
            for item in arr {
                let id = item
                    .get("id")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string())
                    .unwrap_or_else(new_uid);
                let text = item
                    .get("text")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let html = item
                    .get("html")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| escape_html(&text));
                let tags = item
                    .get("tags")
                    .and_then(|v| v.as_array())
                    .map(|a| {
                        a.iter()
                            .filter_map(|x| x.as_str().map(|s| s.to_string()))
                            .collect()
                    })
                    .unwrap_or_default();
                let links = item
                    .get("links")
                    .and_then(|v| v.as_array())
                    .map(|a| {
                        a.iter()
                            .filter_map(|x| x.as_str().map(|s| s.to_string()))
                            .collect()
                    })
                    .unwrap_or_default();

                nodes.push(Node {
                    id,
                    text,
                    html,
                    x: item.get("x").and_then(|v| v.as_f64()).unwrap_or(100.0),
                    y: item.get("y").and_then(|v| v.as_f64()).unwrap_or(100.0),
                    width: item
                        .get("width")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(DEFAULT_NODE_WIDTH),
                    color: item
                        .get("color")
                        .and_then(|v| v.as_str())
                        .unwrap_or("#7c6af7")
                        .into(),
                    collapsed: item
                        .get("collapsed")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false),
                    font_family: item
                        .get("fontFamily")
                        .and_then(|v| v.as_str())
                        .unwrap_or("DM Sans")
                        .into(),
                    font_size: item.get("fontSize").and_then(|v| v.as_f64()).unwrap_or(14.0),
                    align: item
                        .get("align")
                        .and_then(|v| v.as_str())
                        .unwrap_or("left")
                        .into(),
                    status: item
                        .get("status")
                        .and_then(|v| v.as_str())
                        .unwrap_or("ideia")
                        .into(),
                    tags,
                    page: item.get("page").and_then(|v| v.as_str()).map(String::from),
                    image: item.get("image").and_then(|v| v.as_str()).map(String::from),
                    links,
                    kind: item
                        .get("kind")
                        .and_then(|v| v.as_str())
                        .unwrap_or("ideia")
                        .into(),
                    area: item.get("area").and_then(|v| v.as_str()).map(String::from),
                    due: item.get("due").and_then(|v| v.as_str()).map(String::from),
                    start: item.get("start").and_then(|v| v.as_str()).map(String::from),
                    next: item.get("next").and_then(|v| v.as_bool()).unwrap_or(false),
                    priority: item.get("priority").and_then(|v| v.as_u64()).unwrap_or(2) as u8,
                    progress: item
                        .get("progress")
                        .and_then(|v| v.as_u64())
                        .map(|p| p.min(100) as u8),
                    done_at: item.get("doneAt").and_then(|v| v.as_str()).map(String::from),
                });
            }
        }

        let mut edges = Vec::new();
        if let Some(arr) = val.get("edges").and_then(|v| v.as_array()) {
            for item in arr {
                if let (Some(from), Some(to)) = (
                    item.get("from").and_then(|v| v.as_str()),
                    item.get("to").and_then(|v| v.as_str()),
                ) {
                    edges.push(Edge {
                        id: item
                            .get("id")
                            .and_then(|v| v.as_str())
                            .map(String::from)
                            .unwrap_or_else(new_uid),
                        from: from.into(),
                        to: to.into(),
                    });
                }
            }
        }

        Ok(MapFile {
            version: MAP_VERSION,
            id: slug,
            title,
            created_at,
            updated_at,
            view,
            nodes,
            edges,
            connections: Vec::new(),
            related_to: Vec::new(),
            ai_hints: AiHints::default(),
        })
    }

    pub fn import_json_str(&self, raw_json: &str) -> Result<Vec<MapFile>, String> {
        self.ensure_layout()?;
        let parsed: Value =
            serde_json::from_str(raw_json).map_err(|e| format!("JSON inválido: {}", e))?;

        let items: Vec<&Value> = if let Some(arr) = parsed.get("library").and_then(|v| v.as_array())
        {
            arr.iter().collect()
        } else if let Some(arr) = parsed.get("maps").and_then(|v| v.as_array()) {
            arr.iter().collect()
        } else if let Some(arr) = parsed.as_array() {
            arr.iter().collect()
        } else if parsed.get("nodes").is_some() {
            vec![&parsed]
        } else {
            return Err("Formato JSON não reconhecido pelo MindFlux.".into());
        };

        if items.is_empty() {
            return Err("Nenhum mapa encontrado no arquivo JSON.".into());
        }

        let mut imported = Vec::new();
        for item in items {
            let map = self.parse_any_map_value(item)?;
            let saved = self.save_map(map, false)?;
            imported.push(saved);
        }
        let _ = self.rebuild_index_and_execution();
        Ok(imported)
    }

    pub fn export_portable_json(&self, map_slug: &str) -> Result<String, String> {
        let mut map = self.load_map(map_slug)?;
        for n in &mut map.nodes {
            if let Some(rel) = &n.image {
                if let Ok(data_url) = self.read_node_image_data_url(&map.id, rel) {
                    n.image = Some(data_url);
                }
            }
        }
        serde_json::to_string_pretty(&map).map_err(|e| e.to_string())
    }

    pub fn export_map_markdown(&self, map_slug: &str) -> Result<String, String> {
        let safe = safe_segment(map_slug)?;
        self.storage.read_text(&format!("mapas/{}/mapa.md", safe))
    }

    pub fn export_ics(&self) -> Result<String, String> {
        let maps = self.list_all_maps()?;
        let mut lines = vec![
            "BEGIN:VCALENDAR".to_string(),
            "VERSION:2.0".into(),
            "PRODID:-//MindFlux 2.0//PT-BR".into(),
            "CALSCALE:GREGORIAN".into(),
        ];
        let stamp = Utc::now().format("%Y%m%dT%H%M%SZ").to_string();

        let esc = |s: &str| {
            s.replace('\\', "\\\\")
                .replace(',', "\\,")
                .replace(';', "\\;")
                .replace('\n', "\\n")
        };

        for m in &maps {
            for n in &m.nodes {
                if n.status == "feito" || n.status == "fora" {
                    continue;
                }
                let Some(date_str) = n.start.as_deref().or(n.due.as_deref()) else {
                    continue;
                };
                let Some(date) = parse_ymd(date_str) else {
                    continue;
                };

                lines.push("BEGIN:VEVENT".into());
                lines.push(format!("UID:mindflux-{}-{}@local", m.id, n.id));
                lines.push(format!("DTSTAMP:{}", stamp));

                if let Some(start_raw) = &n.start {
                    if start_raw.len() >= 16 && start_raw.contains('T') {
                        let clean: String = start_raw
                            .chars()
                            .filter(|c| c.is_ascii_digit() || *c == 'T')
                            .take(15)
                            .collect();
                        let dt = if clean.len() == 13 {
                            format!("{}00", clean)
                        } else {
                            clean
                        };
                        lines.push(format!("DTSTART:{}", dt));
                    } else {
                        lines.push(format!("DTSTART;VALUE=DATE:{}", date.format("%Y%m%d")));
                    }
                } else {
                    lines.push(format!("DTSTART;VALUE=DATE:{}", date.format("%Y%m%d")));
                }

                lines.push(format!("SUMMARY:{}", esc(&n.text)));
                let desc = format!(
                    "Mapa: {} | Status: {} | Tipo: {} | Prioridade: P{}",
                    m.title, n.status, n.kind, n.priority
                );
                lines.push(format!("DESCRIPTION:{}", esc(&desc)));
                lines.push("END:VEVENT".into());
            }
        }

        lines.push("END:VCALENDAR".into());
        Ok(lines.join("\r\n"))
    }

    pub fn global_search(&self, query: &str) -> Result<Vec<SearchResult>, String> {
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return Ok(Vec::new());
        }
        let maps = self.list_all_maps()?;
        let mut results = Vec::new();

        for m in &maps {
            if m.title.to_lowercase().contains(&q) || m.id.to_lowercase().contains(&q) {
                results.push(SearchResult {
                    map_id: m.id.clone(),
                    map_title: m.title.clone(),
                    node_id: None,
                    node_text: m.title.clone(),
                    source: "map".into(),
                    snippet: format!("Mapa com {} caixa(s)", m.nodes.len()),
                });
            }

            let pages = self.read_all_pages_for_map(&format!("mapas/{}", m.id));
            for n in &m.nodes {
                if n.text.to_lowercase().contains(&q) {
                    results.push(SearchResult {
                        map_id: m.id.clone(),
                        map_title: m.title.clone(),
                        node_id: Some(n.id.clone()),
                        node_text: n.text.clone(),
                        source: "node".into(),
                        snippet: format!("[{}] {}", n.status, n.text.lines().next().unwrap_or("")),
                    });
                    continue;
                }
                if n.tags.iter().any(|t| t.to_lowercase().contains(&q)) {
                    results.push(SearchResult {
                        map_id: m.id.clone(),
                        map_title: m.title.clone(),
                        node_id: Some(n.id.clone()),
                        node_text: n.text.clone(),
                        source: "tag".into(),
                        snippet: format!("Tags: {}", n.tags.join(", ")),
                    });
                    continue;
                }
                if let Some(raw_page) = pages.get(&n.id) {
                    let (_, body) = split_frontmatter(raw_page);
                    if let Some(line) = body.lines().find(|l| l.to_lowercase().contains(&q)) {
                        results.push(SearchResult {
                            map_id: m.id.clone(),
                            map_title: m.title.clone(),
                            node_id: Some(n.id.clone()),
                            node_text: n.text.clone(),
                            source: "page".into(),
                            snippet: line.trim().chars().take(120).collect(),
                        });
                    }
                }
            }
        }

        results.truncate(80);
        Ok(results)
    }

    pub fn read_inbox(&self) -> Result<Vec<InboxItem>, String> {
        self.ensure_layout()?;
        let raw = self.storage.read_text("inbox.md").unwrap_or_default();
        let mut items = Vec::new();
        for (idx, line) in raw.lines().enumerate() {
            let trimmed = line.trim();
            let Some(rest) = trimmed.strip_prefix("- ") else {
                continue;
            };
            let rest = rest.trim();
            if rest.is_empty() {
                continue;
            }
            let (date, text) = if rest.len() >= 11
                && rest.as_bytes()[4] == b'-'
                && rest.as_bytes()[7] == b'-'
                && rest.as_bytes()[10] == b' '
            {
                (rest[..10].to_string(), rest[11..].trim().to_string())
            } else {
                (String::new(), rest.to_string())
            };
            items.push(InboxItem {
                index: idx,
                date,
                text,
                raw: line.to_string(),
            });
        }
        Ok(items)
    }

    pub fn append_inbox(&self, text: &str) -> Result<Vec<InboxItem>, String> {
        self.ensure_layout()?;
        let clean = text.trim().replace('\n', " ");
        if clean.is_empty() {
            return self.read_inbox();
        }
        let mut raw = self
            .storage
            .read_text("inbox.md")
            .unwrap_or_else(|_| "# Inbox MindFlux\n\n".into());
        if !raw.ends_with('\n') && !raw.is_empty() {
            raw.push('\n');
        }
        raw.push_str(&format!("- {} {}\n", today_ymd(), clean));
        self.storage.write_text("inbox.md", &raw)?;
        self.read_inbox()
    }

    pub fn remove_inbox_line(&self, line_index: usize) -> Result<Vec<InboxItem>, String> {
        self.ensure_layout()?;
        let raw = self.storage.read_text("inbox.md").unwrap_or_default();
        let kept: Vec<&str> = raw
            .lines()
            .enumerate()
            .filter(|(i, _)| *i != line_index)
            .map(|(_, l)| l)
            .collect();
        let mut next = kept.join("\n");
        if !next.ends_with('\n') {
            next.push('\n');
        }
        self.storage.write_text("inbox.md", &next)?;
        self.read_inbox()
    }

    pub fn list_proposals(&self) -> Result<Vec<ProposalSummary>, String> {
        self.ensure_layout()?;
        let mut out = Vec::new();
        for entry in self.storage.list_entries("propostas")? {
            if !entry.is_dir {
                continue;
            }
            let slug = entry.name;
            let json_rel = format!("propostas/{}/mapa.json", slug);
            if !self.storage.exists(&json_rel) {
                continue;
            }
            let Ok(raw_json) = self.storage.read_text(&json_rel) else {
                continue;
            };
            let Ok(val) = serde_json::from_str::<Value>(&raw_json) else {
                continue;
            };
            let title = val
                .get("title")
                .and_then(|v| v.as_str())
                .unwrap_or(&slug)
                .to_string();
            let node_count = val
                .get("nodes")
                .and_then(|v| v.as_array())
                .map(|a| a.len())
                .unwrap_or(0);
            let edge_count = val
                .get("edges")
                .and_then(|v| v.as_array())
                .map(|a| a.len())
                .unwrap_or(0);
            let updated_at = value_to_iso_timestamp(val.get("updatedAt"), &now_iso());
            let markdown_preview = self
                .storage
                .read_text(&format!("propostas/{}/mapa.md", slug))
                .unwrap_or_else(|_| {
                    format!(
                        "# {}\n\n({} caixas, {} ligações)",
                        title, node_count, edge_count
                    )
                });

            out.push(ProposalSummary {
                slug,
                title,
                node_count,
                edge_count,
                updated_at,
                markdown_preview,
            });
        }
        out.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        Ok(out)
    }

    pub fn accept_proposal_as_new(&self, prop_slug: &str) -> Result<MapFile, String> {
        let safe = safe_segment(prop_slug)?;
        let prop_rel = format!("propostas/{}", safe);
        let raw_json = self.storage.read_text(&format!("{}/mapa.json", prop_rel))?;
        let val: Value = serde_json::from_str(&raw_json).map_err(|e| e.to_string())?;
        let map = self.parse_any_map_value(&val)?;
        let dst_rel = format!("mapas/{}", map.id);
        self.storage.ensure_dir(&dst_rel)?;

        for sub in ["imagens", "paginas"] {
            let s = format!("{}/{}", prop_rel, sub);
            if self.storage.is_dir(&s) {
                let d = format!("{}/{}", dst_rel, sub);
                self.storage.ensure_dir(&d)?;
                for entry in self.storage.list_entries(&s)? {
                    if entry.is_regular_file {
                        if let Ok(safe_name) = safe_segment(&entry.name) {
                            if let Ok(bytes) =
                                self.storage.read_bytes(&format!("{}/{}", s, safe_name))
                            {
                                let _ = self
                                    .storage
                                    .write_bytes(&format!("{}/{}", d, safe_name), &bytes);
                            }
                        }
                    }
                }
            }
        }

        let saved = self.save_map(map, true)?;
        let _ = self.storage.remove_dir_all(&prop_rel);
        Ok(saved)
    }

    pub fn merge_proposal_into_map(
        &self,
        prop_slug: &str,
        target_map_slug: &str,
    ) -> Result<MapFile, String> {
        let safe_prop = safe_segment(prop_slug)?;
        let prop_rel = format!("propostas/{}", safe_prop);
        let raw_json = self.storage.read_text(&format!("{}/mapa.json", prop_rel))?;
        let val: Value = serde_json::from_str(&raw_json).map_err(|e| e.to_string())?;
        let mut incoming = self.parse_any_map_value(&val)?;
        let mut target = self.load_map(target_map_slug)?;

        let max_y = target.nodes.iter().map(|n| n.y).fold(0.0f64, f64::max);
        let y_offset = if target.nodes.is_empty() {
            0.0
        } else {
            max_y + 220.0
        };
        let min_in_y = incoming
            .nodes
            .iter()
            .map(|n| n.y)
            .fold(f64::INFINITY, f64::min);
        let shift_y = if min_in_y.is_finite() {
            y_offset - min_in_y
        } else {
            0.0
        };

        let mut id_map: HashMap<String, String> = HashMap::new();
        let dst_rel = format!("mapas/{}", target.id);
        for node in &mut incoming.nodes {
            let old_id = node.id.clone();
            let new_id = new_uid();
            id_map.insert(old_id.clone(), new_id.clone());
            node.id = new_id.clone();
            node.y += shift_y;

            if let Ok(safe_old) = safe_segment(&old_id) {
                let src_page = format!("{}/paginas/{}.md", prop_rel, safe_old);
                if self.storage.is_regular_file(&src_page) {
                    if let Ok(raw_page) = self.storage.read_text(&src_page) {
                        let (_, body) = split_frontmatter(&raw_page);
                        let dst_page = format!("{}/paginas/{}.md", dst_rel, new_id);
                        let _ = self
                            .storage
                            .write_text(&dst_page, &render_node_page(node, &body));
                        node.page = Some(format!("paginas/{}.md", new_id));
                    }
                }
            }

            if let Some(img_rel) = node.image.clone() {
                match safe_image_rel_path(&img_rel) {
                    Ok(safe_rel) => {
                        let safe_rel_str = safe_rel.to_string_lossy().replace('\\', "/");
                        let src_img = format!("{}/{}", prop_rel, safe_rel_str);
                        if self.storage.is_regular_file(&src_img) {
                            let ext = safe_rel
                                .extension()
                                .and_then(|e| e.to_str())
                                .unwrap_or("png");
                            let new_rel = format!("imagens/{}.{}", new_id, ext);
                            if let Ok(bytes) = self.storage.read_bytes(&src_img) {
                                if self
                                    .storage
                                    .write_bytes(&format!("{}/{}", dst_rel, new_rel), &bytes)
                                    .is_ok()
                                {
                                    node.image = Some(new_rel);
                                }
                            }
                        } else {
                            node.image = None;
                        }
                    }
                    Err(_) => {
                        node.image = None;
                    }
                }
            }
        }

        for edge in &mut incoming.edges {
            edge.id = new_uid();
            if let Some(f) = id_map.get(&edge.from) {
                edge.from = f.clone();
            }
            if let Some(t) = id_map.get(&edge.to) {
                edge.to = t.clone();
            }
        }

        target.nodes.extend(incoming.nodes);
        target.edges.extend(incoming.edges);

        let saved = self.save_map(target, true)?;
        let _ = self.storage.remove_dir_all(&prop_rel);
        Ok(saved)
    }

    pub fn discard_proposal(&self, prop_slug: &str) -> Result<(), String> {
        let safe = safe_segment(prop_slug)?;
        self.storage.remove_dir_all(&format!("propostas/{}", safe))
    }

    pub fn save_weekly_review(&self, payload: &WeeklyReviewPayload) -> Result<String, String> {
        self.ensure_layout()?;
        let date = if payload.date.trim().is_empty() {
            today_ymd()
        } else {
            safe_segment(&payload.date)?
        };
        let rel = format!("revisoes/{}.md", date);
        let mut lines = vec![
            format!("# Revisão Semanal ({})", date),
            String::new(),
            format!("- **Gerado em:** {}", now_iso()),
            format!("- **Itens do Inbox processados:** {}", payload.inbox_processed),
            String::new(),
            "## Prioridades da Semana".into(),
            String::new(),
        ];
        if payload.priorities.is_empty() {
            lines.push("_Nenhuma prioridade registrada._".into());
        } else {
            for p in &payload.priorities {
                if !p.trim().is_empty() {
                    lines.push(format!("- [ ] {}", p.trim()));
                }
            }
        }
        lines.push(String::new());

        if !payload.objectives_without_next.is_empty() {
            lines.push("## Objetivos sem próximo passo (atenção)".into());
            lines.push(String::new());
            for o in &payload.objectives_without_next {
                lines.push(format!("- {}", o));
            }
            lines.push(String::new());
        }

        if !payload.stalled_moved.is_empty() {
            lines.push("## Itens destravados / movidos".into());
            lines.push(String::new());
            for s in &payload.stalled_moved {
                lines.push(format!("- {}", s));
            }
            lines.push(String::new());
        }

        if !payload.notes.trim().is_empty() {
            lines.push("## Notas da Revisão".into());
            lines.push(String::new());
            lines.push(payload.notes.trim().to_string());
            lines.push(String::new());
        }

        self.storage.write_text(&rel, &lines.join("\n"))?;
        Ok(rel)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn full_lifecycle_save_pages_search_inbox_proposals_and_execucao() {
        let dir = tempdir().unwrap();
        let storage = LocalFsStorage::new(dir.path());
        let svc = WorkspaceService::new(&storage);

        let mut vida = svc.create_or_open_vida_map(&default_areas()).unwrap();
        assert_eq!(vida.id, "vida");
        assert!(storage.exists("mapas/vida/mapa.json"));
        assert!(storage.exists("mapas/vida/mapa.md"));

        let mut proj = svc.create_map("Sistema em Rust").unwrap();
        assert_eq!(proj.id, "sistema-em-rust");

        vida.nodes[1].links.push("sistema-em-rust/n1".into());
        svc.save_map(vida, true).unwrap();

        proj.nodes[0].kind = "projeto".into();
        proj.nodes.push(Node {
            id: "t1".into(),
            text: "Configurar storage".into(),
            html: "Configurar storage".into(),
            x: 600.0,
            y: 200.0,
            width: 240.0,
            color: "#3ecf8e".into(),
            collapsed: false,
            font_family: "DM Sans".into(),
            font_size: 14.0,
            align: "left".into(),
            status: "feito".into(),
            tags: vec!["rust".into()],
            page: None,
            image: None,
            links: vec![],
            kind: "tarefa".into(),
            area: Some("trabalho".into()),
            due: Some(today_ymd()),
            start: None,
            next: false,
            priority: 1,
            progress: None,
            done_at: Some(today_ymd()),
        });
        proj.nodes.push(Node {
            id: "t2".into(),
            text: "Publicar release".into(),
            html: "Publicar release".into(),
            x: 600.0,
            y: 340.0,
            width: 240.0,
            color: "#f5a524".into(),
            collapsed: false,
            font_family: "DM Sans".into(),
            font_size: 14.0,
            align: "left".into(),
            status: "fazendo".into(),
            tags: vec!["release".into()],
            page: None,
            image: None,
            links: vec![],
            kind: "tarefa".into(),
            area: Some("trabalho".into()),
            due: Some(today_ymd()),
            start: None,
            next: true,
            priority: 1,
            progress: None,
            done_at: None,
        });
        proj.edges.push(Edge {
            id: "e1".into(),
            from: "n1".into(),
            to: "t1".into(),
        });
        proj.edges.push(Edge {
            id: "e2".into(),
            from: "n1".into(),
            to: "t2".into(),
        });
        svc.save_map(proj, true).unwrap();

        svc.save_node_page("sistema-em-rust", "n1", "Decisão arquitetural Tauri 2")
            .unwrap();
        let hits = svc.global_search("Tauri 2").unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].source, "page");

        let exec_raw = storage.read_text("execucao.json").unwrap();
        assert!(!exec_raw.contains('\r'), "Expected portable LF endings");
        let exec: ExecucaoFile = serde_json::from_str(&exec_raw).unwrap();
        let obj = exec.objetivos.iter().find(|o| o.id == "o-trabalho").unwrap();
        assert_eq!(obj.progress, 50);
        assert_eq!(obj.next_step.as_deref(), Some("Publicar release"));
        assert_eq!(exec.hoje.len(), 1);

        let tiny_png_b64 = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
        let v3 = serde_json::json!({
            "app": "MindFlux",
            "version": 3,
            "maps": [{
                "id": "legacy-1",
                "title": "Legado v3",
                "createdAt": 1700000000000i64,
                "nodes": [{
                    "id": "old1",
                    "x": 10, "y": 20,
                    "text": "Com print",
                    "image": tiny_png_b64
                }],
                "edges": []
            }]
        });
        let imported = svc.import_json_str(&v3.to_string()).unwrap();
        assert_eq!(imported.len(), 1);
        assert_eq!(imported[0].nodes[0].image.as_deref(), Some("imagens/old1.png"));
        assert!(storage.exists(&format!("mapas/{}/imagens/old1.png", imported[0].id)));

        let items = svc.append_inbox("Nova ideia de livro").unwrap();
        assert_eq!(items.len(), 1);
        let ics = svc.export_ics().unwrap();
        assert!(ics.contains("BEGIN:VEVENT"));
        assert!(ics.contains("Publicar release"));
    }

    #[test]
    fn merge_proposal_blocks_image_path_traversal_and_absolute_paths() {
        let dir = tempdir().unwrap();
        let storage = LocalFsStorage::new(dir.path());
        let svc = WorkspaceService::new(&storage);
        let target = svc.create_map("Destino").unwrap();

        fs::write(dir.path().join("secret.txt"), "top-secret").unwrap();

        let prop_dir = dir.path().join("propostas/maliciosa");
        fs::create_dir_all(&prop_dir).unwrap();
        let prop_json = serde_json::json!({
            "version": 4,
            "id": "maliciosa",
            "title": "Proposta suspeita",
            "nodes": [
                { "id": "p1", "text": "Traversal", "image": "../../secret.txt" },
                { "id": "p2", "text": "Absoluto", "image": "C:\\Windows\\win.ini" }
            ],
            "edges": []
        });
        fs::write(prop_dir.join("mapa.json"), prop_json.to_string()).unwrap();

        let merged = svc.merge_proposal_into_map("maliciosa", &target.id).unwrap();
        assert_eq!(merged.nodes.len(), 3);
        assert!(merged.nodes.iter().all(|n| n.image.is_none()));
    }

    #[test]
    fn detects_external_edit_conflict_and_merges_safely() {
        let dir = tempdir().unwrap();
        let storage = LocalFsStorage::new(dir.path());
        let svc = WorkspaceService::new(&storage);

        let mut local = svc.create_map("Projeto Drive").unwrap();
        let initial_mtime = svc.map_mtime_ms(&local.id).unwrap();

        let mut disk = svc.load_map(&local.id).unwrap();
        let mut blue_node = disk.nodes[0].clone();
        blue_node.id = "blue1".into();
        blue_node.text = "Sugestão do Blue".into();
        disk.nodes.push(blue_node);
        svc.save_map(disk, false).unwrap();

        let json_path = dir.path().join("mapas").join(&local.id).join("mapa.json");
        let future = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
        fs::OpenOptions::new()
            .write(true)
            .open(&json_path)
            .unwrap()
            .set_modified(future)
            .unwrap();

        let mut local_node = local.nodes[0].clone();
        local_node.id = "local1".into();
        local_node.text = "Nota local".into();
        local.nodes.push(local_node);

        let res = svc
            .save_map_checked(local.clone(), Some(initial_mtime), false)
            .unwrap();
        assert_eq!(res.status, "conflict");
        let disk_ver = res.disk_map.unwrap();
        assert!(disk_ver.nodes.iter().any(|n| n.id == "blue1"));
        assert!(!disk_ver.nodes.iter().any(|n| n.id == "local1"));

        let merged = merge_external_maps(&local, &disk_ver);
        assert!(merged.nodes.iter().any(|n| n.id == "blue1"));
        assert!(merged.nodes.iter().any(|n| n.id == "local1"));
    }

    #[test]
    fn cleanup_node_assets_persists_progress_excludes_vida_root_and_utc_ics() {
        let dir = tempdir().unwrap();
        let storage = LocalFsStorage::new(dir.path());
        let svc = WorkspaceService::new(&storage);

        let mut vida = svc.create_or_open_vida_map(&default_areas()).unwrap();
        let mut proj = svc.create_map("App").unwrap();
        vida.nodes[1].links.push("app/n1".into());
        svc.save_map(vida, true).unwrap();

        proj.nodes[0].kind = "projeto".into();
        let mut t1 = proj.nodes[0].clone();
        t1.id = "t1".into();
        t1.kind = "tarefa".into();
        t1.status = "feito".into();
        t1.due = Some(today_ymd());
        let mut t2 = t1.clone();
        t2.id = "t2".into();
        t2.status = "fazendo".into();
        proj.nodes.push(t1);
        proj.nodes.push(t2);
        proj.edges.push(Edge {
            id: "e1".into(),
            from: "n1".into(),
            to: "t1".into(),
        });
        proj.edges.push(Edge {
            id: "e2".into(),
            from: "n1".into(),
            to: "t2".into(),
        });
        svc.save_map(proj, true).unwrap();

        let exec: ExecucaoFile =
            serde_json::from_str(&storage.read_text("execucao.json").unwrap()).unwrap();
        assert!(!exec.objetivos.iter().any(|o| o.id == "vida-root"));

        let vida_disk = svc.load_map("vida").unwrap();
        let obj_node = vida_disk.nodes.iter().find(|n| n.id == "o-trabalho").unwrap();
        assert_eq!(obj_node.progress, Some(50));
        let app_disk = svc.load_map("app").unwrap();
        assert_eq!(app_disk.nodes[0].progress, Some(50));

        let ics = svc.export_ics().unwrap();
        let dtstamp_line = ics.lines().find(|l| l.starts_with("DTSTAMP:")).unwrap();
        assert!(dtstamp_line.ends_with('Z'));

        let tiny_png = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
        svc.save_node_page("app", "t2", "Página temporária").unwrap();
        svc.save_node_image("app", "t2", tiny_png).unwrap();
        assert!(storage.exists("mapas/app/paginas/t2.md"));
        assert!(storage.exists("mapas/app/imagens/t2.png"));

        let mut app_after = svc.load_map("app").unwrap();
        app_after.nodes.retain(|n| n.id != "t2");
        svc.save_map(app_after, true).unwrap();
        assert!(!storage.exists("mapas/app/paginas/t2.md"));
        assert!(!storage.exists("mapas/app/imagens/t2.png"));
    }
}
