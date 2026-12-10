import { invoke } from "@tauri-apps/api/core";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import type {
  AppConfig,
  ExecucaoFile,
  InboxItem,
  MapFile,
  NodePageData,
  ProposalSummary,
  SaveMapResult,
  SearchResult,
  WeeklyReviewPayload,
  WorkspaceStatus,
} from "./types";

export const api = {
  getConfig: () => invoke<AppConfig>("get_config"),
  updateConfig: (config: AppConfig) => invoke<AppConfig>("update_config", { config }),
  getWorkspaceStatus: () => invoke<WorkspaceStatus>("get_workspace_status"),
  setWorkspaceDir: (path: string) => invoke<WorkspaceStatus>("set_workspace_dir", { path }),

  pickFolder: async (defaultPath?: string | null): Promise<string | null> => {
    const selected = await openDialog({
      directory: true,
      multiple: false,
      title: "Escolha a pasta do MindFlux (ex.: G:\\Meu Drive\\MindFlux)",
      defaultPath: defaultPath ?? undefined,
    });
    return typeof selected === "string" ? selected : null;
  },

  saveFileDialog: (
    defaultName: string,
    extName: string,
    extensions: string[]
  ): Promise<string | null> =>
    invoke<string | null>("pick_export_path", {
      defaultName,
      extName,
      extensions,
    }),

  listMaps: () => invoke<MapFile[]>("list_maps"),
  loadMap: (slug: string) => invoke<MapFile>("load_map", { slug }),
  saveMap: (map: MapFile, expectedMtimeMs?: number | null, force = false) =>
    invoke<SaveMapResult>("save_map", {
      map,
      expectedMtimeMs: expectedMtimeMs ?? map.diskMtimeMs ?? null,
      force,
    }),
  mergeAndSaveMap: (localMap: MapFile, diskMap: MapFile) =>
    invoke<SaveMapResult>("merge_and_save_map", { localMap, diskMap }),
  createMap: (title: string) => invoke<MapFile>("create_map", { title }),
  openOrCreateVidaMap: () => invoke<MapFile>("open_or_create_vida_map"),
  duplicateMap: (slug: string) => invoke<MapFile>("duplicate_map", { slug }),
  renameMap: (slug: string, newTitle: string) =>
    invoke<MapFile>("rename_map", { slug, newTitle }),
  deleteMap: (slug: string) => invoke<void>("delete_map", { slug }),

  saveNodeImage: (mapSlug: string, nodeId: string, dataUrl: string) =>
    invoke<string>("save_node_image", { mapSlug, nodeId, dataUrl }),
  readNodeImage: (mapSlug: string, relPath: string) =>
    invoke<string>("read_node_image", { mapSlug, relPath }),

  loadNodePage: (mapSlug: string, nodeId: string) =>
    invoke<NodePageData>("load_node_page", { mapSlug, nodeId }),
  saveNodePage: (mapSlug: string, nodeId: string, body: string) =>
    invoke<NodePageData>("save_node_page", { mapSlug, nodeId, body }),

  importJson: (rawJson: string) => invoke<MapFile[]>("import_json", { rawJson }),
  exportPortableJson: (mapSlug: string) =>
    invoke<string>("export_portable_json", { mapSlug }),
  exportMapMarkdown: (mapSlug: string) =>
    invoke<string>("export_map_markdown", { mapSlug }),
  exportIcs: () => invoke<string>("export_ics"),
  writeExportFile: (path: string, content: string) =>
    invoke<void>("write_export_file", { path, content }),

  getExecutionSummary: () => invoke<ExecucaoFile>("get_execution_summary"),
  globalSearch: (query: string) => invoke<SearchResult[]>("global_search", { query }),

  readInbox: () => invoke<InboxItem[]>("read_inbox"),
  appendInbox: (text: string) => invoke<InboxItem[]>("append_inbox", { text }),
  removeInboxLine: (lineIndex: number) =>
    invoke<InboxItem[]>("remove_inbox_line", { lineIndex }),

  listProposals: () => invoke<ProposalSummary[]>("list_proposals"),
  acceptProposalAsNew: (slug: string) =>
    invoke<MapFile>("accept_proposal_as_new", { slug }),
  mergeProposalIntoMap: (slug: string, targetMapSlug: string) =>
    invoke<MapFile>("merge_proposal_into_map", { slug, targetMapSlug }),
  discardProposal: (slug: string) => invoke<void>("discard_proposal", { slug }),

  saveWeeklyReview: (payload: WeeklyReviewPayload) =>
    invoke<string>("save_weekly_review", { payload }),
};
