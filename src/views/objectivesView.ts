import { api } from "../api";
import { STATUS_META, state } from "../state";
import { $, escapeHtml, showPrompt, toast } from "../utils";

export interface ExecutionViewCallbacks {
  onJumpToNode: (mapId: string, nodeId: string, openDrawer?: boolean) => void;
  onOpenVidaMap: () => Promise<void>;
  onRefreshAll: () => Promise<void>;
  onSaveConfig: () => void;
}

export async function renderObjectivesView(cb: ExecutionViewCallbacks): Promise<void> {
  const container = $("#view-objectives");
  if (!container) return;

  try {
    state.execution = await api.getExecutionSummary();
  } catch (err) {
    container.innerHTML = `<div class="exec-page"><div class="empty-state">Erro ao carregar objetivos: ${escapeHtml(String(err))}</div></div>`;
    return;
  }

  const exec = state.execution;
  const objetivos = exec.objetivos || [];
  const missingNext = objetivos.filter((o) => !o.nextStep && o.status !== "feito" && o.status !== "fora");

  const areaBadges = state.config.areas
    .map(
      (a) =>
        `<span class="chip">${escapeHtml(a)} <button type="button" data-remove-area="${escapeHtml(a)}" title="Remover área">×</button></span>`
    )
    .join("");

  const rowsHtml = objetivos.length
    ? objetivos
        .map((o) => {
          const warn = !o.nextStep && o.status !== "feito" && o.status !== "fora";
          const st = STATUS_META[o.status] || STATUS_META.ideia;
          return `
            <tr class="${warn ? "row-warning" : ""}">
              <td>
                <button type="button" class="link-btn" data-jump-map="${escapeHtml(o.mapa)}" data-jump-node="${escapeHtml(o.id)}">
                  <strong>${escapeHtml(o.texto)}</strong>
                </button>
                <div class="table-sub">Mapa: ${escapeHtml(o.mapaTitulo)} · ${st.icon} ${st.label}</div>
              </td>
              <td><span class="area-pill">${escapeHtml(o.area || "—")}</span></td>
              <td class="mono-dim">${escapeHtml(o.due || "Sem prazo")}</td>
              <td>
                <div class="progress-wrap">
                  <div class="progress-bar"><div class="progress-fill" style="width:${o.progress}%"></div></div>
                  <span class="mono-dim">${o.progress}% ${o.totalTasks ? `(${o.doneTasks}/${o.totalTasks})` : ""}</span>
                </div>
              </td>
              <td>
                ${
                  o.nextStep
                    ? `<button type="button" class="next-step-chip" data-jump-ref="${escapeHtml(o.nextStepRef || "")}">★ ${escapeHtml(o.nextStep)}</button>`
                    : warn
                      ? `<span class="missing-next-badge">⚠ Sem próximo passo</span>`
                      : `<span class="hint-dim">—</span>`
                }
              </td>
            </tr>
          `;
        })
        .join("")
    : `<tr><td colspan="5" class="empty-cell">Nenhum nó marcado com tipo <strong>Objetivo</strong> ainda.<br>Abra o mapa <strong>Vida</strong> ou abra a página (📄) de qualquer caixinha e defina <em>Tipo = Objetivo</em>.</td></tr>`;

  container.innerHTML = `
    <div class="exec-page">
      <header class="exec-header">
        <div>
          <h1>🎯 Objetivos</h1>
          <p class="exec-sub">Progresso calculado automaticamente pelas tarefas ligadas (no mesmo mapa ou via links entre mapas).</p>
        </div>
        <div class="exec-actions">
          <button type="button" id="btn-obj-vida" class="btn btn-primary btn-sm">🌱 Abrir mapa Vida</button>
          <button type="button" id="btn-add-area" class="btn btn-secondary btn-sm">+ Nova área</button>
        </div>
      </header>

      <div class="stats-row">
        <div class="stat-card">
          <span class="stat-label">Objetivos</span>
          <strong class="stat-val">${objetivos.length}</strong>
        </div>
        <div class="stat-card ${missingNext.length ? "stat-warn" : ""}">
          <span class="stat-label">Sem próximo passo</span>
          <strong class="stat-val">${missingNext.length}</strong>
        </div>
        <div class="stat-card">
          <span class="stat-label">Feitos nos últimos 7 dias</span>
          <strong class="stat-val">${exec.feitosSemana.length}</strong>
        </div>
      </div>

      <div class="areas-bar">
        <span class="meta-label">Áreas da vida:</span>
        <div class="chips-wrap">${areaBadges}</div>
      </div>

      <div class="table-card">
        <table class="exec-table">
          <thead>
            <tr>
              <th>Objetivo</th>
              <th>Área</th>
              <th>Prazo</th>
              <th>Progresso</th>
              <th>Próximo passo</th>
            </tr>
          </thead>
          <tbody>${rowsHtml}</tbody>
        </table>
      </div>
    </div>
  `;

  container.querySelector("#btn-obj-vida")?.addEventListener("click", () => void cb.onOpenVidaMap());

  container.querySelector("#btn-add-area")?.addEventListener("click", async () => {
    const name = await showPrompt("Nova área da vida", "Ex.: estudos, criatividade, lazer:");
    if (!name || !name.trim()) return;
    const clean = name.trim().toLowerCase();
    if (!state.config.areas.includes(clean)) {
      state.config.areas.push(clean);
      cb.onSaveConfig();
      void renderObjectivesView(cb);
      toast(`Área "${clean}" adicionada`);
    }
  });

  container.querySelectorAll<HTMLButtonElement>("[data-remove-area]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const a = btn.dataset.removeArea;
      state.config.areas = state.config.areas.filter((x) => x !== a);
      cb.onSaveConfig();
      void renderObjectivesView(cb);
    });
  });

  container.querySelectorAll<HTMLButtonElement>("[data-jump-map]").forEach((btn) => {
    btn.addEventListener("click", () => {
      cb.onJumpToNode(btn.dataset.jumpMap!, btn.dataset.jumpNode!, true);
    });
  });

  container.querySelectorAll<HTMLButtonElement>("[data-jump-ref]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const ref = btn.dataset.jumpRef || "";
      const [mId, nId] = ref.split("/");
      if (mId && nId) cb.onJumpToNode(mId, nId, true);
    });
  });
}
