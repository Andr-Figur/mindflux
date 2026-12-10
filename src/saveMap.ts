import { api } from "./api";
import { state } from "./state";
import type { MapFile, SaveMapResult } from "./types";
import { $, formatShortDate, toast } from "./utils";

let conflictOpen = false;

function promptConflictResolution(
  localMap: MapFile,
  diskMap: MapFile
): Promise<"merge" | "reload" | "overwrite"> {
  return new Promise((resolve) => {
    const overlay = $("#conflict-overlay")!;
    const msg = $("#conflict-message")!;
    const btnMerge = $<HTMLButtonElement>("#conflict-merge")!;
    const btnReload = $<HTMLButtonElement>("#conflict-reload")!;
    const btnOverwrite = $<HTMLButtonElement>("#conflict-overwrite")!;

    msg.textContent =
      `O arquivo mapas/${localMap.id}/mapa.json foi alterado externamente ` +
      `(ex.: pelo Blue via Google Drive) desde a última leitura.\n\n` +
      `Sua versão: ${localMap.nodes.length} nós · ${localMap.edges.length} ligações\n` +
      `Versão no disco: ${diskMap.nodes.length} nós · ${diskMap.edges.length} ligações ` +
      `(atualizado em ${formatShortDate(diskMap.updatedAt)})`;

    overlay.classList.remove("hidden");
    overlay.setAttribute("aria-hidden", "false");

    const done = (choice: "merge" | "reload" | "overwrite") => {
      overlay.classList.add("hidden");
      overlay.setAttribute("aria-hidden", "true");
      btnMerge.onclick = null;
      btnReload.onclick = null;
      btnOverwrite.onclick = null;
      resolve(choice);
    };

    btnMerge.onclick = () => done("merge");
    btnReload.onclick = () => done("reload");
    btnOverwrite.onclick = () => done("overwrite");
  });
}

function applySavedToState(res: SaveMapResult): MapFile {
  const updated: MapFile = { ...res.map, diskMtimeMs: res.diskMtimeMs };
  const idx = state.maps.findIndex((m) => m.id === updated.id);
  if (idx >= 0) state.maps[idx] = updated;
  return updated;
}

/**
 * Saves a map checking disk mtime first. If modified externally (e.g. by Blue via Google Drive),
 * refuses to overwrite and prompts the user to merge, reload from disk, or overwrite.
 */
export async function saveMapWithConflictCheck(
  map: MapFile,
  onReloadOrMerge?: () => void
): Promise<MapFile | null> {
  const res = await api.saveMap(map, map.diskMtimeMs ?? null, false);
  if (res.status === "saved") {
    return applySavedToState(res);
  }

  if (conflictOpen || !res.diskMap) {
    return null;
  }

  conflictOpen = true;
  try {
    const choice = await promptConflictResolution(map, res.diskMap);
    if (choice === "reload") {
      const reloaded: MapFile = { ...res.diskMap, diskMtimeMs: res.diskMtimeMs };
      const idx = state.maps.findIndex((m) => m.id === reloaded.id);
      if (idx >= 0) state.maps[idx] = reloaded;
      toast("Mapa recarregado do disco");
      onReloadOrMerge?.();
      return reloaded;
    }
    if (choice === "merge") {
      const mergedRes = await api.mergeAndSaveMap(map, res.diskMap);
      const saved = applySavedToState(mergedRes);
      toast("Alterações mescladas e salvas");
      onReloadOrMerge?.();
      return saved;
    }
    const forced = await api.saveMap(map, res.diskMtimeMs, true);
    const saved = applySavedToState(forced);
    toast("Sua versão foi salva no disco");
    return saved;
  } finally {
    conflictOpen = false;
  }
}
