import type {
  AppConfig,
  AppView,
  CanvasTool,
  ExecucaoFile,
  InboxItem,
  MapFile,
  MindNode,
  NodeStatus,
  ProposalSummary,
  SpellLang,
  ThemeMode,
} from "./types";

export const DEFAULT_NODE_WIDTH = 240;

export const PRESET_COLORS = [
  "#7c6af7", "#6366f1", "#3b82f6", "#06b6d4",
  "#14b8a6", "#3ecf8e", "#84cc16", "#f5a524",
  "#f97316", "#f31260", "#ec4899", "#a1a1aa",
];

export const TEXT_COLORS = [
  "#e8eaef", "#a1a1aa", "#f31260", "#f97316",
  "#f5a524", "#3ecf8e", "#06b6d4", "#3b82f6",
  "#7c6af7", "#ec4899", "#111827", "#ffffff",
];

export const HIGHLIGHT_COLORS = [
  { c: "transparent", t: "Sem marca" },
  { c: "#fef08a", t: "Amarelo" },
  { c: "#bbf7d0", t: "Verde" },
  { c: "#fecaca", t: "Vermelho" },
  { c: "#a5f3fc", t: "Ciano" },
  { c: "#ddd6fe", t: "Lilás" },
  { c: "#fdba74", t: "Laranja" },
];

export const STATUS_META: Record<NodeStatus, { label: string; icon: string; color: string }> = {
  ideia: { label: "Ideia", icon: "💡", color: "#7c6af7" },
  duvida: { label: "Dúvida", icon: "❓", color: "#f5a524" },
  decidido: { label: "Decidido", icon: "✅", color: "#06b6d4" },
  fazendo: { label: "Fazendo", icon: "⚡", color: "#3b82f6" },
  feito: { label: "Feito", icon: "🏁", color: "#3ecf8e" },
  fora: { label: "Fora", icon: "⛔", color: "#71717a" },
};

export interface FontItem {
  name: string;
  group: "free" | "win";
  stack: string;
}

export const FONT_CATALOG: FontItem[] = [
  // Free Linux / Web fonts first (as requested)
  { name: "DM Sans", group: "free", stack: '"DM Sans", "Segoe UI", sans-serif' },
  { name: "Inter", group: "free", stack: 'Inter, "Segoe UI", sans-serif' },
  { name: "Noto Sans", group: "free", stack: '"Noto Sans", "DejaVu Sans", sans-serif' },
  { name: "Noto Serif", group: "free", stack: '"Noto Serif", "DejaVu Serif", serif' },
  { name: "Ubuntu", group: "free", stack: 'Ubuntu, "Noto Sans", sans-serif' },
  { name: "Carlito", group: "free", stack: "Carlito, Calibri, sans-serif" },
  { name: "Caladea", group: "free", stack: "Caladea, Cambria, Georgia, serif" },
  { name: "Merriweather", group: "free", stack: "Merriweather, Georgia, serif" },
  { name: "Nunito", group: "free", stack: 'Nunito, "Segoe UI", sans-serif' },
  { name: "Open Sans", group: "free", stack: '"Open Sans", "Noto Sans", sans-serif' },
  { name: "Roboto", group: "free", stack: 'Roboto, "Noto Sans", sans-serif' },
  { name: "Liberation Sans", group: "free", stack: '"Liberation Sans", Arial, "Noto Sans", sans-serif' },
  { name: "Liberation Serif", group: "free", stack: '"Liberation Serif", "Times New Roman", "Noto Serif", serif' },
  { name: "Liberation Mono", group: "free", stack: '"Liberation Mono", "Courier New", monospace' },
  { name: "DejaVu Sans", group: "free", stack: '"DejaVu Sans", "Noto Sans", sans-serif' },
  { name: "DejaVu Serif", group: "free", stack: '"DejaVu Serif", "Noto Serif", serif' },
  { name: "JetBrains Mono", group: "free", stack: '"JetBrains Mono", Consolas, monospace' },
  { name: "Source Code Pro", group: "free", stack: '"Source Code Pro", Consolas, monospace' },
  { name: "Comic Neue", group: "free", stack: '"Comic Neue", "Comic Sans MS", cursive' },
  // Windows / Office system fonts
  { name: "Aptos", group: "win", stack: 'Aptos, Calibri, Carlito, "Segoe UI", sans-serif' },
  { name: "Arial", group: "win", stack: 'Arial, Helvetica, "Liberation Sans", "Noto Sans", sans-serif' },
  { name: "Calibri", group: "win", stack: 'Calibri, Carlito, "Segoe UI", sans-serif' },
  { name: "Cambria", group: "win", stack: "Cambria, Caladea, Georgia, serif" },
  { name: "Consolas", group: "win", stack: 'Consolas, "Lucida Console", "Courier New", monospace' },
  { name: "Georgia", group: "win", stack: "Georgia, Caladea, serif" },
  { name: "Segoe UI", group: "win", stack: '"Segoe UI", Calibri, Carlito, sans-serif' },
  { name: "Tahoma", group: "win", stack: 'Tahoma, "Noto Sans", sans-serif' },
  { name: "Times New Roman", group: "win", stack: '"Times New Roman", Times, "Liberation Serif", serif' },
  { name: "Trebuchet MS", group: "win", stack: '"Trebuchet MS", "Segoe UI", sans-serif' },
  { name: "Verdana", group: "win", stack: 'Verdana, Geneva, "Noto Sans", sans-serif' },
];

export const FONT_SIZES = [8, 9, 10, 11, 12, 14, 16, 18, 20, 22, 24, 28, 32, 36, 48, 64, 72];

export const PLACEHOLDER_TEXTS = new Set(["Ideia central", "Novo pensamento", "…", ""]);

export interface AppState {
  config: AppConfig;
  workspacePath: string | null;
  view: AppView;
  maps: MapFile[];
  openIds: string[];
  activeMapId: string | null;
  tool: CanvasTool;
  color: string;
  fontFamily: string;
  fontSize: number;
  spellLang: SpellLang;
  theme: ThemeMode;
  statusFilter: "all" | NodeStatus;
  selectedNodeId: string | null;
  selectedEdgeId: string | null;
  editingNodeId: string | null;
  pan: { x: number; y: number };
  zoom: number;
  connectFrom: string | null;
  disconnectFrom: string | null;
  dragging: { id: string; offsetX: number; offsetY: number; moved: boolean } | null;
  panning: { x: number; y: number } | null;
  drawerNodeId: string | null;
  inbox: InboxItem[];
  proposals: ProposalSummary[];
  execution: ExecucaoFile | null;
  imageCache: Map<string, string>; // key: `${mapId}/${relPath}` -> dataUrl
  dirtyMapIds: Set<string>;
}

export const state: AppState = {
  config: {
    workspaceDir: null,
    theme: "dark",
    spellLang: "pt-BR",
    areas: ["trabalho", "familia", "financas", "fe", "saude", "livros"],
    openIds: [],
    activeMapId: null,
  },
  workspacePath: null,
  view: "canvas",
  maps: [],
  openIds: [],
  activeMapId: null,
  tool: "select",
  color: "#7c6af7",
  fontFamily: "DM Sans",
  fontSize: 14,
  spellLang: "pt-BR",
  theme: "dark",
  statusFilter: "all",
  selectedNodeId: null,
  selectedEdgeId: null,
  editingNodeId: null,
  pan: { x: 0, y: 0 },
  zoom: 1,
  connectFrom: null,
  disconnectFrom: null,
  dragging: null,
  panning: null,
  drawerNodeId: null,
  inbox: [],
  proposals: [],
  execution: null,
  imageCache: new Map(),
  dirtyMapIds: new Set(),
};

export function activeMap(): MapFile | null {
  return state.maps.find((m) => m.id === state.activeMapId) ?? null;
}

export function getMapById(id: string | null): MapFile | null {
  if (!id) return null;
  return state.maps.find((m) => m.id === id) ?? null;
}

export function getNode(id: string | null, map: MapFile | null = activeMap()): MindNode | null {
  if (!id || !map) return null;
  return map.nodes.find((n) => n.id === id) ?? null;
}

export function openMaps(): MapFile[] {
  return state.openIds.map((id) => getMapById(id)).filter((m): m is MapFile => Boolean(m));
}

export function fontStack(name: string): string {
  const item = FONT_CATALOG.find((f) => f.name === name);
  return item ? item.stack : name || '"DM Sans", sans-serif';
}
