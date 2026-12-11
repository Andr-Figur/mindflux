import { api } from "../api";
import {
  DEFAULT_NODE_WIDTH,
  PLACEHOLDER_TEXTS,
  STATUS_META,
  activeMap,
  fontStack,
  getNode,
  state,
} from "../state";
import type { CanvasTool, MindNode } from "../types";
import {
  $,
  closePopovers,
  compressImageFile,
  escapeHtml,
  nodePlainText,
  sanitizeRichHtml,
  toast,
  uid,
} from "../utils";
import { autoOrganizeLayout } from "./layout";
import {
  StartEditOpts,
  applyFormat,
  captureCaretOffset,
  caretRangeFromPoint,
  clearSavedSelection,
  initRichTextCallbacks,
  isToolbarInteracting,
  placeCaretAtEnd,
  setCaretOffset,
  syncColorSwatches,
  syncEditingText,
  syncFontControls,
  tryApplyRange,
} from "./richtext";

export interface CanvasCallbacks {
  onScheduleSave: () => void;
  onSaveConfig: () => void;
  onOpenNodeDrawer: (nodeId: string) => void;
  onJumpToLink: (ref: string) => void;
}

let cb: CanvasCallbacks;
let pointerStartedInText = false;
let didCanvasPanDrag = false;

const VIEW_CACHE_KEY = "mindflux_views_v2";
let viewCacheTimer: number | undefined;

export function loadCachedView(mapId: string): { panX: number; panY: number; zoom: number } | null {
  try {
    const raw = localStorage.getItem(VIEW_CACHE_KEY);
    if (!raw) return null;
    const all = JSON.parse(raw) as Record<string, { panX: number; panY: number; zoom: number }>;
    const v = all[mapId];
    if (v && Number.isFinite(v.panX) && Number.isFinite(v.panY) && Number.isFinite(v.zoom)) {
      return v;
    }
  } catch {
    /* ignore */
  }
  return null;
}

function cacheActiveViewLocally(): void {
  const map = activeMap();
  if (!map) return;
  map.view = { panX: state.pan.x, panY: state.pan.y, zoom: state.zoom };
  const mapId = map.id;
  const view = { ...map.view };
  window.clearTimeout(viewCacheTimer);
  viewCacheTimer = window.setTimeout(() => {
    try {
      const raw = localStorage.getItem(VIEW_CACHE_KEY);
      const all = raw ? (JSON.parse(raw) as Record<string, unknown>) : {};
      all[mapId] = view;
      localStorage.setItem(VIEW_CACHE_KEY, JSON.stringify(all));
    } catch {
      /* ignore */
    }
  }, 250);
}

const world = () => $("#world")!;
const edgesSvg = () => document.querySelector<SVGSVGElement>("#edges")!;
const canvasWrap = () => $("#canvas-wrap")!;
const zoomLabel = () => $("#zoom-label")!;
const statusHint = () => $("#status-hint")!;

export function initCanvas(callbacks: CanvasCallbacks): void {
  cb = callbacks;
  initRichTextCallbacks({
    onScheduleSave: callbacks.onScheduleSave,
    onRenderNodes: renderNodes,
    onRenderEdges: renderEdges,
    onSaveConfig: callbacks.onSaveConfig,
    startEditText,
  });

  bindCanvasEvents();
}

// ---------- Tree / collapse ----------

export function getChildrenIds(nodeId: string): string[] {
  const map = activeMap();
  if (!map) return [];
  return map.edges.filter((e) => e.from === nodeId).map((e) => e.to);
}

function countDescendants(nodeId: string, seen = new Set<string>()): number {
  let n = 0;
  for (const c of getChildrenIds(nodeId)) {
    if (seen.has(c)) continue;
    seen.add(c);
    n += 1 + countDescendants(c, seen);
  }
  return n;
}

export function getHiddenNodeIds(): Set<string> {
  const map = activeMap();
  const hidden = new Set<string>();
  if (!map) return hidden;

  function hideSubtree(id: string) {
    for (const child of getChildrenIds(id)) {
      if (hidden.has(child)) continue;
      hidden.add(child);
      hideSubtree(child);
    }
  }

  map.nodes.forEach((n) => {
    if (n.collapsed) hideSubtree(n.id);
  });
  return hidden;
}

// ---------- Render ----------

export function applyView(): void {
  const w = world();
  const s = edgesSvg();
  if (!w || !s) return;
  const tf = `translate(${state.pan.x}px, ${state.pan.y}px) scale(${state.zoom})`;
  w.style.transform = tf;
  s.style.transform = tf;
  s.style.transformOrigin = "0 0";
  const zl = zoomLabel();
  if (zl) zl.textContent = `${Math.round(state.zoom * 100)}%`;
}

export function renderAll(): void {
  renderNodes();
  renderEdges();
  applyView();
}

function markOverflow(el: HTMLElement): void {
  const body = el.querySelector<HTMLElement>(".node-body");
  if (!body) return;
  el.classList.toggle("overflows", body.scrollHeight > body.clientHeight + 2);
}

async function hydrateNodeImage(mapId: string, relPath: string, imgEl: HTMLImageElement): Promise<void> {
  if (relPath.startsWith("data:image/")) {
    imgEl.src = relPath;
    imgEl.classList.remove("hidden");
    return;
  }
  const cacheKey = `${mapId}/${relPath}`;
  const cached = state.imageCache.get(cacheKey);
  if (cached) {
    imgEl.src = cached;
    imgEl.classList.remove("hidden");
    return;
  }
  try {
    const dataUrl = await api.readNodeImage(mapId, relPath);
    state.imageCache.set(cacheKey, dataUrl);
    if (imgEl.isConnected) {
      imgEl.src = dataUrl;
      imgEl.classList.remove("hidden");
      const card = imgEl.closest<HTMLElement>(".node");
      if (card) markOverflow(card);
      renderEdges();
    }
  } catch {
    imgEl.classList.add("hidden");
  }
}

export function renderNodes(): void {
  const map = activeMap();
  const wEl = world();
  if (!wEl) return;

  syncEditingText();
  const editingId = state.editingNodeId;
  const caret = captureCaretOffset();
  wEl.innerHTML = "";
  if (!map) return;

  const hidden = getHiddenNodeIds();
  const filter = state.statusFilter;

  map.nodes.forEach((node) => {
    if (hidden.has(node.id)) return;

    const childCount = getChildrenIds(node.id).length;
    const descCount = childCount > 0 ? countDescendants(node.id) : 0;
    const isSelected = node.id === state.selectedNodeId;
    const isEditing = node.id === editingId;
    const dimmed = filter !== "all" && node.status !== filter;

    const el = document.createElement("div");
    el.className =
      "node" +
      (isSelected ? " selected" : "") +
      (node.collapsed ? " collapsed" : "") +
      (isEditing ? " editing" : "") +
      (dimmed ? " dimmed" : "") +
      (node.status === "feito" ? " is-done" : "") +
      (node.status === "fora" ? " is-out" : "");
    el.dataset.id = node.id;
    el.style.left = `${node.x}px`;
    el.style.top = `${node.y}px`;
    el.style.setProperty("--node-color", node.color || "#7c6af7");
    const w = node.width || DEFAULT_NODE_WIDTH;
    el.style.setProperty("--node-w", `${w}px`);
    el.style.width = `${w}px`;

    const stMeta = STATUS_META[node.status] || STATUS_META.ideia;
    const kindBadge =
      node.kind !== "ideia"
        ? `<span class="node-pill kind-${node.kind}">${escapeHtml(node.kind)}</span>`
        : "";
    const dueBadge = node.due
      ? `<span class="node-pill due-pill" title="Prazo">📅 ${escapeHtml(node.due.slice(5))}</span>`
      : "";
    const nextBadge = node.next
      ? `<span class="node-pill next-pill" title="Próximo passo">★</span>`
      : "";
    const pageIcon = node.page ? "📄" : "📝";

    const tagsHtml = node.tags?.length
      ? `<div class="node-tags">${node.tags
          .slice(0, 4)
          .map((t) => `<span class="node-tag">#${escapeHtml(t)}</span>`)
          .join("")}</div>`
      : "";

    const linksHtml = node.links?.length
      ? `<div class="node-links">${node.links
          .slice(0, 3)
          .map(
            (l) =>
              `<button type="button" class="node-link-chip" data-jump-link="${escapeHtml(
                l
              )}" title="Ir para ${escapeHtml(l)}">↗ ${escapeHtml(l)}</button>`
          )
          .join("")}</div>`
      : "";

    const toggleHtml =
      childCount > 0
        ? `<button type="button" class="node-toggle" data-toggle="${escapeHtml(node.id)}" title="${
            node.collapsed ? "Mostrar ramificações" : "Esconder ramificações"
          }">${node.collapsed ? "+" : "−"}<span class="count">${descCount}</span></button>`
        : "";

    const html =
      node.html != null && node.html !== ""
        ? sanitizeRichHtml(node.html)
        : escapeHtml(node.text || "");

    el.innerHTML = `
      <button type="button" class="node-close" data-close-node="${escapeHtml(node.id)}" title="Excluir">×</button>
      <div class="node-accent"></div>
      <div class="node-meta-strip">
        <span class="status-dot" style="--sc:${stMeta.color}" title="Status: ${stMeta.label}">${stMeta.icon} ${stMeta.label}</span>
        ${kindBadge}${nextBadge}${dueBadge}
        <button type="button" class="node-page-btn ${node.page ? "has-page" : ""}" data-open-page="${escapeHtml(node.id)}" title="${
          node.page ? "Abrir página Markdown" : "Criar/abrir página e metadados"
        }">${pageIcon}</button>
      </div>
      <div class="node-body">
        <div class="node-text" data-role="text" spellcheck="true" lang="${state.spellLang}">${html}</div>
        <img class="node-image hidden" alt="anexo" draggable="false" data-role="img" />
        ${tagsHtml}
        ${linksHtml}
        <div class="node-fade"></div>
      </div>
      <span class="node-ellipsis">…</span>
      ${toggleHtml}
      <div class="node-handle handle-n" data-handle="n"></div>
      <div class="node-handle handle-s" data-handle="s"></div>
      <div class="node-handle handle-e" data-handle="e"></div>
      <div class="node-handle handle-w" data-handle="w"></div>
    `;

    const textEl = el.querySelector<HTMLElement>(".node-text")!;
    textEl.style.fontFamily = fontStack(node.fontFamily || "DM Sans");
    textEl.style.fontSize = `${node.fontSize || 14}px`;
    textEl.style.textAlign = node.align || "left";

    if (node.image) {
      const imgEl = el.querySelector<HTMLImageElement>(".node-image")!;
      void hydrateNodeImage(map.id, node.image, imgEl);
    }

    el.querySelector(".node-close")?.addEventListener("click", (e) => {
      e.stopPropagation();
      deleteNode(node.id);
    });

    el.querySelector(".node-page-btn")?.addEventListener("click", (e) => {
      e.stopPropagation();
      finishEditIfAny();
      selectNode(node.id, false);
      cb.onOpenNodeDrawer(node.id);
    });

    el.querySelectorAll<HTMLButtonElement>("[data-jump-link]").forEach((btn) => {
      btn.addEventListener("click", (e) => {
        e.stopPropagation();
        const ref = btn.dataset.jumpLink;
        if (ref) cb.onJumpToLink(ref);
      });
    });

    el.querySelector(".node-toggle")?.addEventListener("click", (e) => {
      e.stopPropagation();
      toggleCollapse(node.id);
    });

    el.addEventListener("pointerdown", (e) => onNodePointerDown(e, node));
    el.addEventListener("click", (e) => onNodeClick(e, node));

    // Invariant #1: clicking text puts caret at exact point without breaking mouse drag-selection!
    textEl.addEventListener("pointerdown", (e) => {
      if (state.tool === "connect" || state.tool === "disconnect") return;
      if (e.button !== 0) return; // Keep native spellcheck context menu on right-click!
      e.stopPropagation();
      pointerStartedInText = true;

      // Already editing this box: let WebView2 handle native drag-selection, dblclick, triple-click!
      if (state.editingNodeId === node.id && textEl.isContentEditable) {
        return;
      }

      const startX = e.clientX;
      const startY = e.clientY;
      const range = caretRangeFromPoint(startX, startY);
      selectNode(node.id, false);
      startEditText(node.id, { caretRange: null });

      // Only force exact caret range on a stationary click; if user drags, preserve their drag selection!
      let dragged = false;
      const onMove = (ev: PointerEvent) => {
        if (Math.hypot(ev.clientX - startX, ev.clientY - startY) > 4) {
          dragged = true;
        }
      };
      const onUp = () => {
        window.removeEventListener("pointermove", onMove);
        window.removeEventListener("pointerup", onUp);
        if (!dragged && range) {
          const sel = window.getSelection();
          if (!sel || sel.isCollapsed) {
            tryApplyRange(textEl, range);
          }
        }
      };
      window.addEventListener("pointermove", onMove);
      window.addEventListener("pointerup", onUp);
    });
    textEl.addEventListener("click", (e) => e.stopPropagation());

    el.addEventListener("dblclick", (e) => {
      if ((e.target as HTMLElement).closest(".node-text, .node-page-btn, .node-link-chip")) return;
      e.stopPropagation();
      startEditText(node.id, { selectAll: true });
    });

    wEl.appendChild(el);
    markOverflow(el);

    if (editingId === node.id) {
      startEditText(node.id, { caretOffset: caret, silent: true });
    }
  });

  requestAnimationFrame(() => {
    wEl.querySelectorAll<HTMLElement>(".node").forEach(markOverflow);
  });
}

function nodeRect(node: MindNode) {
  const el = world().querySelector<HTMLElement>(`.node[data-id="${CSS.escape(node.id)}"]`);
  const w = el ? el.offsetWidth : node.width || DEFAULT_NODE_WIDTH;
  const h = el ? el.offsetHeight : 96;
  return { x: node.x, y: node.y, w, h, cx: node.x + w / 2, cy: node.y + h / 2 };
}

function edgePath(from: MindNode, to: MindNode): string {
  const a = nodeRect(from);
  const b = nodeRect(to);
  const dx = b.cx - a.cx;
  const dy = b.cy - a.cy;
  let x1: number, y1: number, x2: number, y2: number;
  if (Math.abs(dx) >= Math.abs(dy)) {
    if (dx >= 0) {
      x1 = a.x + a.w;
      y1 = a.cy;
      x2 = b.x;
      y2 = b.cy;
    } else {
      x1 = a.x;
      y1 = a.cy;
      x2 = b.x + b.w;
      y2 = b.cy;
    }
  } else if (dy >= 0) {
    x1 = a.cx;
    y1 = a.y + a.h;
    x2 = b.cx;
    y2 = b.y;
  } else {
    x1 = a.cx;
    y1 = a.y;
    x2 = b.cx;
    y2 = b.y + b.h;
  }
  return `M ${x1} ${y1} L ${x2} ${y2}`;
}

export function renderEdges(): void {
  const map = activeMap();
  const svg = edgesSvg();
  if (!svg) return;
  svg.innerHTML = "";
  if (!map) return;

  const size = 12000;
  svg.setAttribute("viewBox", `0 0 ${size} ${size}`);
  svg.style.width = `${size}px`;
  svg.style.height = `${size}px`;
  svg.style.left = "0";
  svg.style.top = "0";
  svg.style.position = "absolute";

  const hidden = getHiddenNodeIds();
  const g = document.createElementNS("http://www.w3.org/2000/svg", "g");

  map.edges.forEach((edge) => {
    if (hidden.has(edge.from) || hidden.has(edge.to)) return;
    const from = getNode(edge.from);
    const to = getNode(edge.to);
    if (!from || !to) return;
    const path = document.createElementNS("http://www.w3.org/2000/svg", "path");
    path.setAttribute("d", edgePath(from, to));
    path.dataset.edgeId = edge.id;
    if (edge.id === state.selectedEdgeId) path.classList.add("selected");
    path.style.pointerEvents = "stroke";
    path.addEventListener("click", (e) => {
      e.stopPropagation();
      finishEditIfAny();
      if (state.tool === "disconnect") {
        removeEdge(edge.id);
        toast("Ligação removida");
        return;
      }
      state.selectedEdgeId = edge.id;
      state.selectedNodeId = null;
      renderAll();
    });
    g.appendChild(path);
  });

  svg.appendChild(g);
}

// ---------- Selection / Nodes / Edges ----------

export function selectNode(id: string | null, reRender = true): void {
  state.selectedNodeId = id;
  state.selectedEdgeId = null;
  const node = getNode(id);
  if (node) {
    syncFontControls(node);
    syncColorSwatches(node.color);
  }
  if (reRender) {
    renderNodes();
    edgesSvg().querySelectorAll("path").forEach((p) => p.classList.remove("selected"));
  } else {
    world().querySelectorAll<HTMLElement>(".node").forEach((n) => {
      n.classList.toggle("selected", n.dataset.id === id);
    });
  }
}

export function screenToWorld(clientX: number, clientY: number): { x: number; y: number } {
  const rect = canvasWrap().getBoundingClientRect();
  return {
    x: (clientX - rect.left - state.pan.x) / state.zoom,
    y: (clientY - rect.top - state.pan.y) / state.zoom,
  };
}

function findNearestNode(worldX: number, worldY: number, excludeId: string | null = null): MindNode | null {
  const map = activeMap();
  if (!map) return null;
  const hidden = getHiddenNodeIds();
  let best: MindNode | null = null;
  let bestDist = Infinity;
  map.nodes.forEach((n) => {
    if (n.id === excludeId || hidden.has(n.id)) return;
    const r = nodeRect(n);
    const d = Math.hypot(r.cx - worldX, r.cy - worldY);
    if (d < bestDist) {
      bestDist = d;
      best = n;
    }
  });
  return best;
}

function onNodePointerDown(e: PointerEvent, node: MindNode): void {
  if (e.button !== 0) return;
  const target = e.target as HTMLElement;
  if (target.closest(".node-close, .node-toggle, .node-page-btn, .node-link-chip")) return;
  if (target.closest("[contenteditable=true], .node-text")) return;
  if (state.tool === "connect" || state.tool === "disconnect") return;

  e.stopPropagation();
  finishEditIfAny();
  selectNode(node.id);

  const start = screenToWorld(e.clientX, e.clientY);
  state.dragging = {
    id: node.id,
    offsetX: start.x - node.x,
    offsetY: start.y - node.y,
    moved: false,
  };

  const el = world().querySelector<HTMLElement>(`.node[data-id="${CSS.escape(node.id)}"]`);
  el?.classList.add("dragging");

  const onMove = (ev: PointerEvent) => {
    if (!state.dragging) return;
    const p = screenToWorld(ev.clientX, ev.clientY);
    const n = getNode(state.dragging.id);
    if (!n) return;
    const nx = p.x - state.dragging.offsetX;
    const ny = p.y - state.dragging.offsetY;
    if (Math.hypot(nx - n.x, ny - n.y) > 2) state.dragging.moved = true;
    n.x = Math.round(nx);
    n.y = Math.round(ny);
    if (el) {
      el.style.left = `${n.x}px`;
      el.style.top = `${n.y}px`;
    }
    renderEdges();
  };

  const onUp = () => {
    const moved = state.dragging?.moved;
    state.dragging = null;
    el?.classList.remove("dragging");
    window.removeEventListener("pointermove", onMove);
    window.removeEventListener("pointerup", onUp);
    if (moved) cb.onScheduleSave();
  };

  window.addEventListener("pointermove", onMove);
  window.addEventListener("pointerup", onUp);
}

function onNodeClick(e: MouseEvent, node: MindNode): void {
  e.stopPropagation();
  const target = e.target as HTMLElement;
  if (target.closest(".node-close, .node-toggle, .node-page-btn, .node-link-chip")) return;

  if (state.tool === "connect") {
    handleConnectClick(node, e.currentTarget as HTMLElement);
    return;
  }
  if (state.tool === "disconnect") {
    handleDisconnectClick(node, e.currentTarget as HTMLElement);
    return;
  }
  if (target.closest(".node-text")) return;
  selectNode(node.id);
}

function handleConnectClick(node: MindNode, el: HTMLElement): void {
  if (!state.connectFrom) {
    state.connectFrom = node.id;
    statusHint().textContent = "Agora clique no nó de destino para ligar";
    world().querySelectorAll(".node").forEach((n) => n.classList.remove("connect-target"));
    el.classList.add("connect-target");
    toast("Selecione o nó de destino");
  } else if (state.connectFrom === node.id) {
    state.connectFrom = null;
    world().querySelectorAll(".node").forEach((n) => n.classList.remove("connect-target"));
    setTool("connect");
  } else {
    addEdge(state.connectFrom, node.id);
    state.connectFrom = null;
    world().querySelectorAll(".node").forEach((n) => n.classList.remove("connect-target"));
    setTool("connect");
    toast("Nós ligados");
  }
}

function handleDisconnectClick(node: MindNode, el: HTMLElement): void {
  if (!state.disconnectFrom) {
    state.disconnectFrom = node.id;
    statusHint().textContent = "Agora clique no outro nó para desligar";
    world().querySelectorAll(".node").forEach((n) => n.classList.remove("connect-target"));
    el.classList.add("connect-target");
    toast("Selecione o nó ligado");
  } else if (state.disconnectFrom === node.id) {
    state.disconnectFrom = null;
    world().querySelectorAll(".node").forEach((n) => n.classList.remove("connect-target"));
    setTool("disconnect");
  } else {
    const removed = removeEdgeBetween(state.disconnectFrom, node.id);
    state.disconnectFrom = null;
    world().querySelectorAll(".node").forEach((n) => n.classList.remove("connect-target"));
    setTool("disconnect");
    toast(removed ? "Ligação removida" : "Esses nós não estão ligados");
  }
}

export function addEdge(fromId: string, toId: string): void {
  const map = activeMap();
  if (!map) return;
  const exists = map.edges.some(
    (e) => (e.from === fromId && e.to === toId) || (e.from === toId && e.to === fromId)
  );
  if (exists) {
    toast("Esses nós já estão ligados");
    return;
  }
  map.edges.push({ id: uid(), from: fromId, to: toId });
  renderAll();
  cb.onScheduleSave();
}

export function removeEdge(edgeId: string): void {
  const map = activeMap();
  if (!map) return;
  map.edges = map.edges.filter((e) => e.id !== edgeId);
  if (state.selectedEdgeId === edgeId) state.selectedEdgeId = null;
  renderAll();
  cb.onScheduleSave();
}

function removeEdgeBetween(a: string, b: string): boolean {
  const map = activeMap();
  if (!map) return false;
  const before = map.edges.length;
  map.edges = map.edges.filter(
    (e) => !((e.from === a && e.to === b) || (e.from === b && e.to === a))
  );
  if (map.edges.length === before) return false;
  renderAll();
  cb.onScheduleSave();
  return true;
}

export function addNodeAt(
  worldX: number,
  worldY: number,
  text = "Novo pensamento",
  opts: { parentId?: string | null } = {}
): MindNode | null {
  const map = activeMap();
  if (!map) return null;
  const node: MindNode = {
    id: `n_${uid().slice(0, 8)}`,
    x: Math.round(worldX - 110),
    y: Math.round(worldY - 36),
    text,
    html: escapeHtml(text),
    width: DEFAULT_NODE_WIDTH,
    color: state.color,
    collapsed: false,
    fontFamily: state.fontFamily,
    fontSize: state.fontSize,
    align: "left",
    status: "ideia",
    tags: [],
    page: null,
    image: null,
    links: [],
    kind: "ideia",
    area: null,
    due: null,
    start: null,
    next: false,
    priority: 2,
    progress: null,
    doneAt: null,
  };
  map.nodes.push(node);
  if (opts.parentId) {
    map.edges.push({ id: uid(), from: opts.parentId, to: node.id });
  }
  state.selectedNodeId = node.id;
  renderAll();
  cb.onScheduleSave();
  return node;
}

function createConnectedAt(clientX: number, clientY: number): void {
  const map = activeMap();
  if (!map) return;
  const p = screenToWorld(clientX, clientY);
  const nearest = findNearestNode(p.x, p.y);
  finishEditIfAny();

  const node = addNodeAt(p.x, p.y, "Novo pensamento", { parentId: nearest?.id ?? null });
  if (!node) return;
  if (nearest?.collapsed) {
    nearest.collapsed = false;
    renderAll();
  }
  startEditText(node.id, { selectAll: true });
  toast(nearest ? `Ligado a “${nodePlainText(nearest).slice(0, 24)}”` : "Nó criado");
}

export function deleteNode(id: string): void {
  const map = activeMap();
  if (!map) return;
  map.nodes = map.nodes.filter((n) => n.id !== id);
  map.edges = map.edges.filter((e) => e.from !== id && e.to !== id);
  if (state.selectedNodeId === id) state.selectedNodeId = null;
  if (state.editingNodeId === id) state.editingNodeId = null;
  renderAll();
  cb.onScheduleSave();
}

export function deleteSelected(): void {
  if (state.selectedEdgeId) {
    removeEdge(state.selectedEdgeId);
    toast("Ligação removida");
    return;
  }
  if (!state.selectedNodeId) {
    toast("Selecione um nó ou uma ligação");
    return;
  }
  deleteNode(state.selectedNodeId);
  toast("Nó excluído");
}

function toggleCollapse(nodeId: string): void {
  const node = getNode(nodeId);
  if (!node || getChildrenIds(nodeId).length === 0) return;
  node.collapsed = !node.collapsed;
  if (node.collapsed) {
    const hidden = getHiddenNodeIds();
    if (state.selectedNodeId && hidden.has(state.selectedNodeId)) {
      finishEditIfAny();
      state.selectedNodeId = nodeId;
    }
  }
  renderAll();
  cb.onScheduleSave();
}

// ---------- Editing ----------

export function finishEditIfAny(): void {
  if (!state.editingNodeId) return;
  const id = state.editingNodeId;
  const wrap = world().querySelector<HTMLElement>(`.node[data-id="${CSS.escape(id)}"]`);
  const el = wrap?.querySelector<HTMLElement>(".node-text");
  const node = getNode(id);
  if (el && el.isContentEditable) {
    const t = el.innerText.replace(/\u00a0/g, " ").replace(/\n$/, "");
    if (node) {
      node.html = sanitizeRichHtml(el.innerHTML);
      node.text = t.trim() ? t : "…";
      if (!t.trim()) node.html = "…";
    }
    el.contentEditable = "false";
  }
  wrap?.classList.remove("editing");
  state.editingNodeId = null;
  clearSavedSelection();
  cb.onScheduleSave();
}

export function startEditText(nodeId: string, opts: StartEditOpts = {}): void {
  const {
    selectAll = false,
    placeCaretEnd = false,
    silent = false,
    caretRange = null,
    caretOffset = null,
  } = opts;
  const wrap = world().querySelector<HTMLElement>(`.node[data-id="${CSS.escape(nodeId)}"]`);
  const el = wrap?.querySelector<HTMLElement>(".node-text");
  if (!el || !wrap) return;

  if (state.editingNodeId === nodeId && el.isContentEditable) {
    el.focus();
    if (selectAll) {
      const range = document.createRange();
      range.selectNodeContents(el);
      const sel = window.getSelection();
      sel?.removeAllRanges();
      sel?.addRange(range);
    } else if (caretRange) {
      tryApplyRange(el, caretRange) || placeCaretAtEnd(el);
    } else if (caretOffset != null) {
      setCaretOffset(el, caretOffset);
    } else if (placeCaretEnd) {
      placeCaretAtEnd(el);
    }
    return;
  }

  finishEditIfAny();
  state.editingNodeId = nodeId;
  state.selectedNodeId = nodeId;
  wrap.classList.add("editing", "selected");
  el.contentEditable = "true";
  el.spellcheck = true;
  el.lang = state.spellLang;
  el.focus();

  if (selectAll) {
    const range = document.createRange();
    range.selectNodeContents(el);
    const sel = window.getSelection();
    sel?.removeAllRanges();
    sel?.addRange(range);
  } else if (caretRange) {
    if (!tryApplyRange(el, caretRange) && caretOffset != null) {
      setCaretOffset(el, caretOffset);
    }
  } else if (caretOffset != null) {
    setCaretOffset(el, caretOffset);
  } else if (placeCaretEnd) {
    placeCaretAtEnd(el);
  }

  const onInput = () => {
    const node = getNode(nodeId);
    if (node) {
      node.html = sanitizeRichHtml(el.innerHTML);
      node.text = el.innerText.replace(/\u00a0/g, " ");
      cb.onScheduleSave();
    }
    const card = world().querySelector<HTMLElement>(`.node[data-id="${CSS.escape(nodeId)}"]`);
    if (card) markOverflow(card);
    renderEdges();
  };

  const onKey = (e: KeyboardEvent) => {
    e.stopPropagation();
    if ((e.ctrlKey || e.metaKey) && !e.altKey) {
      const k = e.key.toLowerCase();
      if (k === "b") {
        e.preventDefault();
        applyFormat("bold");
        return;
      }
      if (k === "i") {
        e.preventDefault();
        applyFormat("italic");
        return;
      }
      if (k === "u") {
        e.preventDefault();
        applyFormat("underline");
        return;
      }
      if (e.key === "Enter") {
        e.preventDefault();
        finishEditIfAny();
        return;
      }
    }
    if (e.key === "Escape") {
      e.preventDefault();
      finishEditIfAny();
    }
  };

  const finish = (e: FocusEvent) => {
    const related = e.relatedTarget as HTMLElement | null;
    if (
      isToolbarInteracting() ||
      related?.closest?.("#canvas-toolbar, .popover")
    ) {
      return;
    }
    el.contentEditable = "false";
    const node = getNode(nodeId);
    if (node) {
      const t = el.innerText.replace(/\u00a0/g, " ").replace(/\n$/, "");
      node.html = sanitizeRichHtml(el.innerHTML);
      node.text = t.trim() ? t : "…";
      if (!t.trim()) {
        node.html = "…";
        el.textContent = "…";
      }
      cb.onScheduleSave();
      const card = world().querySelector<HTMLElement>(`.node[data-id="${CSS.escape(nodeId)}"]`);
      if (card) markOverflow(card);
      renderEdges();
    }
    if (state.editingNodeId === nodeId) state.editingNodeId = null;
    wrap.classList.remove("editing");
    el.removeEventListener("blur", finish);
    el.removeEventListener("keydown", onKey);
    el.removeEventListener("input", onInput);
  };

  el.addEventListener("blur", finish);
  el.addEventListener("keydown", onKey);
  el.addEventListener("input", onInput);

  if (!silent) {
    world().querySelectorAll<HTMLElement>(".node").forEach((n) => {
      n.classList.toggle("selected", n.dataset.id === nodeId);
    });
  }
}

export function handleTypeToEdit(e: KeyboardEvent): void {
  if (state.view !== "canvas") return;
  const target = e.target as HTMLElement;
  if (target?.matches?.("input, textarea, select, [contenteditable=true]")) return;
  if (e.ctrlKey || e.metaKey || e.altKey) return;

  if (e.key === "Delete") {
    if (state.editingNodeId) return;
    e.preventDefault();
    deleteSelected();
    return;
  }

  if (e.key === "Escape") {
    finishEditIfAny();
    state.connectFrom = null;
    state.disconnectFrom = null;
    setTool("select");
    return;
  }

  if (e.key === "Backspace") {
    if (state.editingNodeId || !state.selectedNodeId) return;
    e.preventDefault();
    const node = getNode(state.selectedNodeId);
    if (!node) return;
    const plain = nodePlainText(node);
    if (!plain || plain === "…") {
      deleteNode(node.id);
      return;
    }
    startEditText(node.id, { placeCaretEnd: true });
    document.execCommand?.("delete", false);
    cb.onScheduleSave();
    return;
  }

  if (e.key.length === 1) {
    let targetId = state.selectedNodeId;
    if (!targetId) {
      const map = activeMap();
      const hidden = getHiddenNodeIds();
      const first = map?.nodes.find((n) => !hidden.has(n.id));
      if (!first) return;
      targetId = first.id;
      state.selectedNodeId = targetId;
    }

    e.preventDefault();
    const node = getNode(targetId);
    if (!node) return;

    const wasPlaceholder = PLACEHOLDER_TEXTS.has((nodePlainText(node) || "").trim());
    if (state.editingNodeId !== targetId) {
      if (wasPlaceholder) {
        node.text = e.key;
        node.html = escapeHtml(e.key);
        renderNodes();
        startEditText(targetId, { placeCaretEnd: true });
      } else {
        startEditText(targetId, { placeCaretEnd: true });
        document.execCommand?.("insertText", false, e.key);
      }
    }
    cb.onScheduleSave();
  }
}

// ---------- Images (stored as real PNG/JPG files in mapas/<slug>/imagens/) ----------

export async function attachImageToSelected(file: File): Promise<void> {
  const map = activeMap();
  if (!map) return;

  let node = getNode(state.selectedNodeId);
  if (!node) {
    const rect = canvasWrap().getBoundingClientRect();
    const p = screenToWorld(rect.left + rect.width / 2, rect.top + rect.height / 2);
    node = addNodeAt(p.x, p.y, "Imagem");
    if (!node) return;
  }
  if (!file || !String(file.type || "").startsWith("image/")) {
    toast("Não há imagem válida para anexar");
    return;
  }
  try {
    const dataUrl = await compressImageFile(file);
    const relPath = await api.saveNodeImage(map.id, node.id, dataUrl);
    node.image = relPath;
    state.imageCache.set(`${map.id}/${relPath}`, dataUrl);
    renderAll();
    cb.onScheduleSave();
    toast(`Imagem salva em ${relPath}`);
  } catch (err) {
    console.error(err);
    toast("Falha ao salvar imagem em disco");
  }
}

export async function handlePaste(e: ClipboardEvent): Promise<void> {
  if (state.view !== "canvas") return;
  const target = e.target as HTMLElement;
  if (target?.matches?.("input, textarea") && !target.closest("#world")) return;

  const cd = e.clipboardData;
  if (!cd) return;

  const imageItem = Array.from(cd.items || []).find((i) => i.type && i.type.startsWith("image/"));
  const imageFile = Array.from(cd.files || []).find((f) => f.type.startsWith("image/"));
  const file = imageItem?.getAsFile?.() || imageFile || null;

  if (file) {
    e.preventDefault();
    await attachImageToSelected(file);
    return;
  }

  if (state.editingNodeId) return;

  const text = cd.getData("text/plain");
  if (text && state.selectedNodeId) {
    e.preventDefault();
    startEditText(state.selectedNodeId, { placeCaretEnd: true });
    document.execCommand?.("insertText", false, text);
    cb.onScheduleSave();
  }
}

// ---------- Zoom / Pan / Focus ----------

export function setZoom(z: number, centerX?: number, centerY?: number): void {
  const rect = canvasWrap().getBoundingClientRect();
  const cx = centerX ?? rect.width / 2;
  const cy = centerY ?? rect.height / 2;
  const prev = state.zoom;
  state.zoom = Math.min(2.5, Math.max(0.25, z));
  state.pan.x = cx - ((cx - state.pan.x) / prev) * state.zoom;
  state.pan.y = cy - ((cy - state.pan.y) / prev) * state.zoom;
  applyView();
  cacheActiveViewLocally();
}

export function zoomFit(): void {
  const map = activeMap();
  if (!map || !map.nodes.length) {
    state.pan = { x: 0, y: 0 };
    state.zoom = 1;
    applyView();
    return;
  }
  const hidden = getHiddenNodeIds();
  let minX = Infinity,
    minY = Infinity,
    maxX = -Infinity,
    maxY = -Infinity;
  let any = false;
  map.nodes.forEach((n) => {
    if (hidden.has(n.id)) return;
    any = true;
    const r = nodeRect(n);
    minX = Math.min(minX, r.x);
    minY = Math.min(minY, r.y);
    maxX = Math.max(maxX, r.x + r.w);
    maxY = Math.max(maxY, r.y + r.h);
  });
  if (!any) return;
  const rect = canvasWrap().getBoundingClientRect();
  const pad = 80;
  const w = maxX - minX || 1;
  const h = maxY - minY || 1;
  const zx = (rect.width - pad * 2) / w;
  const zy = (rect.height - pad * 2) / h;
  state.zoom = Math.min(1.5, Math.max(0.3, Math.min(zx, zy)));
  state.pan.x = pad - minX * state.zoom + (rect.width - pad * 2 - w * state.zoom) / 2;
  state.pan.y = pad - minY * state.zoom + (rect.height - pad * 2 - h * state.zoom) / 2;
  applyView();
  cacheActiveViewLocally();
}

export function focusNodeOnCanvas(nodeId: string): void {
  const node = getNode(nodeId);
  if (!node) return;
  selectNode(nodeId, true);
  const rect = canvasWrap().getBoundingClientRect();
  const r = nodeRect(node);
  state.zoom = Math.max(0.85, Math.min(1.2, state.zoom));
  state.pan.x = rect.width / 2 - r.cx * state.zoom;
  state.pan.y = rect.height / 2 - r.cy * state.zoom;
  applyView();
  cacheActiveViewLocally();
}

export function setTool(tool: CanvasTool): void {
  state.tool = tool;
  state.connectFrom = null;
  state.disconnectFrom = null;
  document.querySelectorAll<HTMLButtonElement>(".tool[data-tool]").forEach((btn) => {
    btn.classList.toggle("active", btn.dataset.tool === tool);
  });
  const wrap = canvasWrap();
  wrap.classList.remove("tool-node", "tool-connect", "tool-disconnect");
  if (tool === "node") wrap.classList.add("tool-node");
  if (tool === "connect") wrap.classList.add("tool-connect");
  if (tool === "disconnect") wrap.classList.add("tool-disconnect");

  const hints: Record<CanvasTool, string> = {
    select:
      "Setas (↑↓←→) ou arrastar no vazio movem a tela · Clique no texto para editar · Enter novo parágrafo · Esc finaliza · Botão direito cria nó ligado",
    node: "Clique no canvas para criar um novo nó",
    connect: "Clique em um nó e depois em outro para ligá-los",
    disconnect: "Clique em dois nós ligados, ou numa linha, para desligar",
  };
  statusHint().textContent = hints[tool];
}

export function triggerAutoOrganize(): void {
  autoOrganizeLayout(world(), getHiddenNodeIds, finishEditIfAny, () => {
    renderAll();
    zoomFit();
    cb.onScheduleSave();
  });
}

// ---------- Canvas DOM Event Wiring ----------

function bindCanvasEvents(): void {
  const wrap = canvasWrap();

  window.addEventListener("pointerup", () => {
    if (pointerStartedInText) {
      window.setTimeout(() => {
        pointerStartedInText = false;
      }, 40);
    }
  });

  wrap.addEventListener("dblclick", (e) => {
    if ((e.target as HTMLElement).closest(".node")) return;
    const p = screenToWorld(e.clientX, e.clientY);
    const node = addNodeAt(p.x, p.y);
    if (node) startEditText(node.id, { selectAll: true });
  });

  wrap.addEventListener("click", (e) => {
    if (pointerStartedInText) {
      pointerStartedInText = false;
      return;
    }
    if (didCanvasPanDrag) {
      didCanvasPanDrag = false;
      return;
    }
    const target = e.target as HTMLElement;
    if (target.closest(".node, path, .popover")) return;
    closePopovers();
    if (state.tool === "node") {
      const p = screenToWorld(e.clientX, e.clientY);
      const node = addNodeAt(p.x, p.y);
      if (node) startEditText(node.id, { selectAll: true });
      return;
    }
    finishEditIfAny();
    state.selectedNodeId = null;
    state.selectedEdgeId = null;
    state.connectFrom = null;
    state.disconnectFrom = null;
    renderAll();
  });

  // Invariant #5: right click on text = native spellcheck menu; on empty canvas = new connected node
  wrap.addEventListener("contextmenu", (e) => {
    const target = e.target as HTMLElement;
    if (target.closest(".node-text, [contenteditable=true]")) return;
    e.preventDefault();
    if (target.closest(".node")) return;
    createConnectedAt(e.clientX, e.clientY);
  });

  // Smooth keyboard navigation: Space+drag + Arrow keys (Shift for faster glide), zero disk saves!
  let spaceDown = false;
  const heldArrows = new Set<string>();
  let shiftHeld = false;
  let arrowRafId: number | null = null;
  let lastArrowFrameTs = 0;

  const isOverlayOpen = (): boolean =>
    Boolean(document.querySelector(".modal-overlay:not(.hidden)"));

  const tickArrowPan = (ts: number) => {
    if (!heldArrows.size || state.view !== "canvas" || state.editingNodeId || isOverlayOpen()) {
      arrowRafId = null;
      return;
    }
    const dt = lastArrowFrameTs ? Math.min(0.05, (ts - lastArrowFrameTs) / 1000) : 0.016;
    lastArrowFrameTs = ts;
    const speed = shiftHeld ? 1500 : 680;
    const step = speed * dt;

    if (heldArrows.has("ArrowLeft")) state.pan.x += step;
    if (heldArrows.has("ArrowRight")) state.pan.x -= step;
    if (heldArrows.has("ArrowUp")) state.pan.y += step;
    if (heldArrows.has("ArrowDown")) state.pan.y -= step;

    applyView();
    cacheActiveViewLocally();
    arrowRafId = requestAnimationFrame(tickArrowPan);
  };

  window.addEventListener("keydown", (e) => {
    const t = e.target as HTMLElement;
    const inEditable = Boolean(
      state.editingNodeId || t?.matches?.("input, textarea, select, [contenteditable=true]")
    );
    if (e.key === "Shift") shiftHeld = true;

    if (e.code === "Space" && !inEditable && state.view === "canvas" && !isOverlayOpen()) {
      spaceDown = true;
      e.preventDefault();
      return;
    }

    if (
      (e.key === "ArrowUp" ||
        e.key === "ArrowDown" ||
        e.key === "ArrowLeft" ||
        e.key === "ArrowRight") &&
      !inEditable &&
      !e.ctrlKey &&
      !e.metaKey &&
      !e.altKey &&
      state.view === "canvas" &&
      !isOverlayOpen()
    ) {
      e.preventDefault();
      shiftHeld = e.shiftKey;
      heldArrows.add(e.key);
      if (arrowRafId === null) {
        lastArrowFrameTs = 0;
        arrowRafId = requestAnimationFrame(tickArrowPan);
      }
    }
  });

  window.addEventListener("keyup", (e) => {
    if (e.code === "Space") spaceDown = false;
    if (e.key === "Shift") shiftHeld = false;
    heldArrows.delete(e.key);
  });

  window.addEventListener("blur", () => {
    spaceDown = false;
    shiftHeld = false;
    heldArrows.clear();
  });

  function startPan(e: PointerEvent, requireThreshold = false) {
    const startClientX = e.clientX;
    const startClientY = e.clientY;
    const originPanX = state.pan.x;
    const originPanY = state.pan.y;
    let active = !requireThreshold;
    if (active) {
      state.panning = { x: startClientX - originPanX, y: startClientY - originPanY };
      wrap.classList.add("panning");
    }

    const onMove = (ev: PointerEvent) => {
      const dx = ev.clientX - startClientX;
      const dy = ev.clientY - startClientY;
      if (!active) {
        if (Math.hypot(dx, dy) < 5) return;
        active = true;
        didCanvasPanDrag = true;
        state.panning = { x: startClientX - originPanX, y: startClientY - originPanY };
        wrap.classList.add("panning");
      }
      if (!state.panning) return;
      state.pan.x = ev.clientX - state.panning.x;
      state.pan.y = ev.clientY - state.panning.y;
      applyView();
    };
    const onUp = () => {
      const moved = active;
      state.panning = null;
      wrap.classList.remove("panning");
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
      if (moved) {
        cacheActiveViewLocally();
      }
    };
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
  }

  wrap.addEventListener("pointerdown", (e) => {
    const target = e.target as HTMLElement;
    if (target.closest(".node, path, .popover")) return;
    if (e.pointerType === "touch") return; // Handled by dedicated multi-touch pan/pinch/long-press
    if (e.button === 1 || (e.button === 0 && (e.altKey || spaceDown))) {
      e.preventDefault();
      didCanvasPanDrag = true;
      startPan(e, false);
      return;
    }
    // Left-click drag on empty canvas in Move mode pans naturally (zero disk save!)
    if (e.button === 0 && state.tool === "select") {
      didCanvasPanDrag = false;
      startPan(e, true);
    }
  });

  // Mobile / Touch support: 1-finger pan on empty canvas, 2-finger pinch-to-zoom, 550ms long-press to create node
  let touchMode: "none" | "pan" | "pinch" = "none";
  let longPressTimer: number | undefined;
  let touchStartX = 0;
  let touchStartY = 0;
  let panOriginX = 0;
  let panOriginY = 0;
  let pinchStartDist = 0;
  let pinchStartZoom = 1;
  let pinchLastMidX = 0;
  let pinchLastMidY = 0;

  const clearLongPress = () => {
    if (longPressTimer !== undefined) {
      window.clearTimeout(longPressTimer);
      longPressTimer = undefined;
    }
  };

  wrap.addEventListener(
    "touchstart",
    (e) => {
      const target = e.target as HTMLElement;
      if (e.touches.length === 2) {
        clearLongPress();
        touchMode = "pinch";
        const [t0, t1] = [e.touches[0], e.touches[1]];
        pinchStartDist = Math.hypot(t1.clientX - t0.clientX, t1.clientY - t0.clientY) || 1;
        pinchStartZoom = state.zoom;
        pinchLastMidX = (t0.clientX + t1.clientX) / 2;
        pinchLastMidY = (t0.clientY + t1.clientY) / 2;
        e.preventDefault();
        return;
      }

      if (e.touches.length === 1 && !target.closest(".node, .popover")) {
        const t = e.touches[0];
        touchMode = "pan";
        touchStartX = t.clientX;
        touchStartY = t.clientY;
        panOriginX = state.pan.x;
        panOriginY = state.pan.y;
        clearLongPress();
        longPressTimer = window.setTimeout(() => {
          longPressTimer = undefined;
          touchMode = "none";
          createConnectedAt(touchStartX, touchStartY);
        }, 550);
      }
    },
    { passive: false }
  );

  wrap.addEventListener(
    "touchmove",
    (e) => {
      if (touchMode === "pinch" && e.touches.length === 2) {
        e.preventDefault();
        const [t0, t1] = [e.touches[0], e.touches[1]];
        const dist = Math.hypot(t1.clientX - t0.clientX, t1.clientY - t0.clientY) || 1;
        const midX = (t0.clientX + t1.clientX) / 2;
        const midY = (t0.clientY + t1.clientY) / 2;
        const rect = wrap.getBoundingClientRect();

        state.pan.x += midX - pinchLastMidX;
        state.pan.y += midY - pinchLastMidY;
        pinchLastMidX = midX;
        pinchLastMidY = midY;

        const targetZoom = pinchStartZoom * (dist / pinchStartDist);
        setZoom(targetZoom, midX - rect.left, midY - rect.top);
        return;
      }

      if (touchMode === "pan" && e.touches.length === 1) {
        const t = e.touches[0];
        const dx = t.clientX - touchStartX;
        const dy = t.clientY - touchStartY;
        if (Math.hypot(dx, dy) > 8) {
          clearLongPress();
          e.preventDefault();
          state.pan.x = panOriginX + dx;
          state.pan.y = panOriginY + dy;
          applyView();
        }
      }
    },
    { passive: false }
  );

  const endTouch = () => {
    clearLongPress();
    if (touchMode !== "none") {
      touchMode = "none";
      cacheActiveViewLocally();
    }
  };
  wrap.addEventListener("touchend", endTouch);
  wrap.addEventListener("touchcancel", endTouch);

  // Invariant #4: wheel over focused/editing card with overflow scrolls text instead of zooming
  wrap.addEventListener(
    "wheel",
    (e) => {
      const card = (e.target as HTMLElement).closest(".node.selected, .node.editing");
      const body = card?.querySelector<HTMLElement>(".node-body");
      if (body && body.scrollHeight > body.clientHeight + 2) {
        return;
      }
      e.preventDefault();
      const rect = wrap.getBoundingClientRect();
      const factor = e.deltaY > 0 ? 0.9 : 1.1;
      setZoom(state.zoom * factor, e.clientX - rect.left, e.clientY - rect.top);
    },
    { passive: false }
  );
}
