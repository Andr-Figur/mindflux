use crate::fs_utils::{
    atomic_write_bytes, atomic_write_str, cleanup_stale_tmp_files, file_mtime_ms, now_iso,
    safe_image_rel_path, safe_segment, slugify, today_ymd,
};
use crate::markdown::{build_mapa_md, render_node_page, split_frontmatter};
use crate::models::*;
use base64::Engine;
use chrono::{DateTime, Duration, Local, NaiveDate, TimeZone, Utc};
use directories::ProjectDirs;
use serde_json::Value;
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use uuid::Uuid;

pub fn config_path() -> PathBuf {
    if let Some(proj) = ProjectDirs::from("com", "andrefigur", "MindFlux") {
        proj.config_dir().join("config.json")
    } else {
        PathBuf::from("mindflux-config.json")
    }
}

pub fn detect_suggested_drive_path() -> Option<String> {
    let candidates = [
        r"G:\Meu Drive\MindFlux",
        r"G:\My Drive\MindFlux",
    ];
    for c in candidates {
        if Path::new(c).exists() {
            return Some(c.to_string());
        }
    }
    if Path::new(r"G:\Meu Drive").exists() {
        return Some(r"G:\Meu Drive\MindFlux".to_string());
    }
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
    let Some(dir) = &cfg.workspace_dir else {
        return WorkspaceStatus {
            configured: false,
            accessible: false,
            path: None,
            suggested_drive_path: suggested,
            error: None,
        };
    };

    let p = Path::new(dir);
    if !p.exists() {
        // If parent exists (e.g. G:\Meu Drive exists, MindFlux subfolder doesn't yet), try creating it
        if let Some(parent) = p.parent() {
            if parent.exists() {
                if fs::create_dir_all(p).is_ok() {
                    let _ = ensure_workspace_layout(p);
                    return WorkspaceStatus {
                        configured: true,
                        accessible: true,
                        path: Some(dir.clone()),
                        suggested_drive_path: suggested,
                        error: None,
                    };
                }
            }
        }
        return WorkspaceStatus {
            configured: true,
            accessible: false,
            path: Some(dir.clone()),
            suggested_drive_path: suggested,
            error: Some(format!(
                "A pasta '{}' não está acessível no momento (o Google Drive já terminou de montar?).",
                dir
            )),
        };
    }

    match ensure_workspace_layout(p) {
        Ok(()) => WorkspaceStatus {
            configured: true,
            accessible: true,
            path: Some(dir.clone()),
            suggested_drive_path: suggested,
            error: None,
        },
        Err(e) => WorkspaceStatus {
            configured: true,
            accessible: false,
            path: Some(dir.clone()),
            suggested_drive_path: suggested,
            error: Some(e),
        },
    }
}

pub fn ensure_workspace_layout(root: &Path) -> Result<(), String> {
    fs::create_dir_all(root.join("mapas")).map_err(|e| e.to_string())?;
    fs::create_dir_all(root.join("propostas")).map_err(|e| e.to_string())?;
    fs::create_dir_all(root.join("revisoes")).map_err(|e| e.to_string())?;
    let inbox = root.join("inbox.md");
    if !inbox.exists() {
        atomic_write_str(&inbox, "# Inbox MindFlux\n\n")?;
    }
    cleanup_stale_tmp_files(root, false);
    cleanup_stale_tmp_files(&root.join("mapas"), true);
    Ok(())
}

pub fn active_workspace_dir() -> Result<PathBuf, String> {
    let cfg = load_config();
    let dir = cfg
        .workspace_dir
        .ok_or_else(|| "Nenhuma pasta do MindFlux configurada ainda.".to_string())?;
    let p = PathBuf::from(&dir);
    if !p.exists() {
        return Err(format!("Pasta do MindFlux inacessível: {}", dir));
    }
    ensure_workspace_layout(&p)?;
    Ok(p)
}

fn new_uid() -> String {
    Uuid::new_v4().to_string()
}

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn unique_slug(mapas_dir: &Path, desired: &str, exclude_slug: Option<&str>) -> String {
    let base = slugify(desired);
    let mut candidate = base.clone();
    let mut counter = 2usize;
    loop {
        let is_excluded = exclude_slug.map(|e| e == candidate).unwrap_or(false);
        if is_excluded || !mapas_dir.join(&candidate).exists() {
            return candidate;
        }
        candidate = format!("{}-{}", base, counter);
        counter += 1;
    }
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

pub fn normalize_map(map: &mut MapFile, map_dir: Option<&Path>) {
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

        // Extract any inline base64 data URL image to `imagens/<id>.<ext>`
        if let (Some(dir), Some(img)) = (map_dir, node.image.clone()) {
            if img.starts_with("data:image/") {
                if let Some((bytes, ext)) = decode_data_url_image(&img) {
                    let safe_id = safe_segment(&node.id).unwrap_or_else(|_| slugify(&node.id));
                    let rel = format!("imagens/{}.{}", safe_id, ext);
                    let dest = dir.join(&rel);
                    if atomic_write_bytes(&dest, &bytes).is_ok() {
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

fn read_all_pages_for_map(map_dir: &Path) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let pages_dir = map_dir.join("paginas");
    let Ok(entries) = fs::read_dir(&pages_dir) else {
        return out;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.extension().and_then(|e| e.to_str()) == Some("md") {
            if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
                if let Ok(content) = fs::read_to_string(&p) {
                    out.insert(stem.to_string(), content);
                }
            }
        }
    }
    out
}

pub fn map_mtime_ms(root: &Path, slug: &str) -> Option<u64> {
    let safe = safe_segment(slug).ok()?;
    file_mtime_ms(&root.join("mapas").join(safe).join("mapa.json"))
}

pub fn wrap_loaded_map(root: &Path, map: MapFile) -> LoadedMap {
    let mtime = map_mtime_ms(root, &map.id);
    LoadedMap {
        map,
        disk_mtime_ms: mtime,
    }
}

pub fn save_map_checked_in_dir(
    root: &Path,
    map: MapFile,
    expected_mtime_ms: Option<u64>,
    force: bool,
) -> Result<SaveMapResult, String> {
    ensure_workspace_layout(root)?;
    let safe_id = safe_segment(&map.id)?;
    let json_path = root.join("mapas").join(&safe_id).join("mapa.json");

    if !force {
        if let (Some(expected), Some(actual)) = (expected_mtime_ms, file_mtime_ms(&json_path)) {
            if actual != expected {
                let disk_map = load_map_from_dir(root, &safe_id)?;
                return Ok(SaveMapResult {
                    status: "conflict".into(),
                    map,
                    disk_map: Some(disk_map),
                    disk_mtime_ms: Some(actual),
                });
            }
        }
    }

    let saved = save_map_in_dir(root, map, true)?;
    let mtime = file_mtime_ms(&json_path);
    Ok(SaveMapResult {
        status: "saved".into(),
        map: saved,
        disk_map: None,
        disk_mtime_ms: mtime,
    })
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
            // Combine tags and links as union so neither side loses references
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
            // Keep local spatial layout & rich formatting edits while preserving external additions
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

pub fn load_map_from_dir(root: &Path, slug: &str) -> Result<MapFile, String> {
    let safe = safe_segment(slug)?;
    let map_dir = root.join("mapas").join(&safe);
    let json_path = map_dir.join("mapa.json");
    let raw = fs::read_to_string(&json_path)
        .map_err(|e| format!("Não foi possível ler '{}': {}", json_path.display(), e))?;
    let mut map: MapFile = serde_json::from_str(&raw)
        .map_err(|e| format!("JSON inválido em '{}': {}", json_path.display(), e))?;
    map.id = safe;
    normalize_map(&mut map, Some(&map_dir));
    Ok(map)
}

pub fn list_all_maps_in_dir(root: &Path) -> Result<Vec<MapFile>, String> {
    ensure_workspace_layout(root)?;
    let mapas_dir = root.join("mapas");
    let mut maps = Vec::new();
    let entries = fs::read_dir(&mapas_dir).map_err(|e| e.to_string())?;
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() && p.join("mapa.json").exists() {
            if let Some(slug) = p.file_name().and_then(|n| n.to_str()) {
                if let Ok(m) = load_map_from_dir(root, slug) {
                    maps.push(m);
                }
            }
        }
    }
    maps.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
    Ok(maps)
}

fn cleanup_removed_node_assets(map_dir: &Path, prev_nodes: &[Node], current_nodes: &[Node]) {
    let keep_ids: HashSet<&str> = current_nodes.iter().map(|n| n.id.as_str()).collect();
    let removed_ids: HashSet<&str> = prev_nodes
        .iter()
        .map(|n| n.id.as_str())
        .filter(|id| !keep_ids.contains(id))
        .collect();
    if removed_ids.is_empty() {
        return;
    }

    let pages_dir = map_dir.join("paginas");
    let images_dir = map_dir.join("imagens");

    for id in &removed_ids {
        if let Ok(safe_id) = safe_segment(id) {
            let page_file = pages_dir.join(format!("{}.md", safe_id));
            if page_file.exists() {
                let _ = fs::remove_file(&page_file);
            }
        }
    }

    if let Ok(entries) = fs::read_dir(&images_dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_file() {
                if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
                    if removed_ids.contains(stem) {
                        let _ = fs::remove_file(&p);
                    }
                }
            }
        }
    }
}

pub fn save_map_in_dir(root: &Path, mut map: MapFile, rebuild_global: bool) -> Result<MapFile, String> {
    ensure_workspace_layout(root)?;
    let safe_id = safe_segment(&map.id)?;
    map.id = safe_id.clone();
    map.updated_at = now_iso();

    let map_dir = root.join("mapas").join(&safe_id);
    fs::create_dir_all(&map_dir).map_err(|e| e.to_string())?;

    // Clean up paginas/<id>.md and imagens/<id>.* for nodes deleted since previous save
    if let Ok(prev_map) = load_map_from_dir(root, &safe_id) {
        cleanup_removed_node_assets(&map_dir, &prev_map.nodes, &map.nodes);
    }

    normalize_map(&mut map, Some(&map_dir));

    // Sync frontmatter on existing pages (mapa.json is source of truth per spec section 5)
    let mut pages = read_all_pages_for_map(&map_dir);
    for node in &mut map.nodes {
        let page_rel = format!("paginas/{}.md", node.id);
        let page_file = map_dir.join(&page_rel);
        if page_file.exists() {
            node.page = Some(page_rel);
            if let Some(raw) = pages.get(&node.id).cloned() {
                let (_, body) = split_frontmatter(&raw);
                let synced = render_node_page(node, &body);
                if synced != raw {
                    let _ = atomic_write_str(&page_file, &synced);
                    pages.insert(node.id.clone(), synced);
                }
            }
        } else if node.page.is_some() {
            node.page = None;
        }
    }

    let json = serde_json::to_string_pretty(&map).map_err(|e| e.to_string())?;
    atomic_write_str(&map_dir.join("mapa.json"), &json)?;

    let md = build_mapa_md(&map, &pages);
    atomic_write_str(&map_dir.join("mapa.md"), &md)?;

    if rebuild_global {
        let _ = rebuild_index_and_execution(root);
        // Reload if rebuild updated computed `progress` fields on this map
        if let Ok(refreshed) = load_map_from_dir(root, &safe_id) {
            return Ok(refreshed);
        }
    }

    Ok(map)
}

pub fn create_map_in_dir(root: &Path, title: &str) -> Result<MapFile, String> {
    ensure_workspace_layout(root)?;
    let mapas_dir = root.join("mapas");
    let clean_title = if title.trim().is_empty() {
        "Novo mapa"
    } else {
        title.trim()
    };
    let slug = unique_slug(&mapas_dir, clean_title, None);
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
    save_map_in_dir(root, map, true)
}

pub fn create_or_open_vida_map(root: &Path, areas: &[String]) -> Result<MapFile, String> {
    ensure_workspace_layout(root)?;
    if root.join("mapas").join("vida").join("mapa.json").exists() {
        return load_map_from_dir(root, "vida");
    }
    let now = now_iso();
    let mut nodes = vec![Node {
        id: "vida-root".into(),
        text: "Vida — Objetivos do Ano".into(),
        html: "Vida — Objetivos do Ano".into(),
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
    save_map_in_dir(root, map, true)
}

pub fn duplicate_map_in_dir(root: &Path, source_slug: &str) -> Result<MapFile, String> {
    let src = load_map_from_dir(root, source_slug)?;
    let mapas_dir = root.join("mapas");
    let copy_title = format!("{} (cópia)", src.title);
    let new_slug = unique_slug(&mapas_dir, &copy_title, None);

    let src_dir = mapas_dir.join(&src.id);
    let dst_dir = mapas_dir.join(&new_slug);
    fs::create_dir_all(&dst_dir).map_err(|e| e.to_string())?;

    // Copy imagens/ and paginas/
    for sub in ["imagens", "paginas"] {
        let s = src_dir.join(sub);
        if s.is_dir() {
            let d = dst_dir.join(sub);
            fs::create_dir_all(&d).map_err(|e| e.to_string())?;
            if let Ok(entries) = fs::read_dir(&s) {
                for entry in entries.flatten() {
                    if entry.path().is_file() {
                        let _ = fs::copy(entry.path(), d.join(entry.file_name()));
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
    save_map_in_dir(root, copy, true)
}

pub fn rename_map_in_dir(root: &Path, slug: &str, new_title: &str) -> Result<MapFile, String> {
    let mut map = load_map_from_dir(root, slug)?;
    let clean = new_title.trim();
    if clean.is_empty() {
        return Err("Nome do mapa não pode ficar vazio.".into());
    }
    map.title = clean.into();
    save_map_in_dir(root, map, true)
}

pub fn delete_map_in_dir(root: &Path, slug: &str) -> Result<(), String> {
    let safe = safe_segment(slug)?;
    let dir = root.join("mapas").join(&safe);
    if dir.exists() {
        fs::remove_dir_all(&dir).map_err(|e| format!("Falha ao apagar '{}': {}", dir.display(), e))?;
    }
    let _ = rebuild_index_and_execution(root);
    Ok(())
}

// ---------- Images ----------

pub fn save_node_image_in_dir(
    root: &Path,
    map_slug: &str,
    node_id: &str,
    data_url: &str,
) -> Result<String, String> {
    let safe_map = safe_segment(map_slug)?;
    let safe_node = safe_segment(node_id)?;
    let (bytes, ext) = decode_data_url_image(data_url)
        .ok_or_else(|| "Formato de imagem inválido (esperado data:image/...;base64,...)".to_string())?;

    let rel = format!("imagens/{}.{}", safe_node, ext);
    let map_dir = root.join("mapas").join(&safe_map);
    // Remove previous extensions for this node to keep imagens/ clean
    for old_ext in ["png", "jpg", "jpeg", "webp", "gif"] {
        if old_ext != ext {
            let old_file = map_dir.join("imagens").join(format!("{}.{}", safe_node, old_ext));
            if old_file.exists() {
                let _ = fs::remove_file(old_file);
            }
        }
    }
    atomic_write_bytes(&map_dir.join(&rel), &bytes)?;
    Ok(rel)
}

pub fn read_node_image_data_url(
    root: &Path,
    map_slug: &str,
    rel_path: &str,
) -> Result<String, String> {
    let safe_map = safe_segment(map_slug)?;
    let safe_rel = safe_image_rel_path(rel_path)?;
    let path = root.join("mapas").join(&safe_map).join(&safe_rel);
    let bytes = fs::read(&path)
        .map_err(|e| format!("Imagem não encontrada '{}': {}", path.display(), e))?;
    let mime = match path.extension().and_then(|e| e.to_str()).unwrap_or("png").to_lowercase().as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        _ => "image/png",
    };
    let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
    Ok(format!("data:{};base64,{}", mime, b64))
}

// ---------- Node Markdown Pages ----------

pub fn load_node_page_in_dir(
    root: &Path,
    map_slug: &str,
    node_id: &str,
) -> Result<NodePageData, String> {
    let safe_map = safe_segment(map_slug)?;
    let safe_node = safe_segment(node_id)?;
    let rel = format!("paginas/{}.md", safe_node);
    let full = root.join("mapas").join(&safe_map).join(&rel);
    if !full.exists() {
        return Ok(NodePageData {
            map_id: safe_map.clone(),
            node_id: safe_node,
            path: rel,
            body: String::new(),
            exists: false,
            disk_mtime_ms: map_mtime_ms(root, &safe_map),
        });
    }
    let raw = fs::read_to_string(&full).map_err(|e| e.to_string())?;
    let (_, body) = split_frontmatter(&raw);
    Ok(NodePageData {
        map_id: safe_map.clone(),
        node_id: safe_node,
        path: rel,
        body,
        exists: true,
        disk_mtime_ms: map_mtime_ms(root, &safe_map),
    })
}

pub fn save_node_page_in_dir(
    root: &Path,
    map_slug: &str,
    node_id: &str,
    body: &str,
) -> Result<NodePageData, String> {
    let safe_map = safe_segment(map_slug)?;
    let safe_node = safe_segment(node_id)?;
    let mut map = load_map_from_dir(root, &safe_map)?;
    let rel = format!("paginas/{}.md", safe_node);

    let node = map
        .nodes
        .iter_mut()
        .find(|n| n.id == safe_node)
        .ok_or_else(|| format!("Caixa '{}' não encontrada no mapa '{}'", safe_node, safe_map))?;

    let rendered = render_node_page(node, body);
    let full = root.join("mapas").join(&safe_map).join(&rel);
    atomic_write_str(&full, &rendered)?;

    node.page = Some(rel.clone());
    save_map_in_dir(root, map, true)?;

    Ok(NodePageData {
        map_id: safe_map.clone(),
        node_id: safe_node,
        path: rel,
        body: body.to_string(),
        exists: true,
        disk_mtime_ms: map_mtime_ms(root, &safe_map),
    })
}

// ---------- Index & Execution Aggregation ----------

fn parse_ymd(s: &str) -> Option<NaiveDate> {
    let prefix: String = s.chars().take(10).collect();
    NaiveDate::parse_from_str(&prefix, "%Y-%m-%d").ok()
}

pub fn compute_index_and_execution(
    maps: &[MapFile],
) -> (IndexFile, ExecucaoFile, HashMap<(String, String), u8>) {
    let now = now_iso();
    let today = Local::now().date_naive();
    let week_ahead = today + Duration::days(7);
    let week_ago = today - Duration::days(7);

    // 1. Build indice.json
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

    // 2. Build cross-map node lookup & adjacency for progress / next-step rollup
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
                    // Bidirectional for cross-map links so objective<->project works either way
                    graph_adj.entry(from_key.clone()).or_default().push(to_key.clone());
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

            // Done this week
            if n.status == "feito" {
                if let Some(done_str) = &n.done_at {
                    if let Some(d) = parse_ymd(done_str) {
                        if d >= week_ago && d <= today {
                            feitos_semana.push(task_item.clone());
                        }
                    }
                }
            }

            // Active tasks / scheduled items for Hoje / Atrasadas / Semana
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

            // Progress rollup for objectives (excluding vida-root) and projects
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
                            // Don't cross into unrelated parent objectives or vida-root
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

pub fn rebuild_index_and_execution(root: &Path) -> Result<(IndexFile, ExecucaoFile), String> {
    let mut maps = list_all_maps_in_dir(root)?;
    let (index, execucao, computed_progress) = compute_index_and_execution(&maps);

    // Persist computed progress back into each affected mapa.json & mapa.md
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
            let _ = save_map_in_dir(root, map.clone(), false);
        }
    }

    let index_json = serde_json::to_string_pretty(&index).map_err(|e| e.to_string())?;
    atomic_write_str(&root.join("indice.json"), &index_json)?;

    let exec_json = serde_json::to_string_pretty(&execucao).map_err(|e| e.to_string())?;
    atomic_write_str(&root.join("execucao.json"), &exec_json)?;

    Ok((index, execucao))
}

// ---------- Legacy v3 / v4 JSON Import & Export ----------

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

fn parse_any_map_value(val: &Value, mapas_dir: &Path) -> Result<MapFile, String> {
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
    let slug = unique_slug(mapas_dir, &preferred_slug, None);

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

pub fn import_json_str_in_dir(root: &Path, raw_json: &str) -> Result<Vec<MapFile>, String> {
    ensure_workspace_layout(root)?;
    let mapas_dir = root.join("mapas");
    let parsed: Value =
        serde_json::from_str(raw_json).map_err(|e| format!("JSON inválido: {}", e))?;

    let items: Vec<&Value> = if let Some(arr) = parsed.get("library").and_then(|v| v.as_array()) {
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
        let map = parse_any_map_value(item, &mapas_dir)?;
        let saved = save_map_in_dir(root, map, false)?;
        imported.push(saved);
    }
    let _ = rebuild_index_and_execution(root);
    Ok(imported)
}

pub fn export_portable_json(root: &Path, map_slug: &str) -> Result<String, String> {
    let mut map = load_map_from_dir(root, map_slug)?;
    for n in &mut map.nodes {
        if let Some(rel) = &n.image {
            if let Ok(data_url) = read_node_image_data_url(root, &map.id, rel) {
                n.image = Some(data_url);
            }
        }
    }
    serde_json::to_string_pretty(&map).map_err(|e| e.to_string())
}

pub fn export_ics_in_dir(root: &Path) -> Result<String, String> {
    let maps = list_all_maps_in_dir(root)?;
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
                // Accept YYYY-MM-DDTHH:MM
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

// ---------- Global Search ----------

pub fn global_search_in_dir(root: &Path, query: &str) -> Result<Vec<SearchResult>, String> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return Ok(Vec::new());
    }
    let maps = list_all_maps_in_dir(root)?;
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

        let pages = read_all_pages_for_map(&root.join("mapas").join(&m.id));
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

// ---------- Inbox ----------

pub fn read_inbox_in_dir(root: &Path) -> Result<Vec<InboxItem>, String> {
    ensure_workspace_layout(root)?;
    let path = root.join("inbox.md");
    let raw = fs::read_to_string(&path).unwrap_or_default();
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

pub fn append_inbox_in_dir(root: &Path, text: &str) -> Result<Vec<InboxItem>, String> {
    ensure_workspace_layout(root)?;
    let clean = text.trim().replace('\n', " ");
    if clean.is_empty() {
        return read_inbox_in_dir(root);
    }
    let path = root.join("inbox.md");
    let mut raw = fs::read_to_string(&path).unwrap_or_else(|_| "# Inbox MindFlux\n\n".into());
    if !raw.ends_with('\n') && !raw.is_empty() {
        raw.push('\n');
    }
    raw.push_str(&format!("- {} {}\n", today_ymd(), clean));
    atomic_write_str(&path, &raw)?;
    read_inbox_in_dir(root)
}

pub fn remove_inbox_line_in_dir(root: &Path, line_index: usize) -> Result<Vec<InboxItem>, String> {
    ensure_workspace_layout(root)?;
    let path = root.join("inbox.md");
    let raw = fs::read_to_string(&path).unwrap_or_default();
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
    atomic_write_str(&path, &next)?;
    read_inbox_in_dir(root)
}

// ---------- Blue Proposals ----------

pub fn list_proposals_in_dir(root: &Path) -> Result<Vec<ProposalSummary>, String> {
    ensure_workspace_layout(root)?;
    let prop_dir = root.join("propostas");
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir(&prop_dir) else {
        return Ok(out);
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if !p.is_dir() {
            continue;
        }
        let Some(slug) = p.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        let json_path = p.join("mapa.json");
        let md_path = p.join("mapa.md");
        if !json_path.exists() {
            continue;
        }
        let Ok(raw_json) = fs::read_to_string(&json_path) else {
            continue;
        };
        let Ok(val) = serde_json::from_str::<Value>(&raw_json) else {
            continue;
        };
        let title = val
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or(slug)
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
        let markdown_preview = fs::read_to_string(&md_path)
            .unwrap_or_else(|_| format!("# {}\n\n({} caixas, {} ligações)", title, node_count, edge_count));

        out.push(ProposalSummary {
            slug: slug.to_string(),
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

pub fn accept_proposal_as_new_in_dir(root: &Path, prop_slug: &str) -> Result<MapFile, String> {
    let safe = safe_segment(prop_slug)?;
    let prop_dir = root.join("propostas").join(&safe);
    let raw_json = fs::read_to_string(prop_dir.join("mapa.json"))
        .map_err(|e| format!("Proposta '{}' inválida: {}", safe, e))?;
    let val: Value = serde_json::from_str(&raw_json).map_err(|e| e.to_string())?;
    let map = parse_any_map_value(&val, &root.join("mapas"))?;
    let dst_dir = root.join("mapas").join(&map.id);
    fs::create_dir_all(&dst_dir).map_err(|e| e.to_string())?;

    for sub in ["imagens", "paginas"] {
        let s = prop_dir.join(sub);
        if s.is_dir() {
            let d = dst_dir.join(sub);
            fs::create_dir_all(&d).map_err(|e| e.to_string())?;
            if let Ok(entries) = fs::read_dir(&s) {
                for entry in entries.flatten() {
                    let ft = entry.file_type();
                    if ft.map(|t| t.is_file() && !t.is_symlink()).unwrap_or(false) {
                        if let Some(fname) = entry.file_name().to_str() {
                            if let Ok(safe_name) = safe_segment(fname) {
                                let _ = fs::copy(entry.path(), d.join(safe_name));
                            }
                        }
                    }
                }
            }
        }
    }

    let saved = save_map_in_dir(root, map, true)?;
    let _ = fs::remove_dir_all(&prop_dir);
    Ok(saved)
}

pub fn merge_proposal_into_map_in_dir(
    root: &Path,
    prop_slug: &str,
    target_map_slug: &str,
) -> Result<MapFile, String> {
    let safe_prop = safe_segment(prop_slug)?;
    let prop_dir = root.join("propostas").join(&safe_prop);
    let raw_json = fs::read_to_string(prop_dir.join("mapa.json"))
        .map_err(|e| format!("Proposta '{}' inválida: {}", safe_prop, e))?;
    let val: Value = serde_json::from_str(&raw_json).map_err(|e| e.to_string())?;
    let mut incoming = parse_any_map_value(&val, &root.join("mapas"))?;
    let mut target = load_map_from_dir(root, target_map_slug)?;

    let max_y = target
        .nodes
        .iter()
        .map(|n| n.y)
        .fold(0.0f64, f64::max);
    let y_offset = if target.nodes.is_empty() { 0.0 } else { max_y + 220.0 };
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
    let dst_dir = root.join("mapas").join(&target.id);
    for node in &mut incoming.nodes {
        let old_id = node.id.clone();
        let new_id = new_uid();
        id_map.insert(old_id.clone(), new_id.clone());
        node.id = new_id.clone();
        node.y += shift_y;

        // Copy page if exists in proposal
        let src_page = prop_dir.join("paginas").join(format!("{}.md", old_id));
        if src_page.exists() {
            let dst_page = dst_dir.join("paginas").join(format!("{}.md", new_id));
            if let Ok(raw_page) = fs::read_to_string(&src_page) {
                let (_, body) = split_frontmatter(&raw_page);
                let _ = atomic_write_str(&dst_page, &render_node_page(node, &body));
                node.page = Some(format!("paginas/{}.md", new_id));
            }
        }
        // Copy image if exists in proposal (strictly validated against traversal / absolute paths)
        if let Some(img_rel) = node.image.clone() {
            match safe_image_rel_path(&img_rel) {
                Ok(safe_rel) => {
                    let src_img = prop_dir.join(&safe_rel);
                    let is_safe_file = fs::symlink_metadata(&src_img)
                        .map(|m| m.is_file() && !m.file_type().is_symlink())
                        .unwrap_or(false);
                    if is_safe_file {
                        let ext = src_img
                            .extension()
                            .and_then(|e| e.to_str())
                            .unwrap_or("png");
                        let new_rel = format!("imagens/{}.{}", new_id, ext);
                        if let Ok(bytes) = fs::read(&src_img) {
                            if atomic_write_bytes(&dst_dir.join(&new_rel), &bytes).is_ok() {
                                node.image = Some(new_rel);
                            }
                        }
                    } else {
                        node.image = None;
                    }
                }
                Err(_) => {
                    // Block traversal or absolute paths silently by stripping invalid image ref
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

    let saved = save_map_in_dir(root, target, true)?;
    let _ = fs::remove_dir_all(&prop_dir);
    Ok(saved)
}

pub fn discard_proposal_in_dir(root: &Path, prop_slug: &str) -> Result<(), String> {
    let safe = safe_segment(prop_slug)?;
    let prop_dir = root.join("propostas").join(&safe);
    if prop_dir.exists() {
        fs::remove_dir_all(&prop_dir).map_err(|e| e.to_string())?;
    }
    Ok(())
}

// ---------- Weekly Review ----------

pub fn save_weekly_review_in_dir(root: &Path, payload: &WeeklyReviewPayload) -> Result<String, String> {
    ensure_workspace_layout(root)?;
    let date = if payload.date.trim().is_empty() {
        today_ymd()
    } else {
        safe_segment(&payload.date)?
    };
    let rel = format!("revisoes/{}.md", date);
    let mut lines = vec![
        format!("# Revisão Semanal — {}", date),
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

    atomic_write_str(&root.join(&rel), &lines.join("\n"))?;
    Ok(rel)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn full_lifecycle_save_pages_search_inbox_proposals_and_execucao() {
        let dir = tempdir().unwrap();
        let root = dir.path();

        // 1. Create Vida map and a project map
        let mut vida = create_or_open_vida_map(root, &default_areas()).unwrap();
        assert_eq!(vida.id, "vida");
        assert!(root.join("mapas/vida/mapa.json").exists());
        assert!(root.join("mapas/vida/mapa.md").exists());

        let mut proj = create_map_in_dir(root, "Sistema em Rust").unwrap();
        assert_eq!(proj.id, "sistema-em-rust");

        // Link objective in vida to project node + add 2 tasks (1 done, 1 next)
        vida.nodes[1].links.push("sistema-em-rust/n1".into());
        save_map_in_dir(root, vida, true).unwrap();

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
        save_map_in_dir(root, proj, true).unwrap();

        // 2. Save a node page and verify global search finds it
        save_node_page_in_dir(root, "sistema-em-rust", "n1", "Decisão arquitetural Tauri 2").unwrap();
        let hits = global_search_in_dir(root, "Tauri 2").unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].source, "page");

        // 3. Verify execucao.json rolled up 50% progress & next step for objective
        let exec_raw = fs::read_to_string(root.join("execucao.json")).unwrap();
        let exec: ExecucaoFile = serde_json::from_str(&exec_raw).unwrap();
        let obj = exec.objetivos.iter().find(|o| o.id == "o-trabalho").unwrap();
        assert_eq!(obj.progress, 50);
        assert_eq!(obj.next_step.as_deref(), Some("Publicar release"));
        assert_eq!(exec.hoje.len(), 1);

        // 4. Verify v3 JSON import with inline base64 image extracts PNG to disk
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
        let imported = import_json_str_in_dir(root, &v3.to_string()).unwrap();
        assert_eq!(imported.len(), 1);
        assert_eq!(imported[0].nodes[0].image.as_deref(), Some("imagens/old1.png"));
        assert!(root.join(format!("mapas/{}/imagens/old1.png", imported[0].id)).exists());

        // 5. Verify Inbox + Proposal + ICS
        let items = append_inbox_in_dir(root, "Nova ideia de livro").unwrap();
        assert_eq!(items.len(), 1);
        let ics = export_ics_in_dir(root).unwrap();
        assert!(ics.contains("BEGIN:VEVENT"));
        assert!(ics.contains("Publicar release"));
    }

    #[test]
    fn merge_proposal_blocks_image_path_traversal_and_absolute_paths() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        let target = create_map_in_dir(root, "Destino").unwrap();

        // Create a sensitive file outside proposta dir
        fs::write(root.join("secret.txt"), "top-secret").unwrap();

        let prop_dir = root.join("propostas/maliciosa");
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

        let merged = merge_proposal_into_map_in_dir(root, "maliciosa", &target.id).unwrap();
        assert_eq!(merged.nodes.len(), 3);
        // Malicious image references must be stripped and never copied
        assert!(merged.nodes.iter().all(|n| n.image.is_none()));
    }

    #[test]
    fn detects_external_edit_conflict_and_merges_safely() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        let mut local = create_map_in_dir(root, "Projeto Drive").unwrap();
        let initial_mtime = map_mtime_ms(root, &local.id).unwrap();

        // Simulate external agent (Blue) modifying mapa.json on disk with a new node
        let mut disk = load_map_from_dir(root, &local.id).unwrap();
        let mut blue_node = disk.nodes[0].clone();
        blue_node.id = "blue1".into();
        blue_node.text = "Sugestão do Blue".into();
        disk.nodes.push(blue_node);
        save_map_in_dir(root, disk, false).unwrap();

        // Advance mtime explicitly so test is deterministic on coarse FS timers
        let json_path = root.join("mapas").join(&local.id).join("mapa.json");
        let future = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
        fs::OpenOptions::new()
            .write(true)
            .open(&json_path)
            .unwrap()
            .set_modified(future)
            .unwrap();

        // Local user also adds a node and tries to save with old expected_mtime_ms
        let mut local_node = local.nodes[0].clone();
        local_node.id = "local1".into();
        local_node.text = "Nota local".into();
        local.nodes.push(local_node);

        let res = save_map_checked_in_dir(root, local.clone(), Some(initial_mtime), false).unwrap();
        assert_eq!(res.status, "conflict");
        let disk_ver = res.disk_map.unwrap();
        assert!(disk_ver.nodes.iter().any(|n| n.id == "blue1"));
        assert!(!disk_ver.nodes.iter().any(|n| n.id == "local1"));

        // Merge preserves both Blue's node and local node
        let merged = merge_external_maps(&local, &disk_ver);
        assert!(merged.nodes.iter().any(|n| n.id == "blue1"));
        assert!(merged.nodes.iter().any(|n| n.id == "local1"));
    }

    #[test]
    fn cleanup_node_assets_persists_progress_excludes_vida_root_and_utc_ics() {
        let dir = tempdir().unwrap();
        let root = dir.path();

        // 1. Vida map root must NOT appear in execucao.json objetivos
        let mut vida = create_or_open_vida_map(root, &default_areas()).unwrap();
        let mut proj = create_map_in_dir(root, "App").unwrap();
        vida.nodes[1].links.push("app/n1".into());
        save_map_in_dir(root, vida, true).unwrap();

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
        proj.edges.push(Edge { id: "e1".into(), from: "n1".into(), to: "t1".into() });
        proj.edges.push(Edge { id: "e2".into(), from: "n1".into(), to: "t2".into() });
        save_map_in_dir(root, proj, true).unwrap();

        let exec: ExecucaoFile =
            serde_json::from_str(&fs::read_to_string(root.join("execucao.json")).unwrap()).unwrap();
        assert!(!exec.objetivos.iter().any(|o| o.id == "vida-root"));

        // 2. Progress must be persisted directly in mapa.json (both vida objective and app project)
        let vida_disk = load_map_from_dir(root, "vida").unwrap();
        let obj_node = vida_disk.nodes.iter().find(|n| n.id == "o-trabalho").unwrap();
        assert_eq!(obj_node.progress, Some(50));
        let app_disk = load_map_from_dir(root, "app").unwrap();
        assert_eq!(app_disk.nodes[0].progress, Some(50));

        // 3. ICS DTSTAMP must end in UTC 'Z'
        let ics = export_ics_in_dir(root).unwrap();
        let dtstamp_line = ics.lines().find(|l| l.starts_with("DTSTAMP:")).unwrap();
        assert!(dtstamp_line.ends_with('Z'), "Expected UTC Z suffix, got: {}", dtstamp_line);

        // 4. Deleting a node removes its paginas/<id>.md and imagens/<id>.*
        let tiny_png = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
        save_node_page_in_dir(root, "app", "t2", "Página temporária").unwrap();
        save_node_image_in_dir(root, "app", "t2", tiny_png).unwrap();
        assert!(root.join("mapas/app/paginas/t2.md").exists());
        assert!(root.join("mapas/app/imagens/t2.png").exists());

        let mut app_after = load_map_from_dir(root, "app").unwrap();
        app_after.nodes.retain(|n| n.id != "t2");
        save_map_in_dir(root, app_after, true).unwrap();
        assert!(!root.join("mapas/app/paginas/t2.md").exists());
        assert!(!root.join("mapas/app/imagens/t2.png").exists());
    }
}
