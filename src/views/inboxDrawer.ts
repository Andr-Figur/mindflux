import { api } from "../api";
import { activeMap, state } from "../state";
import { $, escapeHtml, toast } from "../utils";

export interface InboxCallbacks {
  onSendToCurrentMap: (text: string) => void;
}

let cb: InboxCallbacks;

export function initInboxDrawer(callbacks: InboxCallbacks): void {
  cb = callbacks;

  $("#btn-inbox")?.addEventListener("click", () => {
    const drawer = $("#inbox-drawer");
    if (!drawer) return;
    if (drawer.classList.contains("hidden")) void openInboxDrawer();
    else closeInboxDrawer();
  });
  $("#btn-close-inbox")?.addEventListener("click", closeInboxDrawer);

  const form = $<HTMLFormElement>("#inbox-form");
  const input = $<HTMLInputElement>("#inbox-input");
  input?.addEventListener("keydown", (e) => e.stopPropagation());
  form?.addEventListener("submit", async (e) => {
    e.preventDefault();
    if (!input || !input.value.trim()) return;
    try {
      state.inbox = await api.appendInbox(input.value.trim());
      input.value = "";
      renderInbox();
      toast("Ideia salva em inbox.md");
    } catch (err) {
      toast(`Erro ao salvar no inbox: ${err}`);
    }
  });
}

export async function refreshInbox(): Promise<void> {
  try {
    state.inbox = await api.readInbox();
    updateInboxBadge();
    if (!$("#inbox-drawer")?.classList.contains("hidden")) {
      renderInbox();
    }
  } catch {
    /* ignore */
  }
}

export function updateInboxBadge(): void {
  const badge = $("#inbox-count");
  if (!badge) return;
  if (state.inbox.length > 0) {
    badge.textContent = String(state.inbox.length);
    badge.classList.remove("hidden");
  } else {
    badge.classList.add("hidden");
  }
}

export async function openInboxDrawer(): Promise<void> {
  $("#page-drawer")?.classList.add("hidden");
  state.drawerNodeId = null;
  $("#inbox-drawer")?.classList.remove("hidden");
  await refreshInbox();
  renderInbox();
  window.setTimeout(() => $<HTMLInputElement>("#inbox-input")?.focus(), 40);
}

export function closeInboxDrawer(): void {
  $("#inbox-drawer")?.classList.add("hidden");
}

function renderInbox(): void {
  updateInboxBadge();
  const list = $("#inbox-list");
  if (!list) return;
  if (!state.inbox.length) {
    list.innerHTML = '<div class="empty-state">Inbox vazio! Capture ideias soltas acima.</div>';
    return;
  }

  const curMap = activeMap();
  list.innerHTML = "";
  state.inbox.forEach((item) => {
    const row = document.createElement("div");
    row.className = "inbox-item";
    row.innerHTML = `
      <div class="inbox-item-text">
        ${item.date ? `<span class="inbox-date">${escapeHtml(item.date)}</span>` : ""}
        <p>${escapeHtml(item.text)}</p>
      </div>
      <div class="inbox-item-actions">
        <button type="button" class="btn btn-secondary btn-xs" data-send title="Criar nó no mapa atual (${escapeHtml(curMap?.title || "")})">→ Mapa</button>
        <button type="button" class="btn btn-ghost btn-xs danger" data-del title="Remover do inbox">×</button>
      </div>
    `;
    row.querySelector("[data-send]")?.addEventListener("click", async () => {
      cb.onSendToCurrentMap(item.text);
      state.inbox = await api.removeInboxLine(item.index);
      renderInbox();
      toast("Ideia enviada para o mapa atual");
    });
    row.querySelector("[data-del]")?.addEventListener("click", async () => {
      state.inbox = await api.removeInboxLine(item.index);
      renderInbox();
    });
    list.appendChild(row);
  });
}
