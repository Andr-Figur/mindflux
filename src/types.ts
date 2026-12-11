export type NodeStatus = "ideia" | "duvida" | "decidido" | "fora" | "fazendo" | "feito";
export type NodeKind = "ideia" | "objetivo" | "projeto" | "tarefa";
export type TextAlign = "left" | "center" | "right" | "justify";
export type SpellLang = "pt-BR" | "en" | "es";
export type ThemeMode = "dark" | "light";
export type AppView = "canvas" | "objectives" | "kanban" | "today" | "review";
export type CanvasTool = "select" | "node" | "connect" | "disconnect";

export interface AppConfig {
  workspaceDir: string | null;
  theme: ThemeMode;
  spellLang: SpellLang;
  areas: string[];
  openIds: string[];
  activeMapId: string | null;
}

export interface WorkspaceStatus {
  configured: boolean;
  accessible: boolean;
  path: string | null;
  suggestedDrivePath: string | null;
  fallbackLocalPath: string | null;
  platform: string;
  error: string | null;
}

export interface MapView {
  panX: number;
  panY: number;
  zoom: number;
}

export interface MindNode {
  id: string;
  text: string;
  html: string;
  x: number;
  y: number;
  width: number;
  color: string;
  collapsed: boolean;
  fontFamily: string;
  fontSize: number;
  align: TextAlign;
  status: NodeStatus;
  tags: string[];
  page: string | null;
  image: string | null;
  links: string[];
  kind: NodeKind;
  area: string | null;
  due: string | null;
  start: string | null;
  next: boolean;
  priority: number;
  progress: number | null;
  doneAt: string | null;
}

export interface MindEdge {
  id: string;
  from: string;
  to: string;
}

export interface MapFile {
  version: number;
  id: string;
  title: string;
  createdAt: string;
  updatedAt: string;
  view: MapView;
  nodes: MindNode[];
  edges: MindEdge[];
  connections?: unknown[];
  relatedTo?: unknown[];
  aiHints?: Record<string, string>;
  diskMtimeMs?: number | null;
}

export interface SaveMapResult {
  status: "saved" | "conflict";
  map: MapFile;
  diskMap: MapFile | null;
  diskMtimeMs: number | null;
}

export interface NodePageData {
  mapId: string;
  nodeId: string;
  path: string;
  body: string;
  exists: boolean;
  diskMtimeMs?: number | null;
}

export interface SearchResult {
  mapId: string;
  mapTitle: string;
  nodeId: string | null;
  nodeText: string;
  source: "map" | "node" | "tag" | "page";
  snippet: string;
}

export interface InboxItem {
  index: number;
  date: string;
  text: string;
  raw: string;
}

export interface ProposalSummary {
  slug: string;
  title: string;
  nodeCount: number;
  edgeCount: number;
  updatedAt: string;
  markdownPreview: string;
}

export interface ExecTaskItem {
  mapa: string;
  mapaTitulo: string;
  id: string;
  texto: string;
  area: string | null;
  status: NodeStatus;
  due: string | null;
  start: string | null;
  priority: number;
  next: boolean;
  doneAt: string | null;
}

export interface ExecNextStepItem {
  mapa: string;
  id: string;
  objetivo: string;
  passo: string;
  passoMapa: string;
  passoId: string;
}

export interface ExecObjectiveItem {
  mapa: string;
  mapaTitulo: string;
  id: string;
  texto: string;
  area: string | null;
  status: NodeStatus;
  progress: number;
  due: string | null;
  nextStep: string | null;
  nextStepRef: string | null;
  totalTasks: number;
  doneTasks: number;
}

export interface ExecucaoFile {
  updatedAt: string;
  hoje: ExecTaskItem[];
  atrasadas: ExecTaskItem[];
  semana: ExecTaskItem[];
  proximosPassos: ExecNextStepItem[];
  objetivos: ExecObjectiveItem[];
  feitosSemana: ExecTaskItem[];
}

export interface WeeklyReviewPayload {
  date: string;
  inboxProcessed: number;
  priorities: string[];
  notes: string;
  objectivesWithoutNext: string[];
  stalledMoved: string[];
}
