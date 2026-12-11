use serde::{Deserialize, Serialize};
use std::collections::HashMap;

pub const MAP_VERSION: u32 = 4;
pub const DEFAULT_NODE_WIDTH: f64 = 240.0;

pub fn default_areas() -> Vec<String> {
    vec![
        "trabalho".into(),
        "familia".into(),
        "financas".into(),
        "fe".into(),
        "saude".into(),
        "livros".into(),
    ]
}

fn default_version() -> u32 {
    MAP_VERSION
}
fn default_width() -> f64 {
    DEFAULT_NODE_WIDTH
}
fn default_color() -> String {
    "#7c6af7".into()
}
fn default_font_family() -> String {
    "DM Sans".into()
}
fn default_font_size() -> f64 {
    14.0
}
fn default_align() -> String {
    "left".into()
}
fn default_status() -> String {
    "ideia".into()
}
fn default_kind() -> String {
    "ideia".into()
}
fn default_priority() -> u8 {
    2
}
fn default_zoom() -> f64 {
    1.0
}
fn default_theme() -> String {
    "dark".into()
}
fn default_spell_lang() -> String {
    "pt-BR".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppConfig {
    pub workspace_dir: Option<String>,
    #[serde(default = "default_theme")]
    pub theme: String,
    #[serde(default = "default_spell_lang")]
    pub spell_lang: String,
    #[serde(default = "default_areas")]
    pub areas: Vec<String>,
    #[serde(default)]
    pub open_ids: Vec<String>,
    pub active_map_id: Option<String>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            workspace_dir: None,
            theme: default_theme(),
            spell_lang: default_spell_lang(),
            areas: default_areas(),
            open_ids: Vec::new(),
            active_map_id: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MapView {
    #[serde(default)]
    pub pan_x: f64,
    #[serde(default)]
    pub pan_y: f64,
    #[serde(default = "default_zoom")]
    pub zoom: f64,
}

impl Default for MapView {
    fn default() -> Self {
        Self {
            pan_x: 0.0,
            pan_y: 0.0,
            zoom: 1.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Node {
    pub id: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub html: String,
    #[serde(default)]
    pub x: f64,
    #[serde(default)]
    pub y: f64,
    #[serde(default = "default_width")]
    pub width: f64,
    #[serde(default = "default_color")]
    pub color: String,
    #[serde(default)]
    pub collapsed: bool,
    #[serde(default = "default_font_family")]
    pub font_family: String,
    #[serde(default = "default_font_size")]
    pub font_size: f64,
    #[serde(default = "default_align")]
    pub align: String,

    // Phase 2: semantic & markdown pages
    #[serde(default = "default_status")]
    pub status: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub page: Option<String>,
    #[serde(default)]
    pub image: Option<String>,
    #[serde(default)]
    pub links: Vec<String>,

    // Phase 4: execution layer ("da ideia à vida")
    #[serde(default = "default_kind")]
    pub kind: String,
    #[serde(default)]
    pub area: Option<String>,
    #[serde(default)]
    pub due: Option<String>,
    #[serde(default)]
    pub start: Option<String>,
    #[serde(default)]
    pub next: bool,
    #[serde(default = "default_priority")]
    pub priority: u8,
    #[serde(default)]
    pub progress: Option<u8>,
    #[serde(default)]
    pub done_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Edge {
    pub id: String,
    pub from: String,
    pub to: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionSummary {
    pub id: String,
    pub from: String,
    pub to: String,
    pub from_text: String,
    pub to_text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RelatedNodeSummary {
    pub node_id: String,
    pub related_to: Vec<String>,
    pub related_from: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiHints {
    pub purpose: String,
    pub graph: String,
    pub files: String,
}

impl Default for AiHints {
    fn default() -> Self {
        Self {
            purpose: "Mapa mental e camada de execução do MindFlux 2.0 (versão 4).".into(),
            graph: "edges[] conecta nós por id; connections[] traz o texto das duas pontas; links[] em cada nó referencia caixas de outros mapas no formato <slug>/<id>.".into(),
            files: "Imagens ficam em imagens/<id>.png e páginas Markdown em paginas/<id>.md.".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MapFile {
    #[serde(default = "default_version")]
    pub version: u32,
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub updated_at: String,
    #[serde(default)]
    pub view: MapView,
    #[serde(default)]
    pub nodes: Vec<Node>,
    #[serde(default)]
    pub edges: Vec<Edge>,
    #[serde(default)]
    pub connections: Vec<ConnectionSummary>,
    #[serde(default)]
    pub related_to: Vec<RelatedNodeSummary>,
    #[serde(default)]
    pub ai_hints: AiHints,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexMapEntry {
    pub id: String,
    pub title: String,
    pub tags: Vec<String>,
    pub nodes: usize,
    pub status: HashMap<String, usize>,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexFile {
    pub updated_at: String,
    pub maps: Vec<IndexMapEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecTaskItem {
    pub mapa: String,
    pub mapa_titulo: String,
    pub id: String,
    pub texto: String,
    pub area: Option<String>,
    pub status: String,
    pub due: Option<String>,
    pub start: Option<String>,
    pub priority: u8,
    pub next: bool,
    pub done_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecNextStepItem {
    pub mapa: String,
    pub id: String,
    pub objetivo: String,
    pub passo: String,
    pub passo_mapa: String,
    pub passo_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecObjectiveItem {
    pub mapa: String,
    pub mapa_titulo: String,
    pub id: String,
    pub texto: String,
    pub area: Option<String>,
    pub status: String,
    pub progress: u8,
    pub due: Option<String>,
    pub next_step: Option<String>,
    pub next_step_ref: Option<String>,
    pub total_tasks: usize,
    pub done_tasks: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecucaoFile {
    pub updated_at: String,
    pub hoje: Vec<ExecTaskItem>,
    pub atrasadas: Vec<ExecTaskItem>,
    pub semana: Vec<ExecTaskItem>,
    pub proximos_passos: Vec<ExecNextStepItem>,
    pub objetivos: Vec<ExecObjectiveItem>,
    pub feitos_semana: Vec<ExecTaskItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceStatus {
    pub configured: bool,
    pub accessible: bool,
    pub path: Option<String>,
    pub suggested_drive_path: Option<String>,
    pub fallback_local_path: Option<String>,
    pub platform: String,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoadedMap {
    #[serde(flatten)]
    pub map: MapFile,
    pub disk_mtime_ms: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveMapResult {
    pub status: String, // "saved" | "conflict"
    pub map: MapFile,
    pub disk_map: Option<MapFile>,
    pub disk_mtime_ms: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NodePageData {
    pub map_id: String,
    pub node_id: String,
    pub path: String,
    pub body: String,
    pub exists: bool,
    pub disk_mtime_ms: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResult {
    pub map_id: String,
    pub map_title: String,
    pub node_id: Option<String>,
    pub node_text: String,
    pub source: String, // "map" | "node" | "tag" | "page"
    pub snippet: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InboxItem {
    pub index: usize,
    pub date: String,
    pub text: String,
    pub raw: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProposalSummary {
    pub slug: String,
    pub title: String,
    pub node_count: usize,
    pub edge_count: usize,
    pub updated_at: String,
    pub markdown_preview: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WeeklyReviewPayload {
    pub date: String,
    pub inbox_processed: usize,
    pub priorities: Vec<String>,
    pub notes: String,
    pub objectives_without_next: Vec<String>,
    pub stalled_moved: Vec<String>,
}
