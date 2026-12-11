import "./styles.css";
import { api } from "./api";
import {
  addNodeAt,
  attachImageToSelected,
  deleteSelected,
  finishEditIfAny,
  focusNodeOnCanvas,
  handlePaste,
  handleTypeToEdit,
  initCanvas,
  loadCachedView,
  removeEdge,
  renderAll,
  renderNodes,
  screenToWorld,
  selectNode,
  setTool,
  setZoom,
  triggerAutoOrganize,
  zoomFit,
} from "./canvas/canvas";
import {
  applyColorToSelected,
  applyFormat,
  bindRichTextToolbar,
  buildPalettes,
  populateFontControls,
  setSpellLang,
} from "./canvas/richtext";
import { activeMap, getMapById, state } from "./state";
import { saveMapWithConflictCheck } from "./saveMap";
import type { AppView, NodeStatus, ThemeMode, WorkspaceStatus } from "./types";
import { $, closePopovers, todayYmd, toast } from "./utils";
import { closeInboxDrawer, initInboxDrawer, openInboxDrawer, refreshInbox } from "./views/inboxDrawer";
import { renderKanbanView } from "./views/kanbanView";
import { type ExecutionViewCallbacks, renderObjectivesView } from "./views/objectivesView";
import { closeNodeDrawer, initPageDrawer, openNodeDrawer } from "./views/pageDrawer";
import { closeProposalsModal, initProposalsModal, refreshProposals } from "./views/proposalsModal";
import { closeSearchModal, initSearchModal, openSearchModal } from "./views/searchModal";
import {
  closeLibrary,
  initTabs,
  openLibrary,
  openVidaMapAction,
  renderLibraryList,
  renderTabs,
  shouldIgnorePopoverClick,
} from "./views/tabs";
import { renderTodayWeekView } from "./views/todayWeekView";
import { renderWeeklyReviewView } from "./views/weeklyReviewView";

let saveDebounceTimer: number | undefined;
let configDebounceTimer: number | undefined;
let currentPlatform = "desktop";
let lastWorkspaceStatus: WorkspaceStatus | null = null;

// ---------- Theme ----------

function applyTheme(theme: ThemeMode, persist = true): void {
  state.theme = theme;
  state.config.theme = theme;
  document.documentElement.setAttribute("data-theme", theme);
  const btn = $("#btn-theme");
  if (btn) {
    btn.textContent = theme === "dark" ? "☀️" : "🌙";
    btn.title = theme === "dark" ? "Mudar para tema claro" : "Mudar para tema escuro";
  }
  if (persist) scheduleConfigSave();
}

// ---------- Persistence (debounced atomic Rust disk writes) ----------

function setSaveIndicator(status: "saving" | "saved" | "error"): void {
  const el = $("#save-indicator");
  if (!el) return;
  el.classList.remove("saving", "error");
  if (status === "saving") {
    el.textContent = "Salvando…";
    el.classList.add("saving");
  } else if (status === "error") {
    el.textContent = "Erro ao salvar";
    el.classList.add("error");
  } else {
    el.textContent = "✓ Salvo em disco";
  }
}

function scheduleConfigSave(): void {
  window.clearTimeout(configDebounceTimer);
  configDebounceTimer = window.setTimeout(async () => {
    state.config.openIds = [...state.openIds];
    state.config.activeMapId = state.activeMapId;
    try {
      await api.updateConfig(state.config);
    } catch {
      /* ignore */
    }
  }, 250);
}

function scheduleActiveMapSave(): void {
  const map = activeMap();
  if (!map) return;
  map.view = { panX: state.pan.x, panY: state.pan.y, zoom: state.zoom };
  state.dirtyMapIds.add(map.id);
  setSaveIndicator("saving");

  window.clearTimeout(saveDebounceTimer);
  const targetId = map.id;
  saveDebounceTimer = window.setTimeout(() => void flushSaveMap(targetId), 550);
}

async function flushSaveMap(mapId: string): Promise<void> {
  const map = getMapById(mapId);
  if (!map) return;
  try {
    const saved = await saveMapWithConflictCheck(map, () => {
      renderTabs();
      renderAll();
      renderLibraryList();
    });
    if (saved) {
      state.dirtyMapIds.delete(mapId);
      setSaveIndicator("saved");
    }
  } catch (err) {
    console.error("Erro ao salvar mapa:", err);
    setSaveIndicator("error");
    toast(`Erro ao salvar mapa: ${err}`, 3500);
  }
}

// ---------- Navigation / Switching ----------

function switchMap(id: string): void {
  const prev = activeMap();
  if (prev && state.dirtyMapIds.has(prev.id)) {
    void flushSaveMap(prev.id);
  }
  finishEditIfAny();
  closeNodeDrawer();

  const map = getMapById(id);
  if (!map) return;
  if (!state.openIds.includes(id)) state.openIds.push(id);
  state.activeMapId = id;
  state.selectedNodeId = map.nodes[0]?.id ?? null;
  state.selectedEdgeId = null;
  state.connectFrom = null;
  state.disconnectFrom = null;
  const cached = loadCachedView(map.id);
  state.pan.x = cached?.panX ?? map.view?.panX ?? 0;
  state.pan.y = cached?.panY ?? map.view?.panY ?? 0;
  state.zoom = cached?.zoom ?? map.view?.zoom ?? 1;

  renderTabs();
  renderAll();
  renderLibraryList();
  scheduleConfigSave();
}

function switchView(view: AppView): void {
  finishEditIfAny();
  closePopovers();
  state.view = view;

  document.querySelectorAll<HTMLButtonElement>(".nav-pill").forEach((b) => {
    b.classList.toggle("active", b.dataset.view === view);
  });
  document.querySelectorAll<HTMLButtonElement>("[data-mob-view]").forEach((b) => {
    b.classList.toggle("active", b.dataset.mobView === view);
  });

  const isCanvas = view === "canvas";
  $("#map-bar")?.classList.toggle("hidden", !isCanvas);
  $("#canvas-toolbar")?.classList.toggle("hidden", !isCanvas);

  const panes: AppView[] = ["canvas", "objectives", "kanban", "today", "review"];
  panes.forEach((p) => {
    $(`#view-${p}`)?.classList.toggle("hidden", p !== view);
  });

  if (view === "canvas") {
    renderAll();
  } else if (view === "objectives") {
    void renderObjectivesView(execCallbacks);
  } else if (view === "kanban") {
    renderKanbanView(execCallbacks);
  } else if (view === "today") {
    void renderTodayWeekView(execCallbacks);
  } else if (view === "review") {
    void renderWeeklyReviewView(execCallbacks);
  }
}

function jumpToNode(mapId: string, nodeId: string | null, openDrawer = false): void {
  if (!getMapById(mapId)) {
    toast(`Mapa "${mapId}" não encontrado`);
    return;
  }
  switchView("canvas");
  if (state.activeMapId !== mapId) {
    switchMap(mapId);
  }
  if (nodeId) {
    focusNodeOnCanvas(nodeId);
    if (openDrawer) void openNodeDrawer(nodeId);
  }
}

function jumpToRef(ref: string): void {
  const [mapId, nodeId] = ref.split("/");
  if (mapId) jumpToNode(mapId, nodeId || null, false);
}

const execCallbacks: ExecutionViewCallbacks = {
  onJumpToNode: (mapId, nodeId, openDrawer) => jumpToNode(mapId, nodeId, Boolean(openDrawer)),
  onOpenVidaMap: async () => {
    switchView("canvas");
    await openVidaMapAction();
  },
  onRefreshAll: async () => {
    await loadWorkspaceData();
  },
  onSaveConfig: scheduleConfigSave,
};

// ---------- Workspace Boot & Folder Picker ----------

function showWorkspaceOverlay(status: WorkspaceStatus): void {
  lastWorkspaceStatus = status;
  currentPlatform = status.platform || currentPlatform;
  const overlay = $("#workspace-overlay");
  const errEl = $("#workspace-error");
  const suggestedBtn = $<HTMLButtonElement>("#btn-use-suggested");
  const fallbackBtn = $<HTMLButtonElement>("#btn-use-fallback");
  const pickBtn = $<HTMLButtonElement>("#btn-pick-folder");
  const androidForm = $<HTMLFormElement>("#android-path-form");
  const androidInput = $<HTMLInputElement>("#android-path-input");
  const hintEl = $("#setup-hint");
  const retryBtn = $<HTMLButtonElement>("#btn-retry-workspace");
  if (!overlay) return;

  const isAndroid = status.platform === "android";
  overlay.classList.remove("hidden");

  if (errEl) {
    if (status.error) {
      errEl.textContent = status.error;
      errEl.classList.remove("hidden");
    } else {
      errEl.classList.add("hidden");
    }
  }
  if (suggestedBtn) {
    if (status.suggestedDrivePath) {
      suggestedBtn.textContent = isAndroid
        ? `☁️ Pasta sincronizada (DriveSync): Documents/MindFlux`
        : `🚀 Usar ${status.suggestedDrivePath}`;
      suggestedBtn.dataset.path = status.suggestedDrivePath;
      suggestedBtn.classList.remove("hidden");
    } else {
      suggestedBtn.classList.add("hidden");
    }
  }
  if (fallbackBtn) {
    if (isAndroid && status.fallbackLocalPath) {
      fallbackBtn.textContent = "📱 Usar pasta interna do app (sem permissão extra)";
      fallbackBtn.dataset.path = status.fallbackLocalPath;
      fallbackBtn.classList.remove("hidden");
    } else {
      fallbackBtn.classList.add("hidden");
    }
  }
  if (pickBtn) {
    pickBtn.classList.toggle("hidden", isAndroid);
  }
  if (androidForm && androidInput) {
    androidForm.classList.toggle("hidden", !isAndroid);
    androidInput.value = status.path || status.suggestedDrivePath || "/storage/emulated/0/Documents/MindFlux";
  }
  if (hintEl && isAndroid) {
    hintEl.innerHTML =
      "Para sincronizar com o <code>G:\\Meu Drive\\MindFlux</code> do PC, use o <strong>DriveSync</strong> ou <strong>FolderSync</strong> espelhando <code>Meu Drive/MindFlux</code> com <code>Documents/MindFlux</code> no celular (e libere <em>Acesso a todos os arquivos</em> nas configurações do app).";
  }
  if (retryBtn) {
    retryBtn.classList.toggle("hidden", !status.configured);
  }
}

function hideWorkspaceOverlay(): void {
  $("#workspace-overlay")?.classList.add("hidden");
}

async function selectWorkspaceFolder(path: string): Promise<void> {
  try {
    const status = await api.setWorkspaceDir(path);
    if (status.accessible) {
      state.workspacePath = status.path;
      hideWorkspaceOverlay();
      await loadWorkspaceData();
      toast(`Pasta conectada: ${status.path}`);
    } else {
      showWorkspaceOverlay(status);
    }
  } catch (err) {
    toast(`Erro ao configurar pasta: ${err}`);
  }
}

async function loadWorkspaceData(): Promise<void> {
  const folderBtn = $("#btn-workspace-folder");
  if (folderBtn && state.workspacePath) {
    folderBtn.title = `Pasta atual: ${state.workspacePath} (clique para trocar)`;
  }

  let maps = await api.listMaps();
  if (!maps.length) {
    const first = await api.createMap("Meu primeiro mapa");
    maps = [first];
  }
  state.maps = maps;
  state.imageCache.clear();

  const validOpen = (state.config.openIds || []).filter((id) =>
    state.maps.some((m) => m.id === id)
  );
  state.openIds = validOpen.length ? validOpen : [state.maps[0].id];
  state.activeMapId =
    state.config.activeMapId && state.openIds.includes(state.config.activeMapId)
      ? state.config.activeMapId
      : state.openIds[0];

  const active = activeMap();
  if (active) {
    const cached = loadCachedView(active.id);
    state.pan.x = cached?.panX ?? active.view?.panX ?? 0;
    state.pan.y = cached?.panY ?? active.view?.panY ?? 0;
    state.zoom = cached?.zoom ?? active.view?.zoom ?? 1;
    state.selectedNodeId = active.nodes[0]?.id ?? null;
  }

  renderTabs();
  renderAll();
  renderLibraryList();
  await refreshInbox();
  await refreshProposals();
}

// ---------- Export / Import ----------

async function handleExport(kind: string): Promise<void> {
  const map = activeMap();
  try {
    if (kind === "json" && map) {
      const content = await api.exportPortableJson(map.id);
      const target = await api.saveFileDialog(`${map.id}.json`, "MindFlux JSON", ["json"]);
      if (!target) return;
      await api.writeExportFile(target, content);
      toast("JSON portátil salvo!");
    } else if (kind === "md" && map) {
      await flushSaveMap(map.id);
      const content = await api.exportMapMarkdown(map.id);
      const target = await api.saveFileDialog(`${map.id}.md`, "Markdown", ["md"]);
      if (!target) return;
      await api.writeExportFile(target, content);
      toast("Markdown exportado!");
    } else if (kind === "ics") {
      const content = await api.exportIcs();
      const target = await api.saveFileDialog(
        `mindflux-${todayYmd()}.ics`,
        "Calendário iCalendar",
        ["ics"]
      );
      if (!target) return;
      await api.writeExportFile(target, content);
      toast("Calendário .ics exportado!");
    }
  } catch (err) {
    toast(`Falha na exportação: ${err}`);
  }
}

async function handleImportJsonFile(file: File): Promise<void> {
  try {
    const raw = await file.text();
    const imported = await api.importJson(raw);
    await loadWorkspaceData();
    if (imported.length) {
      const last = imported[imported.length - 1];
      if (!state.openIds.includes(last.id)) state.openIds.push(last.id);
      switchMap(last.id);
    }
    toast(`${imported.length} mapa(s) importado(s) e convertidos para arquivos v4!`);
  } catch (err) {
    toast(`Falha ao importar JSON: ${err}`, 3500);
  }
}

// ---------- Popover helper ----------

function togglePopover(selector: string, ev?: Event): void {
  const el = $(selector);
  if (!el) return;
  const wasHidden = el.classList.contains("hidden");
  closePopovers();
  if (wasHidden) el.classList.remove("hidden");
  ev?.stopPropagation();
}

// ---------- Boot ----------

async function boot(): Promise<void> {
  populateFontControls();
  buildPalettes();
  bindRichTextToolbar();

  initCanvas({
    onScheduleSave: scheduleActiveMapSave,
    onSaveConfig: scheduleConfigSave,
    onOpenNodeDrawer: (nodeId) => void openNodeDrawer(nodeId),
    onJumpToLink: jumpToRef,
  });

  initTabs({
    onSwitchMap: switchMap,
    onSaveConfig: scheduleConfigSave,
    onRefreshMaps: loadWorkspaceData,
    onOpenNewMap: (id) => {
      switchMap(id);
    },
  });

  initPageDrawer({
    onNodeMutated: () => {
      renderNodes();
      scheduleActiveMapSave();
    },
    onJumpToLink: jumpToRef,
  });

  initSearchModal({
    onSelectResult: (res) => {
      jumpToNode(res.mapId, res.nodeId, res.source === "page");
    },
  });

  initInboxDrawer({
    onSendToCurrentMap: (text) => {
      switchView("canvas");
      const wrap = $("#canvas-wrap");
      const rect = wrap?.getBoundingClientRect();
      const p = rect
        ? screenToWorld(rect.left + rect.width / 2, rect.top + rect.height / 2)
        : { x: 320, y: 240 };
      const node = addNodeAt(p.x, p.y, text);
      if (node) selectNode(node.id, true);
    },
  });

  initProposalsModal({
    onMapAccepted: async (mapId) => {
      await loadWorkspaceData();
      if (!state.openIds.includes(mapId)) state.openIds.push(mapId);
      switchView("canvas");
      switchMap(mapId);
    },
  });

  // View navigation pills (desktop + mobile bottom nav)
  document.querySelectorAll<HTMLButtonElement>(".nav-pill").forEach((btn) => {
    btn.addEventListener("click", () => {
      const v = btn.dataset.view as AppView;
      if (v) switchView(v);
    });
  });
  document.querySelectorAll<HTMLButtonElement>("[data-mob-view]").forEach((btn) => {
    btn.addEventListener("click", () => {
      closeInboxDrawer();
      closeNodeDrawer();
      const v = btn.dataset.mobView as AppView;
      if (v) switchView(v);
    });
  });
  document.querySelector<HTMLButtonElement>('[data-mob-action="inbox"]')?.addEventListener("click", () => {
    void openInboxDrawer();
  });

  // Theme toggle
  $("#btn-theme")?.addEventListener("click", () => {
    applyTheme(state.theme === "dark" ? "light" : "dark", true);
  });

  // Workspace folder setup buttons
  $("#btn-use-suggested")?.addEventListener("click", (e) => {
    const p = (e.currentTarget as HTMLButtonElement).dataset.path;
    if (p) void selectWorkspaceFolder(p);
  });
  $("#btn-use-fallback")?.addEventListener("click", (e) => {
    const p = (e.currentTarget as HTMLButtonElement).dataset.path;
    if (p) void selectWorkspaceFolder(p);
  });
  $("#android-path-form")?.addEventListener("submit", (e) => {
    e.preventDefault();
    const val = $<HTMLInputElement>("#android-path-input")?.value.trim();
    if (val) void selectWorkspaceFolder(val);
  });
  $("#btn-pick-folder")?.addEventListener("click", async () => {
    const picked = await api.pickFolder(state.workspacePath);
    if (picked) await selectWorkspaceFolder(picked);
  });
  $("#btn-retry-workspace")?.addEventListener("click", async () => {
    const st = await api.getWorkspaceStatus();
    if (st.accessible) {
      state.workspacePath = st.path;
      hideWorkspaceOverlay();
      await loadWorkspaceData();
    } else {
      showWorkspaceOverlay(st);
    }
  });
  $("#btn-workspace-folder")?.addEventListener("click", async () => {
    if (currentPlatform === "android") {
      const st = await api.getWorkspaceStatus();
      showWorkspaceOverlay(st);
      return;
    }
    const picked = await api.pickFolder(state.workspacePath);
    if (picked) await selectWorkspaceFolder(picked);
  });

  // Toolbar controls
  document.querySelectorAll<HTMLButtonElement>(".tool[data-tool]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const tool = btn.dataset.tool as "select" | "node" | "connect" | "disconnect";
      if (tool === "disconnect" && state.selectedEdgeId) {
        removeEdge(state.selectedEdgeId);
        toast("Ligação removida");
        setTool("select");
        return;
      }
      setTool(tool);
    });
  });

  document.querySelectorAll<HTMLButtonElement>(".swatch[data-color]").forEach((btn) => {
    btn.addEventListener("click", () => {
      closePopovers();
      if (btn.dataset.color) applyColorToSelected(btn.dataset.color);
    });
  });

  $("#btn-custom-color")?.addEventListener("click", (e) => togglePopover("#palette-256", e));
  $("#fmt-color")?.addEventListener("click", (e) => togglePopover("#text-color-palette", e));
  $("#fmt-highlight")?.addEventListener("click", (e) => togglePopover("#highlight-palette", e));

  $("#btn-export")?.addEventListener("click", (e) => {
    togglePopover("#export-menu", e);
    const open = !$("#export-menu")?.classList.contains("hidden");
    $("#btn-export")?.setAttribute("aria-expanded", open ? "true" : "false");
  });
  $("#export-menu")?.addEventListener("click", (e) => {
    const btn = (e.target as HTMLElement).closest<HTMLButtonElement>("[data-export]");
    if (!btn?.dataset.export) return;
    closePopovers();
    void handleExport(btn.dataset.export);
  });

  const importFile = $<HTMLInputElement>("#import-file")!;
  $("#btn-import")?.addEventListener("click", () => importFile.click());
  importFile.addEventListener("change", () => {
    const f = importFile.files?.[0];
    if (f) void handleImportJsonFile(f);
    importFile.value = "";
  });

  const imageFile = $<HTMLInputElement>("#image-file")!;
  $("#btn-image")?.addEventListener("click", () => {
    if (!state.selectedNodeId) {
      toast("Selecione um nó para anexar a imagem");
      return;
    }
    imageFile.click();
  });
  imageFile.addEventListener("change", () => {
    const f = imageFile.files?.[0];
    if (f) void attachImageToSelected(f);
    imageFile.value = "";
  });

  $("#btn-delete")?.addEventListener("click", deleteSelected);
  $("#btn-organize")?.addEventListener("click", triggerAutoOrganize);
  $("#btn-zoom-in")?.addEventListener("click", () => setZoom(state.zoom + 0.1));
  $("#btn-zoom-out")?.addEventListener("click", () => setZoom(state.zoom - 0.1));
  $("#btn-zoom-fit")?.addEventListener("click", zoomFit);

  $<HTMLSelectElement>("#canvas-status-filter")?.addEventListener("change", (e) => {
    state.statusFilter = (e.target as HTMLSelectElement).value as "all" | NodeStatus;
    renderNodes();
  });

  // Global document listeners
  document.addEventListener("paste", (e) => void handlePaste(e));
  document.addEventListener("click", (e) => {
    if (shouldIgnorePopoverClick()) return;
    const t = e.target as HTMLElement;
    if (!t.closest(".popover, .popover-anchor")) closePopovers();
  });

  window.addEventListener("keydown", (e) => {
    const ctrl = e.ctrlKey || e.metaKey;
    const target = e.target as HTMLElement;
    const inInput = Boolean(target?.matches?.("input, textarea, select"));

    if (ctrl) {
      const k = e.key.toLowerCase();
      if (k === "k") {
        e.preventDefault();
        openSearchModal();
        return;
      }
      if (k === "o") {
        e.preventDefault();
        openLibrary();
        return;
      }
      if (e.shiftKey && k === "i") {
        e.preventDefault();
        void openInboxDrawer();
        return;
      }
      if (k === "e" && state.view === "canvas" && state.selectedNodeId && !inInput) {
        e.preventDefault();
        void openNodeDrawer(state.selectedNodeId);
        return;
      }
      if (state.editingNodeId || target?.isContentEditable || inInput) {
        return;
      }
      if (k === "n") {
        e.preventDefault();
        setTool("node");
      } else if (k === "l") {
        e.preventDefault();
        setTool("connect");
      } else if (k === "d") {
        e.preventDefault();
        setTool("disconnect");
      } else if (k === "b") {
        e.preventDefault();
        applyFormat("bold");
      }
      return;
    }

    if (e.key === "Escape") {
      closePopovers();
      if (!$("#search-overlay")?.classList.contains("hidden")) {
        closeSearchModal();
        return;
      }
      if (!$("#library-overlay")?.classList.contains("hidden")) {
        closeLibrary();
        return;
      }
      if (!$("#proposals-overlay")?.classList.contains("hidden")) {
        closeProposalsModal();
        return;
      }
      if (!$("#page-drawer")?.classList.contains("hidden")) {
        closeNodeDrawer();
        return;
      }
      if (!$("#inbox-drawer")?.classList.contains("hidden")) {
        closeInboxDrawer();
        return;
      }
    }

    handleTypeToEdit(e);
  });

  // Load config & workspace status from Rust backend
  try {
    state.config = await api.getConfig();
    applyTheme(state.config.theme || "dark", false);
    setSpellLang(state.config.spellLang || "pt-BR", true);

    const status = await api.getWorkspaceStatus();
    currentPlatform = status.platform || "desktop";
    lastWorkspaceStatus = status;
    if (status.accessible && status.path) {
      state.workspacePath = status.path;
      hideWorkspaceOverlay();
      await loadWorkspaceData();
    } else {
      showWorkspaceOverlay(status);
    }
  } catch (err) {
    console.error("Boot error:", err);
    toast(`Erro ao inicializar backend Rust: ${err}`, 5000);
  }

  // Poll propostas/ every 15s (reliable on Google DriveFS where Windows file watchers can miss remote syncs)
  window.setInterval(() => {
    if (state.workspacePath) {
      void refreshProposals();
    }
  }, 15000);

  setTool("select");
}

void boot();
