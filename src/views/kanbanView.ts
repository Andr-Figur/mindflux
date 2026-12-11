import { saveMapWithConflictCheck } from "../saveMap";
import { STATUS_META, state } from "../state";
import type { MindNode, NodeStatus } from "../types";
import { $, escapeHtml, todayYmd, toast } from "../utils";
import type { ExecutionViewCallbacks } from "./objectivesView";

interface KanbanFilter {
  area: string;
  mapId: string;
  tag: string;
  kind: string;
  showFora: boolean;
}

const filter: KanbanFilter = {
  area: "all",
  mapId: "all",
  tag: "",
  kind: "all",
  showFora: false,
};

export function renderKanbanView(cb: ExecutionViewCallbacks): void {
  const container = $("#view-kanban");
  if (!container) return;

  const columns: NodeStatus[] = filter.showFora
    ? ["ideia", "duvida", "decidido", "fazendo", "feito", "fora"]
    : ["ideia", "duvida", "decidido", "fazendo", "feito"];

  const allItems: { mapId: string; mapTitle: string; node: MindNode }[] = [];
  state.maps.forEach((m) => {
    if (filter.mapId !== "all" && m.id !== filter.mapId) return;
    m.nodes.forEach((n) => {
      if (filter.area !== "all" && (n.area || "") !== filter.area) return;
      if (filter.kind !== "all" && n.kind !== filter.kind) return;
      if (
        filter.tag.trim() &&
        !n.tags.some((t) => t.toLowerCase().includes(filter.tag.trim().toLowerCase()))
      ) {
        return;
      }
      allItems.push({ mapId: m.id, mapTitle: m.title, node: n });
    });
  });

  const areaOpts = state.config.areas
    .map(
      (a) =>
        `<option value="${escapeHtml(a)}" ${filter.area === a ? "selected" : ""}>Área: ${escapeHtml(a)}</option>`
    )
    .join("");
  const mapOpts = state.maps
    .map(
      (m) =>
        `<option value="${escapeHtml(m.id)}" ${filter.mapId === m.id ? "selected" : ""}>Mapa: ${escapeHtml(m.title)}</option>`
    )
    .join("");

  const colsHtml = columns
    .map((colStatus) => {
      const meta = STATUS_META[colStatus];
      const cards = allItems.filter((it) => it.node.status === colStatus);
      const cardsHtml = cards
        .map(({ mapId, mapTitle, node }) => {
          const tags = node.tags
            .slice(0, 3)
            .map((t) => `<span class="node-tag">#${escapeHtml(t)}</span>`)
            .join("");
          const statusOptions = (
            ["ideia", "duvida", "decidido", "fazendo", "feito", "fora"] as NodeStatus[]
          )
            .map(
              (st) =>
                `<option value="${st}" ${node.status === st ? "selected" : ""}>${STATUS_META[st].icon} ${STATUS_META[st].label}</option>`
            )
            .join("");
          return `
            <div class="kanban-card" draggable="true" data-map="${escapeHtml(mapId)}" data-node="${escapeHtml(node.id)}">
              <div class="kanban-card-top">
                <span class="kanban-map-name">${escapeHtml(mapTitle)}</span>
                <span class="prio-badge prio-${node.priority}">P${node.priority}</span>
              </div>
              <div class="kanban-card-text">${escapeHtml(node.text.split("\n")[0].slice(0, 90))}</div>
              <div class="kanban-card-meta">
                ${node.kind !== "ideia" ? `<span class="node-pill kind-${node.kind}">${node.kind}</span>` : ""}
                ${node.area ? `<span class="area-pill">${escapeHtml(node.area)}</span>` : ""}
                ${node.due ? `<span class="node-pill due-pill">📅 ${escapeHtml(node.due)}</span>` : ""}
                ${node.next ? `<span class="node-pill next-pill">★</span>` : ""}
              </div>
              ${tags ? `<div class="node-tags">${tags}</div>` : ""}
              <select class="kanban-mobile-move" data-mob-move-map="${escapeHtml(mapId)}" data-mob-move-node="${escapeHtml(node.id)}" aria-label="Mover status">
                ${statusOptions}
              </select>
            </div>
          `;
        })
        .join("");

      return `
        <div class="kanban-col" data-status="${colStatus}">
          <header class="kanban-col-head" style="--col-color:${meta.color}">
            <span>${meta.icon} ${meta.label}</span>
            <span class="badge-muted">${cards.length}</span>
          </header>
          <div class="kanban-col-body" data-drop-status="${colStatus}">
            ${cardsHtml || '<div class="kanban-empty">Arraste cards aqui</div>'}
          </div>
        </div>
      `;
    })
    .join("");

  container.innerHTML = `
    <div class="exec-page kanban-page">
      <header class="exec-header">
        <div>
          <h1>📋 Kanban Global</h1>
          <p class="exec-sub">Arraste caixas entre colunas — as mudanças gravam direto no <code>mapa.json</code> e <code>mapa.md</code> originais.</p>
        </div>
        <div class="kanban-filters">
          <select id="kb-area">
            <option value="all">Todas as áreas</option>
            ${areaOpts}
          </select>
          <select id="kb-map">
            <option value="all">Todos os mapas</option>
            ${mapOpts}
          </select>
          <select id="kb-kind">
            <option value="all" ${filter.kind === "all" ? "selected" : ""}>Todos os tipos</option>
            <option value="ideia" ${filter.kind === "ideia" ? "selected" : ""}>Ideia</option>
            <option value="objetivo" ${filter.kind === "objetivo" ? "selected" : ""}>Objetivo</option>
            <option value="projeto" ${filter.kind === "projeto" ? "selected" : ""}>Projeto</option>
            <option value="tarefa" ${filter.kind === "tarefa" ? "selected" : ""}>Tarefa</option>
          </select>
          <input type="search" id="kb-tag" placeholder="Filtrar tag…" value="${escapeHtml(filter.tag)}" />
          <label class="checkbox-inline">
            <input type="checkbox" id="kb-fora" ${filter.showFora ? "checked" : ""} />
            <span>Mostrar Fora</span>
          </label>
        </div>
      </header>
      <div class="kanban-board">${colsHtml}</div>
    </div>
  `;

  container.querySelector<HTMLSelectElement>("#kb-area")?.addEventListener("change", (e) => {
    filter.area = (e.target as HTMLSelectElement).value;
    renderKanbanView(cb);
  });
  container.querySelector<HTMLSelectElement>("#kb-map")?.addEventListener("change", (e) => {
    filter.mapId = (e.target as HTMLSelectElement).value;
    renderKanbanView(cb);
  });
  container.querySelector<HTMLSelectElement>("#kb-kind")?.addEventListener("change", (e) => {
    filter.kind = (e.target as HTMLSelectElement).value;
    renderKanbanView(cb);
  });
  container.querySelector<HTMLInputElement>("#kb-tag")?.addEventListener("input", (e) => {
    filter.tag = (e.target as HTMLInputElement).value;
    renderKanbanView(cb);
  });
  container.querySelector<HTMLInputElement>("#kb-fora")?.addEventListener("change", (e) => {
    filter.showFora = (e.target as HTMLInputElement).checked;
    renderKanbanView(cb);
  });

  // Drag & Drop + click to inspect + mobile 1-tap status move
  let dragData: { mapId: string; nodeId: string } | null = null;
  container.querySelectorAll<HTMLElement>(".kanban-card").forEach((card) => {
    card.addEventListener("click", (e) => {
      if ((e.target as HTMLElement).closest(".kanban-mobile-move")) return;
      cb.onJumpToNode(card.dataset.map!, card.dataset.node!, true);
    });
    card.addEventListener("dragstart", (e) => {
      dragData = { mapId: card.dataset.map!, nodeId: card.dataset.node! };
      card.classList.add("dragging");
      e.dataTransfer?.setData("text/plain", `${dragData.mapId}/${dragData.nodeId}`);
    });
    card.addEventListener("dragend", () => {
      card.classList.remove("dragging");
      dragData = null;
    });
  });

  container.querySelectorAll<HTMLSelectElement>(".kanban-mobile-move").forEach((sel) => {
    sel.addEventListener("click", (e) => e.stopPropagation());
    sel.addEventListener("change", async () => {
      const mapId = sel.dataset.mobMoveMap!;
      const nodeId = sel.dataset.mobMoveNode!;
      const newStatus = sel.value as NodeStatus;
      const map = state.maps.find((m) => m.id === mapId);
      const node = map?.nodes.find((n) => n.id === nodeId);
      if (!map || !node || node.status === newStatus) return;
      node.status = newStatus;
      node.doneAt = newStatus === "feito" ? todayYmd() : null;
      try {
        await saveMapWithConflictCheck(map, () => renderKanbanView(cb));
        renderKanbanView(cb);
        toast(`Movido para ${STATUS_META[newStatus].label}`);
      } catch (err) {
        toast(`Erro ao mover card: ${err}`);
      }
    });
  });

  container.querySelectorAll<HTMLElement>("[data-drop-status]").forEach((zone) => {
    zone.addEventListener("dragover", (e) => {
      e.preventDefault();
      zone.classList.add("drop-hover");
    });
    zone.addEventListener("dragleave", () => zone.classList.remove("drop-hover"));
    zone.addEventListener("drop", async (e) => {
      e.preventDefault();
      zone.classList.remove("drop-hover");
      if (!dragData) return;
      const newStatus = zone.dataset.dropStatus as NodeStatus;
      const map = state.maps.find((m) => m.id === dragData!.mapId);
      const node = map?.nodes.find((n) => n.id === dragData!.nodeId);
      if (!map || !node || node.status === newStatus) return;

      node.status = newStatus;
      node.doneAt = newStatus === "feito" ? todayYmd() : null;
      try {
        await saveMapWithConflictCheck(map, () => renderKanbanView(cb));
        renderKanbanView(cb);
        toast(`Movido para ${STATUS_META[newStatus].label}`);
      } catch (err) {
        toast(`Erro ao mover card: ${err}`);
      }
    });
  });
}
