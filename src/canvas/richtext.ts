import {
  FONT_CATALOG,
  FONT_SIZES,
  HIGHLIGHT_COLORS,
  PRESET_COLORS,
  TEXT_COLORS,
  activeMap,
  fontStack,
  getNode,
  state,
} from "../state";
import type { SpellLang, TextAlign } from "../types";
import { $, closePopovers, sanitizeRichHtml, toast } from "../utils";

let savedRange: Range | null = null;
let savedRangeNodeId: string | null = null;

export interface RichTextCallbacks {
  onScheduleSave: () => void;
  onRenderNodes: () => void;
  onRenderEdges: () => void;
  onSaveConfig: () => void;
  startEditText: (nodeId: string, opts?: StartEditOpts) => void;
}

export interface StartEditOpts {
  selectAll?: boolean;
  placeCaretEnd?: boolean;
  silent?: boolean;
  caretRange?: Range | null;
  caretOffset?: number | null;
}

let callbacks: RichTextCallbacks;

export function initRichTextCallbacks(cb: RichTextCallbacks): void {
  callbacks = cb;
}

export function getEditingTextEl(nodeId: string | null = state.editingNodeId): HTMLElement | null {
  if (!nodeId) return null;
  return document.querySelector(`#world .node[data-id="${CSS.escape(nodeId)}"] .node-text`);
}

export function captureSelectionForToolbar(): void {
  const sel = window.getSelection();
  if (!sel || !sel.rangeCount || !state.editingNodeId) return;
  const el = getEditingTextEl(state.editingNodeId);
  if (!el) return;
  const range = sel.getRangeAt(0);
  if (el.contains(range.commonAncestorContainer)) {
    savedRange = range.cloneRange();
    savedRangeNodeId = state.editingNodeId;
  }
}

export function clearSavedSelection(): void {
  savedRange = null;
  savedRangeNodeId = null;
}

function restoreNonCollapsedSelection(nodeId: string): Range | null {
  const el = getEditingTextEl(nodeId);
  if (!el) return null;

  const sel = window.getSelection();
  if (sel && sel.rangeCount > 0) {
    const cur = sel.getRangeAt(0);
    if (!cur.collapsed && el.contains(cur.commonAncestorContainer)) {
      return cur;
    }
  }

  if (
    savedRange &&
    savedRangeNodeId === nodeId &&
    !savedRange.collapsed &&
    el.contains(savedRange.commonAncestorContainer)
  ) {
    el.focus();
    const s = window.getSelection();
    if (s) {
      s.removeAllRanges();
      s.addRange(savedRange);
    }
    return savedRange;
  }

  return null;
}

export function caretRangeFromPoint(x: number, y: number): Range | null {
  const doc = document as Document & {
    caretRangeFromPoint?: (x: number, y: number) => Range | null;
    caretPositionFromPoint?: (
      x: number,
      y: number
    ) => { offsetNode: Node; offset: number } | null;
  };
  if (doc.caretRangeFromPoint) {
    try {
      return doc.caretRangeFromPoint(x, y);
    } catch {
      /* ignore */
    }
  }
  if (doc.caretPositionFromPoint) {
    const pos = doc.caretPositionFromPoint(x, y);
    if (!pos) return null;
    const range = document.createRange();
    range.setStart(pos.offsetNode, pos.offset);
    range.collapse(true);
    return range;
  }
  return null;
}

export function getCaretOffset(el: HTMLElement): number {
  const sel = window.getSelection();
  if (!sel || !sel.rangeCount) return 0;
  const range = sel.getRangeAt(0);
  if (!el.contains(range.startContainer)) return 0;
  const pre = range.cloneRange();
  pre.selectNodeContents(el);
  pre.setEnd(range.startContainer, range.startOffset);
  return pre.toString().length;
}

export function captureCaretOffset(): number | null {
  if (!state.editingNodeId) return null;
  const el = getEditingTextEl(state.editingNodeId);
  if (!el) return null;
  return getCaretOffset(el);
}

export function setCaretOffset(el: HTMLElement, offset: number | null): void {
  if (offset == null || !el) return;
  const walker = document.createTreeWalker(el, NodeFilter.SHOW_TEXT);
  let n: Node | null;
  let acc = 0;
  while ((n = walker.nextNode())) {
    const len = n.textContent?.length ?? 0;
    if (acc + len >= offset) {
      const range = document.createRange();
      range.setStart(n, Math.max(0, Math.min(offset - acc, len)));
      range.collapse(true);
      const sel = window.getSelection();
      sel?.removeAllRanges();
      sel?.addRange(range);
      return;
    }
    acc += len;
  }
  placeCaretAtEnd(el);
}

export function tryApplyRange(el: HTMLElement, range: Range | null): boolean {
  if (!range || !el) return false;
  try {
    if (!el.contains(range.startContainer) && range.startContainer !== el) return false;
    const sel = window.getSelection();
    sel?.removeAllRanges();
    sel?.addRange(range);
    return true;
  } catch {
    return false;
  }
}

export function placeCaretAtEnd(el: HTMLElement): void {
  const range = document.createRange();
  range.selectNodeContents(el);
  range.collapse(false);
  const sel = window.getSelection();
  sel?.removeAllRanges();
  sel?.addRange(range);
}

export function syncEditingText(): void {
  if (!state.editingNodeId) return;
  const el = getEditingTextEl(state.editingNodeId);
  const node = getNode(state.editingNodeId);
  if (el && node && el.isContentEditable) {
    node.html = sanitizeRichHtml(el.innerHTML);
    node.text = el.innerText.replace(/\u00a0/g, " ").replace(/\n$/, "");
  }
}

/**
 * Applies an inline CSS property (fontSize or fontFamily) ONLY to the currently
 * selected text range inside the editing node — works reliably across nested bold/italic spans.
 */
function applyInlineSpanStyle(
  el: HTMLElement,
  styleProp: "fontSize" | "fontFamily",
  value: string
): boolean {
  const marker = "__mindflux_inline_target__";
  try {
    document.execCommand("styleWithCSS", false, "false");
  } catch {
    /* ignore */
  }
  document.execCommand("fontName", false, marker);

  const tagged = Array.from(el.querySelectorAll(`font[face="${marker}"]`));
  if (!tagged.length) return false;

  const createdSpans: HTMLSpanElement[] = [];
  for (const fontEl of tagged) {
    const span = document.createElement("span");
    span.style[styleProp] = value;
    while (fontEl.firstChild) {
      span.appendChild(fontEl.firstChild);
    }
    // Remove inner redundant style of the same property so the new value wins
    span.querySelectorAll("span").forEach((child) => {
      if ((child as HTMLElement).style[styleProp]) {
        (child as HTMLElement).style[styleProp] = "";
      }
    });
    fontEl.replaceWith(span);
    createdSpans.push(span);
  }

  // Restore selection over the newly styled spans so repeated A+/A- clicks work smoothly
  if (createdSpans.length) {
    const range = document.createRange();
    range.setStartBefore(createdSpans[0]);
    range.setEndAfter(createdSpans[createdSpans.length - 1]);
    const sel = window.getSelection();
    sel?.removeAllRanges();
    sel?.addRange(range);
    savedRange = range.cloneRange();
    savedRangeNodeId = state.editingNodeId;
  }

  return true;
}

function currentSelectedFontSize(fallback: number): number {
  const sel = window.getSelection();
  if (sel && sel.rangeCount > 0) {
    const anchor = sel.anchorNode;
    const el =
      anchor?.nodeType === Node.ELEMENT_NODE
        ? (anchor as HTMLElement)
        : anchor?.parentElement;
    if (el) {
      const px = parseFloat(window.getComputedStyle(el).fontSize);
      if (Number.isFinite(px) && px > 0) return Math.round(px);
    }
  }
  return fallback;
}

export function applyFontFamilyChoice(family: string): void {
  state.fontFamily = family;
  const node = getNode(state.selectedNodeId);
  if (!node) {
    toast("Selecione uma caixinha");
    return;
  }

  const range =
    state.editingNodeId === node.id ? restoreNonCollapsedSelection(node.id) : null;
  const el = getEditingTextEl(node.id);

  if (range && el && el.isContentEditable) {
    applyInlineSpanStyle(el, "fontFamily", fontStack(family));
    syncEditingText();
  } else {
    node.fontFamily = family;
    const textEl = document.querySelector<HTMLElement>(
      `#world .node[data-id="${CSS.escape(node.id)}"] .node-text`
    );
    if (textEl) textEl.style.fontFamily = fontStack(family);
  }

  callbacks.onRenderEdges();
  callbacks.onScheduleSave();
}

export function applyFontSizeChoice(size: number): void {
  const clamped = Math.max(8, Math.min(96, Math.round(size)));
  state.fontSize = clamped;
  const fsEl = $<HTMLSelectElement>("#font-size");
  if (fsEl) {
    const v = String(clamped);
    if (!Array.from(fsEl.options).some((o) => o.value === v)) {
      const opt = document.createElement("option");
      opt.value = v;
      opt.textContent = v;
      fsEl.appendChild(opt);
    }
    fsEl.value = v;
  }

  const node = getNode(state.selectedNodeId);
  if (!node) {
    toast("Selecione uma caixinha");
    return;
  }

  const range =
    state.editingNodeId === node.id ? restoreNonCollapsedSelection(node.id) : null;
  const el = getEditingTextEl(node.id);

  if (range && el && el.isContentEditable) {
    applyInlineSpanStyle(el, "fontSize", `${clamped}px`);
    syncEditingText();
  } else {
    node.fontSize = clamped;
    const textEl = document.querySelector<HTMLElement>(
      `#world .node[data-id="${CSS.escape(node.id)}"] .node-text`
    );
    if (textEl) textEl.style.fontSize = `${clamped}px`;
  }

  callbacks.onRenderEdges();
  callbacks.onScheduleSave();
}

export function stepFontSize(delta: 1 | -1): void {
  const node = getNode(state.selectedNodeId);
  if (!node) {
    toast("Selecione uma caixinha");
    return;
  }
  const hasSel =
    state.editingNodeId === node.id && Boolean(restoreNonCollapsedSelection(node.id));
  const cur = hasSel ? currentSelectedFontSize(node.fontSize || 14) : node.fontSize || 14;
  let nextIdx = FONT_SIZES.findIndex((s) => s >= cur);
  if (nextIdx < 0) nextIdx = FONT_SIZES.length - 1;
  if (delta > 0) {
    const higher = FONT_SIZES.find((s) => s > cur);
    applyFontSizeChoice(higher ?? Math.min(96, cur + 4));
  } else {
    const lower = [...FONT_SIZES].reverse().find((s) => s < cur);
    applyFontSizeChoice(lower ?? Math.max(8, cur - 2));
  }
}

export function applyTextAlign(align: TextAlign): void {
  const node = getNode(state.selectedNodeId);
  if (!node) {
    toast("Selecione uma caixinha");
    return;
  }

  const cmdMap: Record<TextAlign, string> = {
    left: "justifyLeft",
    center: "justifyCenter",
    right: "justifyRight",
    justify: "justifyFull",
  };

  if (state.editingNodeId === node.id) {
    const el = getEditingTextEl(node.id);
    if (el && el.isContentEditable) {
      el.focus();
      try {
        document.execCommand("styleWithCSS", false, "true");
      } catch {
        /* ignore */
      }
      document.execCommand(cmdMap[align], false);
      // If the text has no block children yet, also set base alignment on node
      if (!el.querySelector("div, p")) {
        node.align = align;
        el.style.textAlign = align;
      }
      syncEditingText();
      updateAlignButtons(align);
      callbacks.onScheduleSave();
      return;
    }
  }

  node.align = align;
  const textEl = document.querySelector<HTMLElement>(
    `#world .node[data-id="${CSS.escape(node.id)}"] .node-text`
  );
  if (textEl) textEl.style.textAlign = align;
  updateAlignButtons(align);
  callbacks.onScheduleSave();
}

export function updateAlignButtons(align: TextAlign): void {
  document.querySelectorAll<HTMLButtonElement>("[data-align]").forEach((btn) => {
    btn.classList.toggle("active", btn.dataset.align === align);
  });
}

function ensureEditingForFormat(): boolean {
  if (!state.selectedNodeId) {
    toast("Selecione uma caixinha");
    return false;
  }
  if (state.editingNodeId !== state.selectedNodeId) {
    callbacks.startEditText(state.selectedNodeId, { selectAll: true });
  }
  return true;
}

export function applyFormat(cmd: string, value: string | null = null): void {
  if (!ensureEditingForFormat()) return;
  try {
    document.execCommand("styleWithCSS", false, "true");
  } catch {
    /* ignore */
  }
  if (cmd === "hiliteColor") {
    const ok = document.execCommand("hiliteColor", false, value ?? "transparent");
    if (!ok) document.execCommand("backColor", false, value ?? "transparent");
  } else {
    document.execCommand(cmd, false, value ?? undefined);
  }
  syncEditingText();
  updateFormatButtons();
  callbacks.onScheduleSave();
}

export function updateFormatButtons(): void {
  const bold = $("#fmt-bold");
  const italic = $("#fmt-italic");
  const under = $("#fmt-underline");
  try {
    bold?.classList.toggle("active", document.queryCommandState("bold"));
    italic?.classList.toggle("active", document.queryCommandState("italic"));
    under?.classList.toggle("active", document.queryCommandState("underline"));
    if (document.queryCommandState("justifyCenter")) updateAlignButtons("center");
    else if (document.queryCommandState("justifyRight")) updateAlignButtons("right");
    else if (document.queryCommandState("justifyFull")) updateAlignButtons("justify");
    else if (document.queryCommandState("justifyLeft")) updateAlignButtons("left");
  } catch {
    /* ignore */
  }
}

export function syncFontControls(node: { fontFamily?: string; fontSize?: number; align?: TextAlign } | null): void {
  const ff = $<HTMLSelectElement>("#font-family");
  const fs = $<HTMLSelectElement>("#font-size");
  if (ff && node?.fontFamily) {
    if (!Array.from(ff.options).some((o) => o.value === node.fontFamily)) {
      const opt = document.createElement("option");
      opt.value = node.fontFamily;
      opt.textContent = node.fontFamily;
      ff.appendChild(opt);
    }
    ff.value = node.fontFamily;
  }
  if (fs && node?.fontSize) {
    const v = String(node.fontSize);
    if (!Array.from(fs.options).some((o) => o.value === v)) {
      const opt = document.createElement("option");
      opt.value = v;
      opt.textContent = v;
      fs.appendChild(opt);
    }
    fs.value = v;
  }
  if (node?.align) updateAlignButtons(node.align);
}

export function syncColorSwatches(color: string): void {
  const preset = PRESET_COLORS.some((c) => c.toLowerCase() === String(color || "").toLowerCase());
  document.querySelectorAll<HTMLButtonElement>(".swatch[data-color]").forEach((s) => {
    s.classList.toggle(
      "active",
      (s.dataset.color || "").toLowerCase() === String(color || "").toLowerCase()
    );
  });
  const custom = $("#btn-custom-color");
  if (custom) {
    custom.classList.toggle("active", !preset && Boolean(color));
    if (!preset && color) custom.style.setProperty("--c", color);
  }
}

export function applyColorToSelected(color: string): void {
  if (color) state.color = color;
  syncColorSwatches(state.color);
  const node = getNode(state.selectedNodeId);
  if (!node) return;
  node.color = state.color;
  callbacks.onRenderNodes();
  callbacks.onScheduleSave();
}

export function setSpellLang(lang: SpellLang, silent = false): void {
  state.spellLang = lang;
  state.config.spellLang = lang;
  document.querySelectorAll<HTMLButtonElement>("[data-lang]").forEach((b) => {
    b.classList.toggle("active", b.dataset.lang === lang);
  });
  document.querySelectorAll<HTMLElement>(".node-text, #node-page-editor").forEach((el) => {
    el.lang = lang;
    el.setAttribute("spellcheck", "true");
  });
  if (!silent) {
    const labels: Record<SpellLang, string> = {
      "pt-BR": "Corretor: Português (Brasil)",
      en: "Spell checker: English",
      es: "Corrector: Español",
    };
    toast(labels[lang]);
    callbacks.onSaveConfig();
  }
}

export function populateFontControls(): void {
  const ff = $<HTMLSelectElement>("#font-family");
  const fs = $<HTMLSelectElement>("#font-size");
  if (ff) {
    ff.innerHTML = "";
    const groups: { label: string; key: "free" | "win" }[] = [
      { label: "Fontes livres (Linux / Web)", key: "free" },
      { label: "Sistema / Windows", key: "win" },
    ];
    groups.forEach(({ label, key }) => {
      const og = document.createElement("optgroup");
      og.label = label;
      FONT_CATALOG.filter((f) => f.group === key).forEach((f) => {
        const opt = document.createElement("option");
        opt.value = f.name;
        opt.textContent = f.name;
        opt.style.fontFamily = f.stack;
        if (f.name === "DM Sans") opt.selected = true;
        og.appendChild(opt);
      });
      ff.appendChild(og);
    });
  }
  if (fs) {
    fs.innerHTML = "";
    FONT_SIZES.forEach((n) => {
      const opt = document.createElement("option");
      opt.value = String(n);
      opt.textContent = String(n);
      if (n === 14) opt.selected = true;
      fs.appendChild(opt);
    });
  }
}

function palette256(): string[] {
  const colors: string[] = [];
  for (let r = 0; r < 6; r++) {
    for (let g = 0; g < 6; g++) {
      for (let b = 0; b < 6; b++) {
        const hex =
          "#" + [r, g, b].map((v) => (v * 51).toString(16).padStart(2, "0")).join("");
        colors.push(hex);
      }
    }
  }
  for (let i = 0; i < 40; i++) {
    const v = Math.round((i * 255) / 39).toString(16).padStart(2, "0");
    colors.push(`#${v}${v}${v}`);
  }
  return colors;
}

export function buildPalettes(): void {
  const box = $("#palette-256");
  if (box) {
    box.innerHTML = "";
    palette256().forEach((hex) => {
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = "cell";
      btn.style.background = hex;
      btn.title = hex;
      btn.addEventListener("mousedown", (e) => e.preventDefault());
      btn.addEventListener("click", (e) => {
        e.stopPropagation();
        applyColorToSelected(hex);
        const custom = $("#btn-custom-color");
        if (custom) custom.style.background = hex;
        closePopovers();
      });
      box.appendChild(btn);
    });
    const foot = document.createElement("div");
    foot.className = "palette-256-footer";
    foot.innerHTML = `<span>Hex</span><input type="text" id="custom-hex" maxlength="7" placeholder="#7c6af7" spellcheck="false" />`;
    box.appendChild(foot);
    foot.querySelector("input")?.addEventListener("keydown", (e) => {
      e.stopPropagation();
      if (e.key === "Enter") {
        let v = (e.currentTarget as HTMLInputElement).value.trim();
        if (/^[0-9a-fA-F]{6}$/.test(v)) v = `#${v}`;
        if (/^#[0-9a-fA-F]{6}$/.test(v)) {
          applyColorToSelected(v);
          closePopovers();
        } else {
          toast("Use um hex como #7c6af7");
        }
      }
    });
  }

  const textBox = $("#text-color-palette");
  if (textBox) {
    textBox.innerHTML = "";
    TEXT_COLORS.forEach((c) => {
      const b = document.createElement("button");
      b.type = "button";
      b.style.background = c;
      b.title = c;
      b.addEventListener("mousedown", (e) => e.preventDefault());
      b.addEventListener("click", (e) => {
        e.stopPropagation();
        applyFormat("foreColor", c);
        const btn = $("#fmt-color");
        if (btn) btn.style.setProperty("--fmt-color", c);
        closePopovers();
      });
      textBox.appendChild(b);
    });
  }

  const hiBox = $("#highlight-palette");
  if (hiBox) {
    hiBox.innerHTML = "";
    HIGHLIGHT_COLORS.forEach(({ c, t }) => {
      const b = document.createElement("button");
      b.type = "button";
      b.style.background = c === "transparent" ? "var(--bg-elev)" : c;
      b.title = t;
      if (c === "transparent") b.textContent = "×";
      b.addEventListener("mousedown", (e) => e.preventDefault());
      b.addEventListener("click", (e) => {
        e.stopPropagation();
        applyFormat("hiliteColor", c);
        closePopovers();
      });
      hiBox.appendChild(b);
    });
  }
}

export function bindRichTextToolbar(): void {
  // NEVER call preventDefault on <select>, otherwise the dropdown won't open!
  [
    "#fmt-bold",
    "#fmt-italic",
    "#fmt-underline",
    "#fmt-color",
    "#fmt-highlight",
    "#fmt-size-inc",
    "#fmt-size-dec",
  ].forEach((sel) => {
    $(sel)?.addEventListener("mousedown", (e) => e.preventDefault());
  });
  document.querySelectorAll("[data-align]").forEach((btn) => {
    btn.addEventListener("mousedown", (e) => e.preventDefault());
    btn.addEventListener("click", () => {
      const align = (btn as HTMLElement).dataset.align as TextAlign;
      if (align) applyTextAlign(align);
    });
  });

  ["#font-family", "#font-size"].forEach((sel) => {
    $(sel)?.addEventListener("mousedown", (e) => {
      captureSelectionForToolbar();
      e.stopPropagation();
    });
    $(sel)?.addEventListener("click", (e) => e.stopPropagation());
  });

  $("#fmt-bold")?.addEventListener("click", () => applyFormat("bold"));
  $("#fmt-italic")?.addEventListener("click", () => applyFormat("italic"));
  $("#fmt-underline")?.addEventListener("click", () => applyFormat("underline"));
  $("#fmt-size-inc")?.addEventListener("click", () => stepFontSize(1));
  $("#fmt-size-dec")?.addEventListener("click", () => stepFontSize(-1));

  $("#font-family")?.addEventListener("change", (e) => {
    applyFontFamilyChoice((e.target as HTMLSelectElement).value);
  });
  $("#font-size")?.addEventListener("change", (e) => {
    applyFontSizeChoice(Number((e.target as HTMLSelectElement).value) || 14);
  });

  document.querySelectorAll<HTMLButtonElement>("[data-lang]").forEach((b) => {
    b.addEventListener("click", () => {
      const lang = b.dataset.lang as SpellLang;
      if (lang) setSpellLang(lang);
    });
  });

  document.addEventListener("selectionchange", () => {
    if (state.editingNodeId) {
      captureSelectionForToolbar();
      updateFormatButtons();
    }
  });

  // Unused import guard
  void activeMap;
}
