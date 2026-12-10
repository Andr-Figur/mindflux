import { DEFAULT_NODE_WIDTH, activeMap, getNode } from "../state";
import { toast } from "../utils";

interface TreeNode {
  id: string;
  w: number;
  h: number;
  children: TreeNode[];
}

export function autoOrganizeLayout(
  worldEl: HTMLElement,
  getHiddenNodeIds: () => Set<string>,
  finishEditIfAny: () => void,
  onDone: () => void
): void {
  const map = activeMap();
  if (!map || !map.nodes.length) {
    toast("Nada para organizar");
    return;
  }
  finishEditIfAny();

  const hidden = getHiddenNodeIds();
  const visible = map.nodes.filter((n) => !hidden.has(n.id));
  const ids = new Set(visible.map((n) => n.id));
  const edges = map.edges.filter((e) => ids.has(e.from) && ids.has(e.to));

  const sizes: Record<string, { w: number; h: number }> = {};
  visible.forEach((n) => {
    const el = worldEl.querySelector<HTMLElement>(`.node[data-id="${CSS.escape(n.id)}"]`);
    sizes[n.id] = {
      w: el ? el.offsetWidth : n.width || DEFAULT_NODE_WIDTH,
      h: el ? el.offsetHeight : 92,
    };
  });

  const children = new Map<string, string[]>();
  const incoming = new Map<string, number>();
  ids.forEach((id) => {
    children.set(id, []);
    incoming.set(id, 0);
  });
  edges.forEach((e) => {
    children.get(e.from)?.push(e.to);
    incoming.set(e.to, (incoming.get(e.to) || 0) + 1);
  });

  const H_GAP = 76;
  const V_GAP = 28;

  function layoutSubtree(id: string, visited: Set<string>): TreeNode {
    visited.add(id);
    const kids = (children.get(id) || []).filter((c) => !visited.has(c) && ids.has(c));
    const my = sizes[id] || { w: DEFAULT_NODE_WIDTH, h: 92 };
    if (!kids.length) {
      return { id, w: my.w, h: my.h, children: [] };
    }
    const sub = kids.map((k) => layoutSubtree(k, visited));
    const kidsH = sub.reduce((s, t) => s + t.h, 0) + V_GAP * (sub.length - 1);
    const kidsW = Math.max(...sub.map((t) => t.w));
    return {
      id,
      w: my.w + H_GAP + kidsW,
      h: Math.max(my.h, kidsH),
      children: sub,
    };
  }

  function assignPos(
    tree: TreeNode,
    x: number,
    y: number,
    pos: Record<string, { x: number; y: number }>
  ): void {
    const my = sizes[tree.id] || { w: DEFAULT_NODE_WIDTH, h: 92 };
    const nodeY = y + (tree.h - my.h) / 2;
    pos[tree.id] = { x, y: nodeY };
    let ky = y;
    const childX = x + my.w + H_GAP;
    tree.children.forEach((ch) => {
      assignPos(ch, childX, ky, pos);
      ky += ch.h + V_GAP;
    });
  }

  const visited = new Set<string>();
  const roots = visible.filter((n) => (incoming.get(n.id) || 0) === 0);
  if (!roots.length && visible.length) roots.push(visible[0]);

  const forests: TreeNode[] = [];
  roots.forEach((r) => {
    if (!visited.has(r.id)) forests.push(layoutSubtree(r.id, visited));
  });
  visible.forEach((n) => {
    if (!visited.has(n.id)) forests.push(layoutSubtree(n.id, visited));
  });

  const pos: Record<string, { x: number; y: number }> = {};
  let y = 80;
  forests.forEach((f) => {
    assignPos(f, 80, y, pos);
    y += f.h + 56;
  });

  Object.entries(pos).forEach(([id, p]) => {
    const n = getNode(id);
    if (!n) return;
    n.x = Math.round(p.x);
    n.y = Math.round(p.y);
  });

  onDone();
  toast("Caixinhas organizadas");
}
