import { api } from "../api";
import type { SearchResult } from "../types";
import { $, escapeHtml } from "../utils";

export interface SearchCallbacks {
  onSelectResult: (res: SearchResult) => void;
}

let cb: SearchCallbacks;
let searchTimer: number | undefined;

export function initSearchModal(callbacks: SearchCallbacks): void {
  cb = callbacks;
  $("#btn-search")?.addEventListener("click", openSearchModal);
  $("#search-overlay")?.addEventListener("click", (e) => {
    if ((e.target as HTMLElement).id === "search-overlay") closeSearchModal();
  });

  const input = $<HTMLInputElement>("#global-search-input");
  input?.addEventListener("input", () => {
    window.clearTimeout(searchTimer);
    searchTimer = window.setTimeout(() => void runSearch(input.value), 140);
  });
  input?.addEventListener("keydown", (e) => {
    e.stopPropagation();
    if (e.key === "Escape") closeSearchModal();
  });
}

export function openSearchModal(): void {
  const overlay = $("#search-overlay");
  if (!overlay) return;
  overlay.classList.remove("hidden");
  overlay.setAttribute("aria-hidden", "false");
  const input = $<HTMLInputElement>("#global-search-input");
  if (input) {
    input.value = "";
    $("#global-search-results")!.innerHTML =
      '<div class="empty-state">Digite para buscar em títulos, caixas, etiquetas e páginas Markdown…</div>';
    window.setTimeout(() => input.focus(), 30);
  }
}

export function closeSearchModal(): void {
  const overlay = $("#search-overlay");
  if (!overlay) return;
  overlay.classList.add("hidden");
  overlay.setAttribute("aria-hidden", "true");
}

async function runSearch(query: string): Promise<void> {
  const box = $("#global-search-results");
  if (!box) return;
  if (!query.trim()) {
    box.innerHTML =
      '<div class="empty-state">Digite para buscar em títulos, caixas, etiquetas e páginas Markdown…</div>';
    return;
  }

  try {
    const results = await api.globalSearch(query);
    if (!results.length) {
      box.innerHTML = '<div class="empty-state">Nenhum resultado encontrado.</div>';
      return;
    }

    const icons: Record<SearchResult["source"], string> = {
      map: "🗺",
      node: "📦",
      tag: "🏷",
      page: "📄",
    };

    box.innerHTML = "";
    results.forEach((res) => {
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = "search-item";
      btn.innerHTML = `
        <span class="search-icon">${icons[res.source] || "🔍"}</span>
        <div class="search-body">
          <div class="search-title">${escapeHtml(res.nodeText.split("\n")[0].slice(0, 70))}</div>
          <div class="search-sub"><strong>${escapeHtml(res.mapTitle)}</strong> · ${escapeHtml(res.snippet)}</div>
        </div>
        <span class="search-tag">${res.source}</span>
      `;
      btn.addEventListener("click", () => {
        closeSearchModal();
        cb.onSelectResult(res);
      });
      box.appendChild(btn);
    });
  } catch (err) {
    box.innerHTML = `<div class="empty-state">Erro na busca: ${escapeHtml(String(err))}</div>`;
  }
}
