import { api } from "../api";
import { state } from "../state";
import type { ExecTaskItem } from "../types";
import { $, escapeHtml, todayYmd, toast } from "../utils";
import type { ExecutionViewCallbacks } from "./objectivesView";

function renderTaskList(items: ExecTaskItem[], emptyMsg: string, isOverdue = false): string {
  if (!items.length) return `<div class="empty-state-sm">${emptyMsg}</div>`;
  return items
    .map(
      (t) => `
      <div class="task-row ${isOverdue ? "task-overdue" : ""}">
        <button type="button" class="task-check" data-done-map="${escapeHtml(t.mapa)}" data-done-node="${escapeHtml(t.id)}" title="Marcar como Feito">○</button>
        <div class="task-main" data-jump-map="${escapeHtml(t.mapa)}" data-jump-node="${escapeHtml(t.id)}">
          <div class="task-title">${escapeHtml(t.texto)}</div>
          <div class="task-meta">
            <span>🗺 ${escapeHtml(t.mapaTitulo)}</span>
            ${t.area ? `<span class="area-pill">${escapeHtml(t.area)}</span>` : ""}
            ${t.due ? `<span>📅 ${escapeHtml(t.due)}</span>` : ""}
            ${t.next ? `<span class="node-pill next-pill">★ próximo passo</span>` : ""}
          </div>
        </div>
        <span class="prio-badge prio-${t.priority}">P${t.priority}</span>
      </div>
    `
    )
    .join("");
}

export async function renderTodayWeekView(cb: ExecutionViewCallbacks): Promise<void> {
  const container = $("#view-today");
  if (!container) return;

  try {
    state.execution = await api.getExecutionSummary();
  } catch (err) {
    container.innerHTML = `<div class="exec-page"><div class="empty-state">Erro ao carregar Hoje & Semana: ${escapeHtml(String(err))}</div></div>`;
    return;
  }

  const exec = state.execution;

  container.innerHTML = `
    <div class="exec-page">
      <header class="exec-header">
        <div>
          <h1>☀️ Hoje & Semana</h1>
          <p class="exec-sub">Atrasadas no topo, vencendo hoje, próximos passos e próximos 7 dias — espelhado em <code>execucao.json</code> para o Blue.</p>
        </div>
        <div class="exec-actions">
          <button type="button" id="btn-export-ics" class="btn btn-primary btn-sm">📅 Exportar .ics (Google Calendar)</button>
        </div>
      </header>

      <div class="today-grid">
        <div class="today-col">
          ${
            exec.atrasadas.length
              ? `<section class="panel-card panel-danger">
                   <h2>🔥 Atrasadas (${exec.atrasadas.length})</h2>
                   ${renderTaskList(exec.atrasadas, "", true)}
                 </section>`
              : ""
          }
          <section class="panel-card">
            <h2>☀️ Hoje & Próximos Passos (${exec.hoje.length})</h2>
            ${renderTaskList(exec.hoje, "Nenhuma tarefa pendente para hoje ou marcada como ★ próximo passo.")}
          </section>
        </div>

        <div class="today-col">
          <section class="panel-card">
            <h2>📆 Próximos 7 dias (${exec.semana.length})</h2>
            ${renderTaskList(exec.semana, "Nenhum prazo nos próximos 7 dias.")}
          </section>

          <section class="panel-card">
            <h2>🏁 Concluídas na semana (${exec.feitosSemana.length})</h2>
            ${
              exec.feitosSemana.length
                ? exec.feitosSemana
                    .map(
                      (t) => `
                  <div class="task-row task-done-row">
                    <span>✓</span>
                    <div class="task-main" data-jump-map="${escapeHtml(t.mapa)}" data-jump-node="${escapeHtml(t.id)}">
                      <div class="task-title">${escapeHtml(t.texto)}</div>
                      <div class="task-meta"><span>🗺 ${escapeHtml(t.mapaTitulo)}</span><span>Concluído em ${escapeHtml(t.doneAt || "")}</span></div>
                    </div>
                  </div>
                `
                    )
                    .join("")
                : '<div class="empty-state-sm">Ainda nada concluído esta semana.</div>'
            }
          </section>
        </div>
      </div>
    </div>
  `;

  container.querySelector("#btn-export-ics")?.addEventListener("click", async () => {
    try {
      const ics = await api.exportIcs();
      const target = await api.saveFileDialog(
        `mindflux-calendario-${todayYmd()}.ics`,
        "Calendário iCalendar",
        ["ics"]
      );
      if (!target) return;
      await api.writeExportFile(target, ics);
      toast("Arquivo .ics salvo! Importe no Google Calendar.");
    } catch (err) {
      toast(`Erro ao exportar .ics: ${err}`);
    }
  });

  container.querySelectorAll<HTMLButtonElement>("[data-done-map]").forEach((btn) => {
    btn.addEventListener("click", async () => {
      const mapId = btn.dataset.doneMap!;
      const nodeId = btn.dataset.doneNode!;
      const map = state.maps.find((m) => m.id === mapId);
      const node = map?.nodes.find((n) => n.id === nodeId);
      if (!map || !node) return;
      node.status = "feito";
      node.doneAt = todayYmd();
      node.next = false;
      const saved = await api.saveMap(map);
      const idx = state.maps.findIndex((m) => m.id === saved.id);
      if (idx >= 0) state.maps[idx] = saved;
      toast("Tarefa concluída!");
      void renderTodayWeekView(cb);
    });
  });

  container.querySelectorAll<HTMLElement>("[data-jump-map]").forEach((el) => {
    el.addEventListener("click", () => {
      cb.onJumpToNode(el.dataset.jumpMap!, el.dataset.jumpNode!, true);
    });
  });
}
