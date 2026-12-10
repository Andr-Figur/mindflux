import DOMPurify from "dompurify";
import { marked } from "marked";
import type { MindNode } from "./types";

export const $ = <T extends HTMLElement = HTMLElement>(sel: string): T | null =>
  document.querySelector(sel) as T | null;

export function uid(): string {
  return (
    crypto.randomUUID?.() ??
    `n_${Date.now().toString(36)}_${Math.random().toString(36).slice(2, 8)}`
  );
}

export function escapeHtml(s: string): string {
  return String(s ?? "")
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

const ALLOWED_HTML_TAGS = new Set([
  "B",
  "I",
  "U",
  "STRONG",
  "EM",
  "SPAN",
  "BR",
  "DIV",
  "MARK",
  "FONT",
  "P",
  "S",
]);

export function sanitizeRichHtml(html: string): string {
  const wrap = document.createElement("div");
  wrap.innerHTML = String(html || "");
  wrap.querySelectorAll("script,iframe,object,link,meta,style").forEach((n) => n.remove());
  wrap.querySelectorAll("*").forEach((n) => {
    if (!ALLOWED_HTML_TAGS.has(n.tagName)) {
      n.replaceWith(...Array.from(n.childNodes));
    }
  });
  wrap.querySelectorAll("*").forEach((n) => {
    const el = n as HTMLElement;
    for (const attr of Array.from(el.attributes)) {
      const name = attr.name.toLowerCase();
      if (name.startsWith("on") || (name !== "style" && name !== "color")) {
        el.removeAttribute(attr.name);
      }
    }
    if (el.hasAttribute("style")) {
      const s = el.style;
      const keep = {
        color: s.color,
        backgroundColor: s.backgroundColor,
        fontFamily: s.fontFamily,
        fontSize: s.fontSize,
        fontWeight: s.fontWeight,
        fontStyle: s.fontStyle,
        textDecoration: s.textDecoration,
        textAlign: s.textAlign,
      };
      el.removeAttribute("style");
      for (const [k, v] of Object.entries(keep)) {
        if (v) (el.style as unknown as Record<string, string>)[k] = v;
      }
    }
  });
  return wrap.innerHTML;
}

export function renderMarkdownSafe(md: string): string {
  const raw = marked.parse(md || "", { async: false, breaks: true, gfm: true }) as string;
  return DOMPurify.sanitize(raw);
}

export function nodePlainText(node: MindNode | null): string {
  if (!node) return "";
  if (node.text) return node.text;
  if (node.html) {
    const d = document.createElement("div");
    d.innerHTML = node.html;
    return d.innerText;
  }
  return "";
}

export function todayYmd(): string {
  const d = new Date();
  const y = d.getFullYear();
  const m = String(d.getMonth() + 1).padStart(2, "0");
  const day = String(d.getDate()).padStart(2, "0");
  return `${y}-${m}-${day}`;
}

export function formatShortDate(iso: string | null | undefined): string {
  if (!iso) return "—";
  try {
    const d = new Date(iso);
    if (Number.isNaN(d.getTime())) return iso.slice(0, 10);
    return d.toLocaleString("pt-BR", {
      day: "2-digit",
      month: "short",
      hour: "2-digit",
      minute: "2-digit",
    });
  } catch {
    return iso.slice(0, 10);
  }
}

let toastTimer: number | undefined;
export function toast(msg: string, ms = 2400): void {
  const el = $("#toast");
  if (!el) return;
  el.textContent = msg;
  el.classList.remove("hidden");
  window.clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => el.classList.add("hidden"), ms);
}

export function closePopovers(): void {
  document.querySelectorAll(".popover").forEach((p) => p.classList.add("hidden"));
  $("#btn-export")?.setAttribute("aria-expanded", "false");
  document
    .querySelectorAll(".tab[aria-expanded]")
    .forEach((t) => t.setAttribute("aria-expanded", "false"));
}

export function compressImageFile(file: File, maxSide = 1280, quality = 0.86): Promise<string> {
  return new Promise((resolve, reject) => {
    const url = URL.createObjectURL(file);
    const img = new Image();
    img.onload = () => {
      const scale = Math.min(1, maxSide / img.width, maxSide / img.height);
      const w = Math.max(1, Math.round(img.width * scale));
      const h = Math.max(1, Math.round(img.height * scale));
      const canvas = document.createElement("canvas");
      canvas.width = w;
      canvas.height = h;
      const ctx = canvas.getContext("2d");
      if (!ctx) {
        URL.revokeObjectURL(url);
        reject(new Error("Canvas indisponível"));
        return;
      }
      ctx.drawImage(img, 0, 0, w, h);
      URL.revokeObjectURL(url);
      const usePng = file.type === "image/png" && file.size < 600 * 1024 && scale === 1;
      resolve(canvas.toDataURL(usePng ? "image/png" : "image/jpeg", quality));
    };
    img.onerror = () => {
      URL.revokeObjectURL(url);
      const reader = new FileReader();
      reader.onload = () => resolve(String(reader.result || ""));
      reader.onerror = reject;
      reader.readAsDataURL(file);
    };
    img.src = url;
  });
}

// ---------- WebView2-safe Dialog Helpers ----------

export function showPrompt(
  title: string,
  message: string,
  defaultValue = ""
): Promise<string | null> {
  return new Promise((resolve) => {
    const overlay = $("#dialog-overlay")!;
    const titleEl = $("#dialog-title")!;
    const msgEl = $("#dialog-message")!;
    const input = $<HTMLInputElement>("#dialog-input")!;
    const okBtn = $<HTMLButtonElement>("#dialog-ok")!;
    const cancelBtn = $<HTMLButtonElement>("#dialog-cancel")!;

    titleEl.textContent = title;
    msgEl.textContent = message;
    input.classList.remove("hidden");
    input.value = defaultValue;
    okBtn.textContent = "Confirmar";
    overlay.classList.remove("hidden");
    overlay.setAttribute("aria-hidden", "false");

    const cleanup = (val: string | null) => {
      overlay.classList.add("hidden");
      overlay.setAttribute("aria-hidden", "true");
      okBtn.onclick = null;
      cancelBtn.onclick = null;
      input.onkeydown = null;
      overlay.onclick = null;
      resolve(val);
    };

    okBtn.onclick = () => cleanup(input.value);
    cancelBtn.onclick = () => cleanup(null);
    overlay.onclick = (e) => {
      if (e.target === overlay) cleanup(null);
    };
    input.onkeydown = (e) => {
      e.stopPropagation();
      if (e.key === "Enter") cleanup(input.value);
      if (e.key === "Escape") cleanup(null);
    };

    window.setTimeout(() => {
      input.focus();
      input.select();
    }, 30);
  });
}

export function showConfirm(
  title: string,
  message: string,
  okLabel = "Confirmar"
): Promise<boolean> {
  return new Promise((resolve) => {
    const overlay = $("#dialog-overlay")!;
    const titleEl = $("#dialog-title")!;
    const msgEl = $("#dialog-message")!;
    const input = $<HTMLInputElement>("#dialog-input")!;
    const okBtn = $<HTMLButtonElement>("#dialog-ok")!;
    const cancelBtn = $<HTMLButtonElement>("#dialog-cancel")!;

    titleEl.textContent = title;
    msgEl.textContent = message;
    input.classList.add("hidden");
    okBtn.textContent = okLabel;
    overlay.classList.remove("hidden");
    overlay.setAttribute("aria-hidden", "false");

    const cleanup = (val: boolean) => {
      overlay.classList.add("hidden");
      overlay.setAttribute("aria-hidden", "true");
      okBtn.onclick = null;
      cancelBtn.onclick = null;
      overlay.onclick = null;
      resolve(val);
    };

    okBtn.onclick = () => cleanup(true);
    cancelBtn.onclick = () => cleanup(false);
    overlay.onclick = (e) => {
      if (e.target === overlay) cleanup(false);
    };
    window.setTimeout(() => okBtn.focus(), 30);
  });
}
