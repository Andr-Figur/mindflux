import { api } from "../api";
import { state } from "../state";
import { $, escapeHtml, todayYmd, toast } from "../utils";
import type { ExecutionViewCallbacks } from "./objectivesView";

let inboxProcessedCount = 0;
let movedStalled: string[] = [];

export async function renderWeeklyReviewView(cb: ExecutionViewCallbacks): Promise<void> {
  const container = $("#view-review");
  if (!container) return;

  try {
    state.inbox = await api.readInbox();
    state.execution = await api.getExecutionSummary();
  } catch (err) {
    container.innerHTML = `<div class="exec-page"><div class="empty-state">Erro ao preparar revisão: ${escapeHtml(String(err))}</div></div>`;
    return;
  }

  const exec = state.execution;
  const objectivesMissingNext = exec.objetivos.filter(
    (o) => !o.nextStep && o.status !== "feito" && o.status !== "fora"
  );
  const stalledItems = state.maps.flatMap((m) =>
    m.nodes
      .filter((n) => n.status === "fazendo" || n.status === "duvida")
      .map((n) => ({ mapId: m.id, mapTitle: m.title, node: n }))
  );

  const inboxHtml = state.inbox.length
    ? state.inbox
        .map(
          (item) => `
      <div class="review-row">
        <span>${item.date ? `<code>${escapeHtml(item.date)}</code> ` : ""}${escapeHtml(item.text)}</span>
        <div class="review-row-actions">
          <button type="button" class="btn btn-ghost btn-xs danger" data-inbox-del="${item.index}">Descartar</button>
        </div>
      </div>
    `
        )
        .join("")
    : '<div class="empty-state-sm">✅ Inbox zerado!</div>';

  const objHtml = objectivesMissingNext.length
    ? objectivesMissingNext
        .map(
          (o) => `
      <div class="review-row row-warning">
        <span>🎯 <strong>${escapeHtml(o.texto)}</strong> <em class="hint-dim">(${escapeHtml(o.mapaTitulo)})</em></span>
        <button type="button" class="btn btn-secondary btn-xs" data-jump-map="${escapeHtml(o.mapa)}" data-jump-node="${escapeHtml(o.id)}">Definir próximo passo →</button>
      </div>
    `
        )
        .join("")
    : '<div class="empty-state-sm">✅ Todos os objetivos ativos têm um próximo passo!</div>';

  const stalledHtml = stalledItems.length
    ? stalledItems
        .slice(0, 15)
        .map(
          ({ mapId, mapTitle, node }) => `
      <div class="review-row">
        <span>[${node.status}] <strong>${escapeHtml(node.text.slice(0, 65))}</strong> <em class="hint-dim">(${escapeHtml(mapTitle)})</em></span>
        <div class="review-row-actions">
          <button type="button" class="btn btn-ghost btn-xs" data-move-status="duvida" data-m="${escapeHtml(mapId)}" data-n="${escapeHtml(node.id)}">❓ Dúvida</button>
          <button type="button" class="btn btn-ghost btn-xs" data-move-status="fora" data-m="${escapeHtml(mapId)}" data-n="${escapeHtml(node.id)}">⛔ Fora</button>
          <button type="button" class="btn btn-ghost btn-xs" data-move-status="feito" data-m="${escapeHtml(mapId)}" data-n="${escapeHtml(node.id)}">🏁 Feito</button>
        </div>
      </div>
    `
        )
        .join("")
    : '<div class="empty-state-sm">Nenhum item em andamento ou em dúvida para revisar.</div>';

  container.innerHTML = `
    <div class="exec-page">
      <header class="exec-header">
        <div>
          <h1>🧭 Revisão Semanal</h1>
          <p class="exec-sub">Roteiro em 4 passos — ao concluir, gera <code>revisoes/${todayYmd()}.md</code> na pasta do Drive.</p>
        </div>
      </header>

      <div class="review-steps">
        <section class="panel-card">
          <h2>1. Esvaziar o Inbox (${state.inbox.length} pendente${state.inbox.length === 1 ? "" : "s"})</h2>
          <p class="panel-desc">Abra o painel 📥 Inbox para enviar ideias para um mapa, ou descarte o que não faz mais sentido.</p>
          ${inboxHtml}
        </section>

        <section class="panel-card">
          <h2>2. Revisar Objetivos sem próximo passo (${objectivesMissingNext.length})</h2>
          <p class="panel-desc">Todo objetivo ativo precisa de pelo menos uma tarefa ou nó marcado com ★ próximo passo.</p>
          ${objHtml}
        </section>

        <section class="panel-card">
          <h2>3. Destravar o que parou</h2>
          <p class="panel-desc">Mova itens travados para <em>Dúvida</em>, tire de escopo (<em>Fora</em>) ou conclua (<em>Feito</em>).</p>
          ${stalledHtml}
        </section>

        <section class="panel-card">
          <h2>4. Prioridades da Semana & Gerar Resumo</h2>
          <label class="review-field">
            <span>Prioridades da semana (uma por linha)</span>
            <textarea id="rev-priorities" rows="4" placeholder="1. Fechar entrega principal&#10;2. Avançar objetivo de finanças&#10;3. ..."></textarea>
          </label>
          <label class="review-field">
            <span>Notas / reflexões da revisão</span>
            <textarea id="rev-notes" rows="4" placeholder="O que funcionou bem esta semana? O que ajustar?"></textarea>
          </label>
          <div class="review-footer">
            <button type="button" id="btn-save-review" class="btn btn-primary">💾 Salvar revisoes/${todayYmd()}.md</button>
          </div>
        </section>
      </div>
    </div>
  `;

  container.querySelectorAll<HTMLButtonElement>("[data-inbox-del]").forEach((btn) => {
    btn.addEventListener("click", async () => {
      await api.removeInboxLine(Number(btn.dataset.inboxDel));
      inboxProcessedCount += 1;
      void renderWeeklyReviewView(cb);
    });
  });

  container.querySelectorAll<HTMLButtonElement>("[data-jump-map]").forEach((btn) => {
    btn.addEventListener("click", () => {
      cb.onJumpToNode(btn.dataset.jumpMap!, btn.dataset.jumpNode!, true);
    });
  });

  container.querySelectorAll<HTMLButtonElement>("[data-move-status]").forEach((btn) => {
    btn.addEventListener("click", async () => {
      const mId = btn.dataset.m!;
      const nId = btn.dataset.n!;
      const st = btn.dataset.moveStatus as "duvida" | "fora" | "feito";
      const map = state.maps.find((m) => m.id === mId);
      const node = map?.nodes.find((n) => n.id === nId);
      if (!map || !node) return;
      node.status = st;
      node.doneAt = st === "feito" ? todayYmd() : null;
      const saved = await api.saveMap(map);
      const idx = state.maps.findIndex((m) => m.id === saved.id);
      if (idx >= 0) state.maps[idx] = saved;
      movedStalled.push(`${node.text.slice(0, 60)} → ${st}`);
      toast(`Status atualizado para ${st}`);
      void renderWeeklyReviewView(cb);
    });
  });

  container.querySelector("#btn-save-review")?.addEventListener("click", async () => {
    const priorities = ($<HTMLTextAreaElement>("#rev-priorities")?.value || "")
      .split("\n")
      .map((s) => s.trim())
      .filter(Boolean);
    const notes = $<HTMLTextAreaElement>("#rev-notes")?.value || "";
    try {
      const relPath = await api.saveWeeklyReview({
        date: todayYmd(),
        inboxProcessed: inboxProcessedCount,
        priorities,
        notes,
        objectivesWithoutNext: objectivesMissingNext.map((o) => `${o.texto} (${o.mapaTitulo})`),
        stalledMoved: movedStalled,
      });
      inboxProcessedCount = 0;
      movedStalled = [];
      toast(`Revisão salva em ${relPath}!`);
    } catch (err) {
      toast(`Erro ao salvar revisão: ${err}`);
    }
  });
}
