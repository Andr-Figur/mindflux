import { api } from "../api";
import { state } from "../state";
import { $, escapeHtml, formatShortDate, renderMarkdownSafe, showConfirm, toast } from "../utils";

export interface ProposalsCallbacks {
  onMapAccepted: (mapId: string) => Promise<void>;
}

let cb: ProposalsCallbacks;

export function initProposalsModal(callbacks: ProposalsCallbacks): void {
  cb = callbacks;

  $("#btn-proposals")?.addEventListener("click", () => void openProposalsModal());
  $("#btn-proposals-close")?.addEventListener("click", closeProposalsModal);
  $("#btn-refresh-proposals")?.addEventListener("click", async () => {
    await refreshProposals();
    renderProposalsList();
    toast("Pasta propostas/ verificada");
  });
  $("#proposals-overlay")?.addEventListener("click", (e) => {
    if ((e.target as HTMLElement).id === "proposals-overlay") closeProposalsModal();
  });
}

export async function refreshProposals(): Promise<void> {
  try {
    state.proposals = await api.listProposals();
    const btn = $("#btn-proposals");
    const count = $("#proposals-count");
    if (btn && count) {
      if (state.proposals.length > 0) {
        count.textContent = String(state.proposals.length);
        btn.classList.remove("hidden");
      } else {
        btn.classList.add("hidden");
      }
    }
  } catch {
    /* ignore */
  }
}

export async function openProposalsModal(): Promise<void> {
  await refreshProposals();
  const overlay = $("#proposals-overlay");
  if (!overlay) return;
  overlay.classList.remove("hidden");
  overlay.setAttribute("aria-hidden", "false");
  renderProposalsList();
}

export function closeProposalsModal(): void {
  const overlay = $("#proposals-overlay");
  if (!overlay) return;
  overlay.classList.add("hidden");
  overlay.setAttribute("aria-hidden", "true");
}

function renderProposalsList(): void {
  const body = $("#proposals-body");
  if (!body) return;
  if (!state.proposals.length) {
    body.innerHTML =
      '<div class="empty-state">Nenhuma proposta pendente em <code>propostas/</code>.<br>Quando o Blue gerar um mapa nessa pasta, ele aparecerá aqui para sua revisão.</div>';
    return;
  }

  body.innerHTML = "";
  state.proposals.forEach((prop) => {
    const card = document.createElement("div");
    card.className = "proposal-card";
    const mapOptions = state.maps
      .map((m) => `<option value="${escapeHtml(m.id)}">${escapeHtml(m.title)}</option>`)
      .join("");

    card.innerHTML = `
      <div class="proposal-head">
        <div>
          <h3>${escapeHtml(prop.title)} <code class="slug-tag">${escapeHtml(prop.slug)}</code></h3>
          <span class="modal-sub">${prop.nodeCount} nós · ${prop.edgeCount} ligações · ${formatShortDate(prop.updatedAt)}</span>
        </div>
        <div class="proposal-actions">
          <button type="button" class="btn btn-primary btn-sm" data-accept>✓ Aceitar como novo mapa</button>
          <div class="merge-group">
            <select data-merge-target>${mapOptions}</select>
            <button type="button" class="btn btn-secondary btn-sm" data-merge>⊕ Juntar ao mapa</button>
          </div>
          <button type="button" class="btn btn-ghost btn-sm danger" data-discard>🗑 Descartar</button>
        </div>
      </div>
      <div class="proposal-preview md-preview">${renderMarkdownSafe(prop.markdownPreview)}</div>
    `;

    card.querySelector("[data-accept]")?.addEventListener("click", async () => {
      try {
        const created = await api.acceptProposalAsNew(prop.slug);
        await refreshProposals();
        closeProposalsModal();
        await cb.onMapAccepted(created.id);
        toast(`Proposta aceita como novo mapa: ${created.title}`);
      } catch (err) {
        toast(`Erro ao aceitar proposta: ${err}`);
      }
    });

    card.querySelector("[data-merge]")?.addEventListener("click", async () => {
      const target = card.querySelector<HTMLSelectElement>("[data-merge-target]")?.value;
      if (!target) return;
      try {
        const updated = await api.mergeProposalIntoMap(prop.slug, target);
        await refreshProposals();
        closeProposalsModal();
        await cb.onMapAccepted(updated.id);
        toast(`Proposta mesclada em: ${updated.title}`);
      } catch (err) {
        toast(`Erro ao mesclar proposta: ${err}`);
      }
    });

    card.querySelector("[data-discard]")?.addEventListener("click", async () => {
      const ok = await showConfirm(
        "Descartar proposta?",
        `Remover a proposta "${prop.title}" da pasta propostas/?`,
        "Descartar"
      );
      if (!ok) return;
      try {
        await api.discardProposal(prop.slug);
        await refreshProposals();
        renderProposalsList();
        toast("Proposta descartada");
      } catch (err) {
        toast(`Erro ao descartar: ${err}`);
      }
    });

    body.appendChild(card);
  });
}
