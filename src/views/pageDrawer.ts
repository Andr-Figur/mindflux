import { api } from "../api";
import { activeMap, getNode, state } from "../state";
import type { NodeKind, NodeStatus } from "../types";
import { $, escapeHtml, nodePlainText, renderMarkdownSafe, todayYmd, toast } from "../utils";

export interface PageDrawerCallbacks {
  onNodeMutated: () => void;
  onJumpToLink: (ref: string) => void;
}

let cb: PageDrawerCallbacks;
let pageSaveTimer: number | undefined;
let currentPageMapId: string | null = null;
let currentPageNodeId: string | null = null;

export function initPageDrawer(callbacks: PageDrawerCallbacks): void {
  cb = callbacks;

  $("#btn-close-drawer")?.addEventListener("click", closeNodeDrawer);
  $("#btn-open-page")?.addEventListener("click", () => {
    if (!state.selectedNodeId) {
      toast("Selecione uma caixinha primeiro");
      return;
    }
    void openNodeDrawer(state.selectedNodeId);
  });

  // Metadata fields
  $<HTMLSelectElement>("#node-status")?.addEventListener("change", (e) => {
    const node = getNode(state.drawerNodeId);
    if (!node) return;
    node.status = (e.target as HTMLSelectElement).value as NodeStatus;
    node.doneAt = node.status === "feito" ? todayYmd() : null;
    cb.onNodeMutated();
  });

  $<HTMLSelectElement>("#node-kind")?.addEventListener("change", (e) => {
    const node = getNode(state.drawerNodeId);
    if (!node) return;
    node.kind = (e.target as HTMLSelectElement).value as NodeKind;
    cb.onNodeMutated();
  });

  $<HTMLSelectElement>("#node-area")?.addEventListener("change", (e) => {
    const node = getNode(state.drawerNodeId);
    if (!node) return;
    const v = (e.target as HTMLSelectElement).value;
    node.area = v || null;
    cb.onNodeMutated();
  });

  $<HTMLSelectElement>("#node-priority")?.addEventListener("change", (e) => {
    const node = getNode(state.drawerNodeId);
    if (!node) return;
    node.priority = Number((e.target as HTMLSelectElement).value) || 2;
    cb.onNodeMutated();
  });

  $<HTMLInputElement>("#node-due")?.addEventListener("change", (e) => {
    const node = getNode(state.drawerNodeId);
    if (!node) return;
    node.due = (e.target as HTMLInputElement).value || null;
    cb.onNodeMutated();
  });

  $<HTMLInputElement>("#node-start")?.addEventListener("change", (e) => {
    const node = getNode(state.drawerNodeId);
    if (!node) return;
    node.start = (e.target as HTMLInputElement).value || null;
    cb.onNodeMutated();
  });

  $<HTMLInputElement>("#node-next")?.addEventListener("change", (e) => {
    const node = getNode(state.drawerNodeId);
    if (!node) return;
    node.next = (e.target as HTMLInputElement).checked;
    cb.onNodeMutated();
  });

  // Tags
  const addTag = () => {
    const input = $<HTMLInputElement>("#node-tag-input");
    const node = getNode(state.drawerNodeId);
    if (!input || !node) return;
    const val = input.value.trim().replace(/^#/, "");
    if (!val) return;
    if (!node.tags.includes(val)) {
      node.tags.push(val);
      renderTagsChips();
      cb.onNodeMutated();
    }
    input.value = "";
  };
  $("#btn-add-tag")?.addEventListener("click", addTag);
  $("#node-tag-input")?.addEventListener("keydown", (e) => {
    e.stopPropagation();
    if (e.key === "Enter") {
      e.preventDefault();
      addTag();
    }
  });

  // Cross-map links
  $<HTMLSelectElement>("#link-target-map")?.addEventListener("change", populateLinkNodesSelect);
  $("#btn-add-link")?.addEventListener("click", () => {
    const node = getNode(state.drawerNodeId);
    const mapSel = $<HTMLSelectElement>("#link-target-map");
    const nodeSel = $<HTMLSelectElement>("#link-target-node");
    if (!node || !mapSel?.value || !nodeSel?.value) return;
    const ref = `${mapSel.value}/${nodeSel.value}`;
    if (!node.links.includes(ref)) {
      node.links.push(ref);
      renderLinksChips();
      cb.onNodeMutated();
      toast(`Link criado para ${ref}`);
    }
  });

  // Markdown mode switcher (Edit / Split / Preview)
  document.querySelectorAll<HTMLButtonElement>("[data-md-mode]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const mode = btn.dataset.mdMode || "edit";
      document
        .querySelectorAll("[data-md-mode]")
        .forEach((b) => b.classList.toggle("active", b === btn));
      const ws = $("#md-workspace");
      if (ws) {
        ws.className = `md-workspace mode-${mode}`;
      }
      updateMarkdownPreview();
    });
  });

  // Markdown editor live preview + debounced save to paginas/<id>.md
  const editor = $<HTMLTextAreaElement>("#node-page-editor");
  editor?.addEventListener("input", () => {
    updateMarkdownPreview();
    schedulePageSave();
  });
  editor?.addEventListener("keydown", (e) => e.stopPropagation());
}

function updateMarkdownPreview(): void {
  const editor = $<HTMLTextAreaElement>("#node-page-editor");
  const preview = $("#node-page-preview");
  if (!editor || !preview) return;
  preview.innerHTML = editor.value.trim()
    ? renderMarkdownSafe(editor.value)
    : '<p class="empty-md">Nenhum conteúdo na página ainda.</p>';
}

function schedulePageSave(): void {
  window.clearTimeout(pageSaveTimer);
  const mapId = currentPageMapId;
  const nodeId = currentPageNodeId;
  const body = $<HTMLTextAreaElement>("#node-page-editor")?.value ?? "";
  if (!mapId || !nodeId) return;

  pageSaveTimer = window.setTimeout(async () => {
    try {
      const saved = await api.saveNodePage(mapId, nodeId, body);
      const map = state.maps.find((m) => m.id === mapId);
      if (map && saved.diskMtimeMs != null) {
        map.diskMtimeMs = saved.diskMtimeMs;
      }
      const node = getNode(nodeId);
      if (node && !node.page) {
        node.page = saved.path;
        cb.onNodeMutated();
      }
    } catch (err) {
      toast(`Erro ao salvar página: ${err}`);
    }
  }, 450);
}

function populateAreasSelect(currentArea: string | null): void {
  const sel = $<HTMLSelectElement>("#node-area");
  if (!sel) return;
  sel.innerHTML = `<option value="">(Sem área)</option>`;
  const areas = [...state.config.areas];
  if (currentArea && !areas.includes(currentArea)) areas.push(currentArea);
  areas.forEach((a) => {
    const opt = document.createElement("option");
    opt.value = a;
    opt.textContent = a;
    if (a === currentArea) opt.selected = true;
    sel.appendChild(opt);
  });
}

function populateLinkMapsSelect(): void {
  const mapSel = $<HTMLSelectElement>("#link-target-map");
  if (!mapSel) return;
  mapSel.innerHTML = "";
  state.maps.forEach((m) => {
    const opt = document.createElement("option");
    opt.value = m.id;
    opt.textContent = `${m.title} (${m.id})`;
    mapSel.appendChild(opt);
  });
  populateLinkNodesSelect();
}

function populateLinkNodesSelect(): void {
  const mapSel = $<HTMLSelectElement>("#link-target-map");
  const nodeSel = $<HTMLSelectElement>("#link-target-node");
  if (!mapSel || !nodeSel) return;
  const targetMap = state.maps.find((m) => m.id === mapSel.value);
  nodeSel.innerHTML = "";
  if (!targetMap) return;
  targetMap.nodes.forEach((n) => {
    const opt = document.createElement("option");
    opt.value = n.id;
    opt.textContent = `${nodePlainText(n).slice(0, 40) || n.id} (${n.id})`;
    nodeSel.appendChild(opt);
  });
}

function renderTagsChips(): void {
  const wrap = $("#node-tags-list");
  const node = getNode(state.drawerNodeId);
  if (!wrap || !node) return;
  wrap.innerHTML = "";
  node.tags.forEach((t) => {
    const chip = document.createElement("span");
    chip.className = "chip";
    chip.innerHTML = `#${escapeHtml(t)} <button type="button" aria-label="Remover">×</button>`;
    chip.querySelector("button")?.addEventListener("click", () => {
      node.tags = node.tags.filter((x) => x !== t);
      renderTagsChips();
      cb.onNodeMutated();
    });
    wrap.appendChild(chip);
  });
}

function renderLinksChips(): void {
  const wrap = $("#node-links-list");
  const node = getNode(state.drawerNodeId);
  if (!wrap || !node) return;
  wrap.innerHTML = "";
  node.links.forEach((ref) => {
    const chip = document.createElement("span");
    chip.className = "chip chip-link";
    chip.innerHTML = `<button type="button" class="chip-jump" title="Ir para ${escapeHtml(ref)}">↗ ${escapeHtml(ref)}</button><button type="button" class="chip-del" aria-label="Remover">×</button>`;
    chip.querySelector(".chip-jump")?.addEventListener("click", () => cb.onJumpToLink(ref));
    chip.querySelector(".chip-del")?.addEventListener("click", () => {
      node.links = node.links.filter((x) => x !== ref);
      renderLinksChips();
      cb.onNodeMutated();
    });
    wrap.appendChild(chip);
  });
}

export async function openNodeDrawer(nodeId: string): Promise<void> {
  const map = activeMap();
  const node = getNode(nodeId, map);
  if (!map || !node) return;

  // Close inbox drawer if open
  $("#inbox-drawer")?.classList.add("hidden");

  state.drawerNodeId = nodeId;
  currentPageMapId = map.id;
  currentPageNodeId = nodeId;

  const drawer = $("#page-drawer");
  drawer?.classList.remove("hidden");

  $("#drawer-node-title")!.textContent = nodePlainText(node).split("\n")[0].slice(0, 60) || "Caixa sem texto";
  $("#drawer-node-meta")!.textContent = `${map.id}/${node.id}`;
  $("#drawer-page-id")!.textContent = node.id;

  $<HTMLSelectElement>("#node-status")!.value = node.status || "ideia";
  $<HTMLSelectElement>("#node-kind")!.value = node.kind || "ideia";
  populateAreasSelect(node.area);
  $<HTMLSelectElement>("#node-priority")!.value = String(node.priority || 2);
  $<HTMLInputElement>("#node-due")!.value = node.due || "";
  $<HTMLInputElement>("#node-start")!.value = node.start || "";
  $<HTMLInputElement>("#node-next")!.checked = Boolean(node.next);

  renderTagsChips();
  populateLinkMapsSelect();
  renderLinksChips();

  const editor = $<HTMLTextAreaElement>("#node-page-editor")!;
  editor.lang = state.spellLang;
  editor.value = "";
  updateMarkdownPreview();

  try {
    const pageData = await api.loadNodePage(map.id, node.id);
    if (state.drawerNodeId === nodeId) {
      editor.value = pageData.body || "";
      updateMarkdownPreview();
    }
  } catch (err) {
    console.warn("Falha ao carregar página:", err);
  }
}

export function closeNodeDrawer(): void {
  state.drawerNodeId = null;
  currentPageMapId = null;
  currentPageNodeId = null;
  $("#page-drawer")?.classList.add("hidden");
}
