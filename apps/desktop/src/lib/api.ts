import { convertFileSrc, invoke, isTauri } from "@tauri-apps/api/core";
import { openPath } from "@tauri-apps/plugin-opener";

export type DocumentBlock = {
  id: string;
  kind: string;
  section: string;
  text: string;
};

export type PaperSize = "us-letter" | "a4";
export type Density = "compact" | "standard" | "spacious";
export type FontPreset = "sans" | "serif";

export type LibrarySettings = {
  settings_version: number;
  pack: {
    page_target: number;
  };
  render: {
    template: string;
    paper_size: PaperSize;
    density: Density;
    font_preset: FontPreset;
    accent_color: string;
  };
  presentation: {
    section_order: string[];
    section_titles: Record<string, string>;
    skill_headings: string[];
    category_map: Record<string, string>;
    skill_heading_overrides: Record<string, string>;
    show_project_type: boolean;
  };
  scoring: {
    aliases: Record<string, string>;
    downrank_soft_roles: boolean;
    downranked_tags: string[];
    soft_markers: string[];
    technical_jd_markers: string[];
    common_missing_terms: string[];
    boost_rules: string[];
  };
};

export type LibraryInfo = {
  db_path: string;
  settings: LibrarySettings;
  layouts: string[];
  file_kinds: string[];
};

export type RenderResult = {
  render_id: string;
  pdf_path: string;
  page_count: number;
  pdf_bytes: number;
  document_map: DocumentBlock[];
  document_map_path: string;
  svg?: string;
};

function requireTauri(): void {
  if (!isTauri()) {
    throw new Error(
      "Ablebase desktop APIs only work inside the Tauri window. Run: npm run tauri dev (not npm run dev / a browser tab).",
    );
  }
}

async function tauriInvoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  requireTauri();
  return invoke<T>(cmd, args);
}

export async function libraryInfo(): Promise<LibraryInfo> {
  return tauriInvoke("library_info");
}

export async function openDb(path: string): Promise<{ db_path: string; ok: boolean }> {
  return tauriInvoke("open_db", { path });
}

export async function exportLibraryZip(
  path: string,
  includeJobs = false,
): Promise<{ path: string }> {
  return tauriInvoke("export_library_zip", { path, includeJobs });
}

export async function importLibraryZip(
  path: string,
  mode: "merge" | "replace",
  includeSettings?: boolean,
): Promise<{ upserted: number }> {
  return tauriInvoke("import_library_zip", {
    path,
    mode,
    includeSettings: includeSettings ?? null,
  });
}

export async function api<T = unknown>(
  command: string,
  params: Record<string, unknown> = {},
): Promise<T> {
  return tauriInvoke("api", { command, params });
}

export async function getSettings(): Promise<LibrarySettings> {
  return api<LibrarySettings>("settings.get");
}

export async function saveSettings(settings: LibrarySettings): Promise<LibrarySettings> {
  return api<LibrarySettings>("settings.set", { settings });
}

export async function applySettingsPreset(
  preset: "neutral" | "tech-starter",
): Promise<LibrarySettings> {
  return api<LibrarySettings>("settings.preset", { preset });
}

export async function packJob(
  jobId: string,
  pageTarget?: number,
): Promise<{ selection_id: string; used_units: number; budget_units: number }> {
  return tauriInvoke("pack_job", {
    jobId,
    pageTarget: pageTarget ?? null,
    selectionId: null,
  });
}

export async function renderSelection(selectionId: string): Promise<RenderResult> {
  return tauriInvoke("render_selection", { selectionId });
}

export async function resumeEditAndRender(args: {
  selectionId: string;
  target: string;
  scope: "once" | "library";
  text?: string;
  field?: string;
}): Promise<RenderResult & { edit: unknown }> {
  const payload: Record<string, unknown> = {
    selectionId: args.selectionId,
    target: args.target,
    scope: args.scope,
    text: args.text ?? null,
  };
  if (args.field) payload.field = args.field;
  return tauriInvoke("resume_edit_and_render", payload);
}

export function pdfAssetUrl(pdfPath: string): string {
  requireTauri();
  return convertFileSrc(pdfPath);
}

export async function openPdf(pdfPath: string): Promise<void> {
  requireTauri();
  await openPath(pdfPath);
}

/** Encode selection ids that contain `/` for use in a single path segment. */
export function encodeSelectionId(id: string): string {
  return encodeURIComponent(id);
}

export function decodeSelectionId(param: string): string {
  return decodeURIComponent(param);
}

export const ENTITY_KINDS = [
  "profile",
  "experience",
  "education",
  "project",
  "skill",
  "award",
  "certification",
  "class",
  "publication",
] as const;

export type EntityKind = (typeof ENTITY_KINDS)[number];

export function labelForKind(kind: string): string {
  switch (kind) {
    case "profile":
      return "Profile";
    case "experience":
      return "Experience";
    case "education":
      return "Education";
    case "project":
      return "Projects";
    case "skill":
      return "Skills";
    case "award":
      return "Awards";
    case "certification":
      return "Certifications";
    case "class":
      return "Classes";
    case "publication":
      return "Publications";
    default:
      return kind;
  }
}

export function entityTitle(kind: string, item: Record<string, unknown>): string {
  if (kind === "profile") return String(item.full_name ?? "Profile");
  if (kind === "experience") {
    return `${item.title ?? "Role"} · ${item.organization ?? ""}`.trim();
  }
  if (kind === "education") {
    return `${item.institution ?? "School"}${item.degree ? ` — ${item.degree}` : ""}`;
  }
  if (kind === "class") {
    return `${item.code ?? ""} — ${item.name ?? item.id ?? "Class"}`.trim();
  }
  if (kind === "publication") {
    return String(item.title ?? item.id ?? "Publication");
  }
  return String(item.name ?? item.id ?? "Item");
}
