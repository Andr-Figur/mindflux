import { api } from "../api";
import { STATUS_META, activeMap, getMapById, openMaps, state } from "../state";
import { $, closePopovers, escapeHtml, formatShortDate, showConfirm, showPrompt, toast } from "../utils";

export interface TabsCallbacks {
  onSwitchMap: (mapId: string) => void;
  onSaveConfig: () => void;
  onRefreshMaps: () => Promise<void>;
  onOpenNewMap: (mapId: string) => void;
}

let cb: TabsCallbacks;
let tabMenuIgnoreClickUntil = 0;

export function initTabs(callbacks: TabsCallbacks): void {
  cb = callbacks;

  $("#tab-menu")?.addEventListener("click", async (e) => {
    const btn = (e.target as HTMLElement).closest<HTMLButtonElement>("[data-tab-act]");
    if (!btn) return;
    e.stopPropagation();
    const id = $("#tab-menu")?.dataset.mapId;
    const act = btn.dataset.tabAct;
    closePopovers();
    if (!id) return;
    if (act === "close") closeTab(id);
    else if (act === "duplicate") await duplicateMapAction(id);
    else if (act === "delete") await deleteMapAction(id);
  });

  $("#btn-library")?.addEventListener("click", openLibrary);
  $("#btn-library-close")?.addEventListener("click", closeLibrary);
  $("#btn-library-new")?.addEventListener("click", () => void newMapAction(true));
  $("#library-search")?.addEventListener("input", renderLibraryList);
  $("#library-overlay")?.addEventListener("click", (e) => {
    if ((e.target as HTMLElement).id === "library-overlay") closeLibrary();
  });

  $("#btn-new-map")?.addEventListener("click", () => void newMapAction(false));
  $("#btn-rename-map")?.addEventListener("click", () => void renameMapAction());
  $("#btn-vida-map")?.addEventListener("click", () => void openVidaMapAction());
}

export function shouldIgnorePopoverClick(): boolean {
  return Date.now() < tabMenuIgnoreClickUntil;
}

function openTabMenu(anchorEl: HTMLElement, mapId: string): void {
  const menu = $("#tab-menu");
  if (!menu) return;
  const alreadyOpen = !menu.classList.contains("hidden") && menu.dataset.mapId === mapId;
  closePopovers();
  if (alreadyOpen) return;

  menu.dataset.mapId = mapId;
  menu.classList.remove("hidden");
  menu.style.position = "fixed";
  menu.style.transform = "none";
  menu.style.right = "auto";

  const r = anchorEl.getBoundingClientRect();
  menu.style.top = `${Math.round(r.bottom + 6)}px`;
  menu.style.left = `${Math.round(r.left)}px`;

  requestAnimationFrame(() => {
    const mr = menu.getBoundingClientRect();
    const pad = 8;
    let left = mr.left;
    if (mr.right > window.innerWidth - pad) left = window.innerWidth - mr.width - pad;
    if (left < pad) left = pad;
    menu.style.left = `${Math.round(left)}px`;
  });
}

export function renderTabs(): void {
  const tabsEl = $("#tabs");
  if (!tabsEl) return;
  tabsEl.innerHTML = "";

  openMaps().forEach((map) => {
    const isActive = map.id === state.activeMapId;
    const tab = document.createElement("button");
    tab.className = "tab" + (isActive ? " active" : "");
    tab.type = "button";
    tab.title = isActive
      ? `${map.title} — clique para Fechar, Duplicar ou Apagar`
      : map.title;
    tab.setAttribute("aria-haspopup", isActive ? "menu" : "false");
    tab.setAttribute("aria-expanded", "false");
    tab.innerHTML = `
      <span class="tab-title">${escapeHtml(map.title)}</span>
      <span class="tab-caret" aria-hidden="true">▾</span>
      <span class="tab-close" data-close="${escapeHtml(map.id)}" title="Fechar aba (mapa fica salvo)">×</span>
    `;

    tab.addEventListener("click", (e) => {
      if (Date.now() < tabMenuIgnoreClickUntil) {
        e.stopPropagation();
        return;
      }
      if ((e.target as HTMLElement).closest("[data-close]")) {
        e.stopPropagation();
        closePopovers();
        closeTab(map.id);
        return;
      }
      if (isActive) {
        e.stopPropagation();
        openTabMenu(tab, map.id);
        tab.setAttribute("aria-expanded", $("#tab-menu")?.classList.contains("hidden") ? "false" : "true");
        return;
      }
      closePopovers();
      cb.onSwitchMap(map.id);
    });

    tab.addEventListener("contextmenu", (e) => {
      e.preventDefault();
      e.stopPropagation();
      tabMenuIgnoreClickUntil = Date.now() + 400;
      if (!isActive) cb.onSwitchMap(map.id);
      const anchor = tabsEl.querySelector<HTMLElement>(".tab.active") || tab;
      openTabMenu(anchor, map.id);
      anchor.setAttribute("aria-expanded", "true");
    });

    tabsEl.appendChild(tab);
  });
}

export function closeTab(id: string): void {
  const idx = state.openIds.indexOf(id);
  if (idx < 0) return;
  if (state.openIds.length <= 1) {
    toast("Use “Meus mapas” para abrir outro ou criar um novo.");
    return;
  }
  state.openIds.splice(idx, 1);
  if (state.activeMapId === id) {
    const nextId = state.openIds[Math.max(0, idx - 1)];
    cb.onSwitchMap(nextId);
  } else {
    renderTabs();
    cb.onSaveConfig();
  }
  renderLibraryList();
  toast("Aba fechada — o mapa continua salvo em mapas/");
}

export async function newMapAction(fromLibrary = false): Promise<void> {
  const title = await showPrompt(
    "Novo mapa",
    "Digite o nome do novo mapa mental:",
    `Mapa ${state.maps.length + 1}`
  );
  if (title === null) return;
  try {
    const created = await api.createMap(title.trim() || `Mapa ${state.maps.length + 1}`);
    state.maps.unshift(created);
    if (!state.openIds.includes(created.id)) state.openIds.push(created.id);
    cb.onOpenNewMap(created.id);
    if (fromLibrary) closeLibrary();
    toast(`Mapa "${created.title}" criado em mapas/${created.id}/`);
  } catch (err) {
    toast(`Erro ao criar mapa: ${err}`);
  }
}

export async function openVidaMapAction(): Promise<void> {
  try {
    const vida = await api.openOrCreateVidaMap();
    const exists = state.maps.findIndex((m) => m.id === vida.id);
    if (exists >= 0) state.maps[exists] = vida;
    else state.maps.unshift(vida);
    if (!state.openIds.includes(vida.id)) state.openIds.push(vida.id);
    cb.onOpenNewMap(vida.id);
    toast("Mapa Vida aberto (mapas/vida/)");
  } catch (err) {
    toast(`Erro ao abrir mapa Vida: ${err}`);
  }
}

export async function duplicateMapAction(id: string): Promise<void> {
  try {
    const copy = await api.duplicateMap(id);
    state.maps.unshift(copy);
    if (!state.openIds.includes(copy.id)) state.openIds.push(copy.id);
    cb.onOpenNewMap(copy.id);
    closeLibrary();
    toast(`Cópia criada: ${copy.title}`);
  } catch (err) {
    toast(`Erro ao duplicar mapa: ${err}`);
  }
}

export async function renameMapAction(id: string | null = null): Promise<void> {
  const map = id ? getMapById(id) : activeMap();
  if (!map) return;
  const next = await showPrompt("Renomear mapa", "Novo título do mapa:", map.title);
  if (next === null || !next.trim()) return;
  try {
    const updated = await api.renameMap(map.id, next.trim());
    const idx = state.maps.findIndex((m) => m.id === updated.id);
    if (idx >= 0) state.maps[idx] = updated;
    renderTabs();
    renderLibraryList();
    toast("Mapa renomeado");
  } catch (err) {
    toast(`Erro ao renomear: ${err}`);
  }
}

export async function deleteMapAction(id: string): Promise<void> {
  const map = getMapById(id);
  if (!map) return;
  const ok = await showConfirm(
    "Apagar mapa permanentemente?",
    `A pasta mapas/${map.id}/ (mapa, páginas e imagens) será removida. Essa ação não pode ser desfeita.`,
    "Apagar"
  );
  if (!ok) return;
  try {
    await api.deleteMap(id);
    state.maps = state.maps.filter((m) => m.id !== id);
    state.openIds = state.openIds.filter((oid) => oid !== id);
    if (!state.maps.length) {
      const fresh = await api.createMap("Meu primeiro mapa");
      state.maps = [fresh];
      state.openIds = [fresh.id];
      cb.onOpenNewMap(fresh.id);
    } else if (state.activeMapId === id || !state.openIds.includes(state.activeMapId || "")) {
      if (!state.openIds.length) state.openIds = [state.maps[0].id];
      cb.onSwitchMap(state.openIds[0]);
    } else {
      renderTabs();
      cb.onSaveConfig();
    }
    renderLibraryList();
    toast("Mapa apagado");
  } catch (err) {
    toast(`Erro ao apagar mapa: ${err}`);
  }
}

// ---------- Library Modal ----------

export function openLibrary(): void {
  const overlay = $("#library-overlay");
  if (!overlay) return;
  overlay.classList.remove("hidden");
  overlay.setAttribute("aria-hidden", "false");
  renderLibraryList();
  const search = $<HTMLInputElement>("#library-search");
  if (search) {
    search.value = "";
    window.setTimeout(() => search.focus(), 40);
  }
}

export function closeLibrary(): void {
  const overlay = $("#library-overlay");
  if (!overlay) return;
  overlay.classList.add("hidden");
  overlay.setAttribute("aria-hidden", "true");
}

export function renderLibraryList(): void {
  const list = $("#library-list");
  const countEl = $("#library-count");
  if (!list) return;

  const q = ($<HTMLInputElement>("#library-search")?.value || "").trim().toLowerCase();
  let items = [...state.maps].sort((a, b) => (b.updatedAt || "").localeCompare(a.updatedAt || ""));
  if (q) {
    items = items.filter(
      (m) =>
        m.title.toLowerCase().includes(q) ||
        m.id.toLowerCase().includes(q) ||
        m.nodes.some((n) => n.tags?.some((t) => t.toLowerCase().includes(q)))
    );
  }

  if (countEl) {
    countEl.textContent = `${state.maps.length} mapa${state.maps.length === 1 ? "" : "s"}`;
  }

  if (!items.length) {
    list.innerHTML = `<div class="empty-state">${
      q ? "Nenhum mapa encontrado." : "Nenhum mapa ainda. Clique em “+ Novo mapa”."
    }</div>`;
    return;
  }

  list.innerHTML = "";
  items.forEach((map) => {
    const isOpen = state.openIds.includes(map.id);
    const isActive = map.id === state.activeMapId;
    const statusCounts: Record<string, number> = {};
    map.nodes.forEach((n) => {
      statusCounts[n.status] = (statusCounts[n.status] || 0) + 1;
    });
    const statusPills = Object.entries(statusCounts)
      .filter(([, count]) => count > 0)
      .slice(0, 4)
      .map(([st, c]) => {
        const meta = STATUS_META[st as keyof typeof STATUS_META];
        return meta ? `<span class="mini-pill">${meta.icon} ${c}</span>` : "";
      })
      .join("");

    const row = document.createElement("div");
    row.className = "library-item" + (isOpen ? " open" : "") + (isActive ? " active" : "");
    row.setAttribute("role", "button");
    row.tabIndex = 0;
    row.innerHTML = `
      <div class="library-item-icon">${map.id === "vida" ? "🌱" : "🗺"}</div>
      <div class="library-item-body">
        <div class="library-item-title">${escapeHtml(map.title)} <code class="slug-tag">${escapeHtml(map.id)}</code></div>
        <div class="library-item-meta">
          <span>${map.nodes.length} nós · ${map.edges.length} ligações</span>
          <span>Editado ${formatShortDate(map.updatedAt)}</span>
          ${statusPills}
          ${isOpen ? '<span class="library-badge">Aberto</span>' : ""}
        </div>
      </div>
      <div class="library-item-actions">
        <button type="button" data-act="duplicate" title="Duplicar">⧉</button>
        <button type="button" data-act="rename" title="Renomear">✎</button>
        <button type="button" data-act="delete" class="danger" title="Apagar permanentemente">🗑</button>
      </div>
    `;

    const open = () => {
      if (!state.openIds.includes(map.id)) state.openIds.push(map.id);
      cb.onSwitchMap(map.id);
      closeLibrary();
    };
    row.addEventListener("click", (e) => {
      if ((e.target as HTMLElement).closest("[data-act]")) return;
      open();
    });
    row.querySelector('[data-act="duplicate"]')?.addEventListener("click", (e) => {
      e.stopPropagation();
      void duplicateMapAction(map.id);
    });
    row.querySelector('[data-act="rename"]')?.addEventListener("click", (e) => {
      e.stopPropagation();
      void renameMapAction(map.id);
    });
    row.querySelector('[data-act="delete"]')?.addEventListener("click", (e) => {
      e.stopPropagation();
      void deleteMapAction(map.id);
    });

    list.appendChild(row);
  });
}
