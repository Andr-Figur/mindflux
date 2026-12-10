import {
  FONT_CATALOG,
  FONT_SIZES,
  HIGHLIGHT_COLORS,
  PRESET_COLORS,
  TEXT_COLORS,
  fontStack,
  getNode,
  state,
} from "../state";
import type { SpellLang, TextAlign } from "../types";
import { $, closePopovers, sanitizeRichHtml, toast } from "../utils";

let savedRange: Range | null = null;
let savedRangeNodeId: string | null = null;
let toolbarInteracting = false;
let toolbarInteractResetTimer: number | undefined;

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

export function isToolbarInteracting(): boolean {
  return toolbarInteracting;
}

function markToolbarInteracting(ms = 600): void {
  toolbarInteracting = true;
  window.clearTimeout(toolbarInteractResetTimer);
  toolbarInteractResetTimer = window.setTimeout(() => {
    toolbarInteracting = false;
  }, ms);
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

function getActiveOrSavedRange(nodeId: string, requireNonCollapsed: boolean): Range | null {
  const el = getEditingTextEl(nodeId);
  if (!el) return null;

  const sel = window.getSelection();
  if (sel && sel.rangeCount > 0) {
    const cur = sel.getRangeAt(0);
    if (el.contains(cur.commonAncestorContainer)) {
      if (!requireNonCollapsed || !cur.collapsed) {
        return cur;
      }
    }
  }

  if (
    savedRange &&
    savedRangeNodeId === nodeId &&
    el.contains(savedRange.commonAncestorContainer) &&
    (!requireNonCollapsed || !savedRange.collapsed)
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

// ---------- Bulletproof Range-based Inline Styling (font-size / font-family) ----------

function collectSelectedTextNodes(root: HTMLElement, range: Range): Text[] {
  const result: Text[] = [];
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  let node: Node | null;
  while ((node = walker.nextNode())) {
    const textNode = node as Text;
    if (!textNode.nodeValue || textNode.nodeValue.length === 0) continue;
    if (range.intersectsNode(textNode)) {
      result.push(textNode);
    }
  }
  return result;
}

/**
 * Wraps or updates ONLY the exact selected text characters inside `range`
 * with `<span style="font-size: ...">` or `<span style="font-family: ...">`.
 * Works across multi-line selections, bold/italic elements, and accented UTF-8 text.
 */
function applyInlineStyleToRange(
  el: HTMLElement,
  range: Range,
  styleProp: "fontSize" | "fontFamily",
  value: string
): boolean {
  if (range.collapsed) return false;

  // Capture endpoints before splitting text nodes
  const startContainer = range.startContainer;
  const startOffset = range.startOffset;
  const endContainer = range.endContainer;
  const endOffset = range.endOffset;

  const intersecting = collectSelectedTextNodes(el, range);
  if (!intersecting.length) return false;

  const slices: Text[] = [];

  for (const tNode of intersecting) {
    let target = tNode;
    let sliceStart = 0;
    let sliceEnd = target.nodeValue?.length ?? 0;

    if (tNode === startContainer) {
      sliceStart = Math.max(0, Math.min(startOffset, sliceEnd));
    }
    if (tNode === endContainer) {
      sliceEnd = Math.max(sliceStart, Math.min(endOffset, sliceEnd));
    }
    if (sliceEnd <= sliceStart) continue;

    // Split right boundary first so left offset stays valid
    if (sliceEnd < (target.nodeValue?.length ?? 0)) {
      target.splitText(sliceEnd);
    }
    if (sliceStart > 0) {
      target = target.splitText(sliceStart);
    }
    slices.push(target);
  }

  if (!slices.length) return false;

  for (const textSlice of slices) {
    const parent = textSlice.parentElement;
    if (
      parent &&
      parent !== el &&
      parent.tagName === "SPAN" &&
      parent.childNodes.length === 1
    ) {
      parent.style[styleProp] = value;
    } else {
      const span = document.createElement("span");
      span.style[styleProp] = value;
      textSlice.parentNode?.insertBefore(span, textSlice);
      span.appendChild(textSlice);
    }
  }

  // Re-select the exact styled text range so repeated clicks (e.g. A+ A+ A+) keep working!
  const newRange = document.createRange();
  const first = slices[0];
  const last = slices[slices.length - 1];
  newRange.setStart(first, 0);
  newRange.setEnd(last, last.nodeValue?.length ?? 0);

  el.focus();
  const sel = window.getSelection();
  sel?.removeAllRanges();
  sel?.addRange(newRange);
  savedRange = newRange.cloneRange();
  savedRangeNodeId = state.editingNodeId;
  return true;
}

function getElementAtSelection(el: HTMLElement): HTMLElement | null {
  const sel = window.getSelection();
  if (!sel || !sel.rangeCount) return null;
  const r = sel.getRangeAt(0);
  if (!el.contains(r.commonAncestorContainer)) return null;
  let n: Node | null = r.startContainer;
  if (n.nodeType === Node.TEXT_NODE) n = n.parentElement;
  if (n === el && r.startOffset < el.childNodes.length) {
    const child = el.childNodes[r.startOffset];
    if (child?.nodeType === Node.ELEMENT_NODE) return child as HTMLElement;
    if (child?.nodeType === Node.TEXT_NODE) return el;
  }
  return n instanceof HTMLElement ? n : el;
}

function currentSelectedFontSize(el: HTMLElement | null, fallback: number): number {
  if (el) {
    const target = getElementAtSelection(el);
    if (target) {
      const px = parseFloat(window.getComputedStyle(target).fontSize);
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

  const el = getEditingTextEl(node.id);
  const range =
    state.editingNodeId === node.id ? getActiveOrSavedRange(node.id, true) : null;

  if (range && el && el.isContentEditable) {
    applyInlineStyleToRange(el, range, "fontFamily", fontStack(family));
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
  setFontSizeSelectValue(clamped);

  const node = getNode(state.selectedNodeId);
  if (!node) {
    toast("Selecione uma caixinha");
    return;
  }

  const el = getEditingTextEl(node.id);
  const range =
    state.editingNodeId === node.id ? getActiveOrSavedRange(node.id, true) : null;

  if (range && el && el.isContentEditable) {
    applyInlineStyleToRange(el, range, "fontSize", `${clamped}px`);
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

function setFontSizeSelectValue(size: number): void {
  const fsEl = $<HTMLSelectElement>("#font-size");
  if (!fsEl) return;
  const v = String(Math.round(size));
  if (!Array.from(fsEl.options).some((o) => o.value === v)) {
    const opt = document.createElement("option");
    opt.value = v;
    opt.textContent = v;
    fsEl.appendChild(opt);
  }
  fsEl.value = v;
}

export function stepFontSize(delta: 1 | -1): void {
  const node = getNode(state.selectedNodeId);
  if (!node) {
    toast("Selecione uma caixinha");
    return;
  }
  const el = getEditingTextEl(node.id);
  const range =
    state.editingNodeId === node.id ? getActiveOrSavedRange(node.id, true) : null;
  const cur =
    range && el
      ? currentSelectedFontSize(el, node.fontSize || 14)
      : node.fontSize || 14;

  if (delta > 0) {
    const higher = FONT_SIZES.find((s) => s > cur);
    applyFontSizeChoice(higher ?? Math.min(96, cur + 4));
  } else {
    const lower = [...FONT_SIZES].reverse().find((s) => s < cur);
    applyFontSizeChoice(lower ?? Math.max(8, cur - 2));
  }
}

// ---------- Per-Paragraph Independent Alignment ----------

/**
 * Ensures top-level content inside `.node-text` is organized into independent `<div>`
 * paragraph blocks (also splitting top-level `<br>` or newline text into separate `<div>`s)
 * while preserving the user's current selection/caret.
 */
function ensureParagraphBlocks(el: HTMLElement): HTMLElement[] {
  const sel = window.getSelection();
  let startMarker: HTMLSpanElement | null = null;
  let endMarker: HTMLSpanElement | null = null;
  let hadSelection = false;

  if (sel && sel.rangeCount > 0 && el.contains(sel.getRangeAt(0).commonAncestorContainer)) {
    const r = sel.getRangeAt(0).cloneRange();
    hadSelection = true;

    endMarker = document.createElement("span");
    endMarker.dataset.mfMarker = "end";
    const endR = r.cloneRange();
    endR.collapse(false);
    endR.insertNode(endMarker);

    startMarker = document.createElement("span");
    startMarker.dataset.mfMarker = "start";
    const startR = r.cloneRange();
    startR.collapse(true);
    startR.insertNode(startMarker);
  }

  const isBlockTag = (n: Node): n is HTMLElement =>
    n.nodeType === Node.ELEMENT_NODE &&
    ((n as HTMLElement).tagName === "DIV" || (n as HTMLElement).tagName === "P");

  // Flatten any top-level bare text/inline nodes (and split on `\n` or `<br>`) into <div> paragraphs
  const existingChildren = Array.from(el.childNodes);
  const hasNonBlocks = existingChildren.some((c) => !isBlockTag(c));

  if (hasNonBlocks) {
    const newChildren: HTMLElement[] = [];
    let currentDiv: HTMLElement | null = null;

    const flushDiv = () => {
      if (currentDiv) {
        if (currentDiv.childNodes.length === 0) {
          currentDiv.appendChild(document.createElement("br"));
        }
        newChildren.push(currentDiv);
        currentDiv = null;
      }
    };

    const ensureDiv = () => {
      if (!currentDiv) {
        currentDiv = document.createElement("div");
      }
      return currentDiv;
    };

    for (const child of existingChildren) {
      if (isBlockTag(child)) {
        flushDiv();
        newChildren.push(child);
      } else if (child.nodeType === Node.ELEMENT_NODE && (child as HTMLElement).tagName === "BR") {
        ensureDiv();
        flushDiv();
      } else if (child.nodeType === Node.TEXT_NODE && (child.nodeValue || "").includes("\n")) {
        const parts = (child.nodeValue || "").split("\n");
        parts.forEach((part, idx) => {
          if (idx > 0) flushDiv();
          const d = ensureDiv();
          if (part.length > 0) d.appendChild(document.createTextNode(part));
        });
      } else {
        ensureDiv().appendChild(child);
      }
    }
    flushDiv();

    el.innerHTML = "";
    newChildren.forEach((d) => el.appendChild(d));
  }

  // Restore exact selection from markers
  if (hadSelection && startMarker && endMarker) {
    const restored = document.createRange();
    restored.setStartAfter(startMarker);
    restored.setEndBefore(endMarker);
    startMarker.remove();
    endMarker.remove();
    const s = window.getSelection();
    s?.removeAllRanges();
    s?.addRange(restored);
    savedRange = restored.cloneRange();
    savedRangeNodeId = state.editingNodeId;
  }

  return Array.from(el.children).filter(isBlockTag);
}

export function applyTextAlign(align: TextAlign): void {
  const node = getNode(state.selectedNodeId);
  if (!node) {
    toast("Selecione uma caixinha");
    return;
  }

  const el = getEditingTextEl(node.id);
  if (state.editingNodeId === node.id && el && el.isContentEditable) {
    const range = getActiveOrSavedRange(node.id, false);
    const blocks = ensureParagraphBlocks(el);
    const freshRange = getActiveOrSavedRange(node.id, false) || range;

    let touched = 0;
    if (freshRange && blocks.length) {
      for (const block of blocks) {
        const hits =
          freshRange.intersectsNode(block) ||
          block.contains(freshRange.startContainer) ||
          block.contains(freshRange.endContainer) ||
          freshRange.startContainer === block;
        if (hits) {
          block.style.textAlign = align;
          touched += 1;
        }
      }
    }

    if (touched === 0 && blocks.length > 0) {
      blocks[blocks.length - 1].style.textAlign = align;
    }

    syncEditingText();
    updateAlignButtons(align);
    callbacks.onRenderEdges();
    callbacks.onScheduleSave();
    return;
  }

  // Not editing: align the whole card & all its paragraphs
  node.align = align;
  const textEl = document.querySelector<HTMLElement>(
    `#world .node[data-id="${CSS.escape(node.id)}"] .node-text`
  );
  if (textEl) {
    textEl.style.textAlign = align;
    textEl.querySelectorAll<HTMLElement>("div, p").forEach((b) => {
      b.style.textAlign = align;
    });
    node.html = sanitizeRichHtml(textEl.innerHTML);
  }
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
  } else {
    getActiveOrSavedRange(state.selectedNodeId, false);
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
  captureSelectionForToolbar();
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
  } catch {
    /* ignore */
  }

  const el = getEditingTextEl(state.editingNodeId);
  if (!el) return;
  const target = getElementAtSelection(el);
  if (!target) return;

  const cs = window.getComputedStyle(target);
  const px = parseFloat(cs.fontSize);
  if (Number.isFinite(px) && px > 0) {
    setFontSizeSelectValue(Math.round(px));
  }

  // Detect active paragraph alignment
  let block: HTMLElement | null = target;
  while (block && block !== el && block.tagName !== "DIV" && block.tagName !== "P") {
    block = block.parentElement;
  }
  const ta = (block && block !== el ? block.style.textAlign : cs.textAlign) || "left";
  if (ta === "center" || ta === "right" || ta === "justify" || ta === "left") {
    updateAlignButtons(ta);
  } else {
    updateAlignButtons("left");
  }
}

export function syncFontControls(
  node: { fontFamily?: string; fontSize?: number; align?: TextAlign } | null
): void {
  const ff = $<HTMLSelectElement>("#font-family");
  if (ff && node?.fontFamily) {
    if (!Array.from(ff.options).some((o) => o.value === node.fontFamily)) {
      const opt = document.createElement("option");
      opt.value = node.fontFamily;
      opt.textContent = node.fontFamily;
      ff.appendChild(opt);
    }
    ff.value = node.fontFamily;
  }
  if (node?.fontSize) {
    setFontSizeSelectValue(node.fontSize);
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
      btn.addEventListener("mousedown", (e) => {
        markToolbarInteracting();
        e.preventDefault();
      });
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
      b.addEventListener("mousedown", (e) => {
        markToolbarInteracting();
        e.preventDefault();
      });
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
      b.addEventListener("mousedown", (e) => {
        markToolbarInteracting();
        e.preventDefault();
      });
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
  // Guard toolbar clicks so blur on .node-text never cancels edit mode prematurely
  $("#canvas-toolbar")?.addEventListener(
    "pointerdown",
    () => {
      captureSelectionForToolbar();
      markToolbarInteracting(1200);
    },
    true
  );

  // NEVER call preventDefault on <select>, otherwise the native dropdown won't open!
  [
    "#fmt-bold",
    "#fmt-italic",
    "#fmt-underline",
    "#fmt-color",
    "#fmt-highlight",
    "#fmt-size-inc",
    "#fmt-size-dec",
  ].forEach((sel) => {
    $(sel)?.addEventListener("mousedown", (e) => {
      captureSelectionForToolbar();
      markToolbarInteracting();
      e.preventDefault();
    });
  });

  document.querySelectorAll("[data-align]").forEach((btn) => {
    btn.addEventListener("mousedown", (e) => {
      captureSelectionForToolbar();
      markToolbarInteracting();
      e.preventDefault();
    });
    btn.addEventListener("click", () => {
      const align = (btn as HTMLElement).dataset.align as TextAlign;
      if (align) applyTextAlign(align);
    });
  });

  ["#font-family", "#font-size"].forEach((sel) => {
    $(sel)?.addEventListener("mousedown", (e) => {
      captureSelectionForToolbar();
      markToolbarInteracting(5000);
      e.stopPropagation();
    });
    $(sel)?.addEventListener("click", (e) => e.stopPropagation());
    $(sel)?.addEventListener("blur", () => {
      markToolbarInteracting(200);
    });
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
}
