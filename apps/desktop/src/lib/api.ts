import { convertFileSrc, invoke, isTauri } from "@tauri-apps/api/core";

export type DocumentBlock = {
  id: string;
  kind: string;
  section: string;
  group?: string;
  text: string;
};

export type Job = {
  id: string;
  title: string | null;
  company: string | null;
  mode: string;
};

export type IncludedEvidence = {
  entities: string[];
  bullets: string[];
  skills: string[];
};

export type ResumeSelection = {
  id: string;
  job_id: string;
  label: string | null;
  page_target?: number;
  included: IncludedEvidence;
  presentation: {
    hidden: string[];
    text: Record<string, string>;
    density?: Density;
    file_kind?: ResumeFileKind;
    bullet_order?: string[];
    entity_order?: string[];
    section_order?: string[];
    fields?: Record<string, string>;
  };
  /** Skill ids confirmed for this build; absent for general builds. */
  confirmed_skills?: string[];
  /** `ScoreResult` captured at pack time; `warnings` notes e.g. a lexical-only fallback. */
  score_snapshot?: {
    fit_summary?: string;
    warnings?: string[];
    required_skills?: string[];
    matched_terms?: string[];
    missing_critical_terms?: string[];
  } | null;
  created_at: string;
  updated_at: string;
};

export type EntityLink = {
  from_id: string;
  to_id: string;
  rel: string;
};

export type OmittedSkill = {
  id: string;
  name: string;
  heading: string;
  reason: string;
};

export type ValidationIssue = {
  code: string;
  message: string;
  target?: string;
};

export type ValidateResult = {
  ok: boolean;
  selection_id: string;
  enforced: boolean;
  errors: ValidationIssue[];
  warnings: ValidationIssue[];
  skill_heading_counts?: Record<string, number>;
};

export type LinkCheckItem = {
  target: string;
  field: string;
  url: string;
  status: "reachable" | "broken" | "inconclusive";
  http_status?: number;
  detail?: string;
};

export type LinkCheckReport = {
  ok: boolean;
  checked: number;
  broken: number;
  inconclusive: number;
  items: LinkCheckItem[];
};

export type LibraryRevision = {
  id: number;
  action: string;
  target_kind: string;
  target_id: string;
  field?: string | null;
  old_value?: string | null;
  new_value?: string | null;
  source: string;
  created_at: string;
};

export type MatchPriority = "required" | "preferred" | "context";

export type MatchItem = {
  skill_id: string;
  name: string;
  /** Text found in the job description. */
  term: string;
  priority: MatchPriority;
  reason: string;
};

/** `match` result: the proposal both Desktop and CLI confirm before `pack`. */
export type MatchProposal = {
  job_id: string;
  mode: "job" | "general";
  /** Accepted by the matcher; Accept all confirms exactly these. */
  matched: MatchItem[];
  /** Spelled in the job description but rejected by the skill's flags; confirm to count. */
  unresolved: MatchItem[];
  /** Job terms no library skill claims (candidates to add as skills). */
  unmatched_jd_terms: string[];
};

export type SkillSummary = { id: string; name: string; exclude?: boolean };

export type EvidencePatch = {
  include: IncludedEvidence;
  exclude: string[];
  unhide: string[];
};

export type PaperSize = "us-letter" | "a4";
export type Density = "compact" | "standard" | "spacious";
export type FontPreset = "sans" | "serif";
export type ResumeFileKind = "pdf" | "docx";
export const FILE_KIND_LABELS = { pdf: "PDF", docx: "Word (.docx)" } as const;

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
    show_gpa: boolean;
    min_skills: number;
    max_skills?: number | null;
  };
  scoring: {
    aliases: Record<string, string>;
    common_missing_terms: string[];
    stop_terms: string[];
    embedding_model: string;
    embedding_checksum?: string | null;
    embed_weight_pct: number;
    sparse_blend_pct: number;
    semantic_only_floor_pct: number;
    semantic_only_ceiling_pct: number;
    sparse_fade_pcts: [number, number, number];
    /** Minimum direct skill-name passage weight to keep tailored ranking (0..=40, 0 = off). */
    lexical_fit_threshold: number;
  };
  rules: {
    require_evidence: boolean;
    max_skills_per_heading: number | null;
    detect_duplicate_skills: boolean;
    duplicate_skill_groups?: string[][];
    min_course_number: number | null;
    max_umbrella_skills: number;
    umbrella_clouds: string[];
    enforce_rules: boolean;
  };
};

export type LibraryInfo = {
  db_path: string;
  settings: LibrarySettings;
  /** Non-fatal problems from migrating this library on open (e.g. skipped skill-id renames). */
  migration_warnings: string[];
};

export type RenderResult = {
  render_id: string;
  pdf_path: string;
  page_count: number;
  overflow_pages?: number;
  fill_ratio?: number | null;
  trimmed?: string[];
  pdf_bytes: number;
  document_map: DocumentBlock[];
  document_map_path: string;
  svg?: string;
};

type PdfSaveResult = {
  page_count: number;
  overflow_pages: number;
  trimmed: string[];
};

export type DocxPreview = {
  paragraphs: {
    kind: "title" | "contact" | "heading" | "entry" | "detail" | "bullet" | "body";
    runs: { text: string; block_id?: string; href?: string }[];
  }[];
  document_map: DocumentBlock[];
  page_target: number;
  density: Density;
  font_preset: FontPreset;
  accent_color: string;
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
  return api<{ path: string }>("library.export", { path, include_jobs: includeJobs });
}

export async function exportLibraryJson(path: string): Promise<void> {
  if (!path.toLowerCase().endsWith(".json")) {
    throw "Choose a filename ending in .json.";
  }
  await api("site.export", { out: path, include_excluded: false });
}

export async function importLibraryZip(
  path: string,
  mode: "merge" | "replace",
  includeSettings?: boolean,
): Promise<{ upserted: number }> {
  return api<{ upserted: number }>("library.import", {
    path,
    mode,
    include_settings: includeSettings ?? null,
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

export type EmbedderInfo = {
  model_id: string;
  checksum: string;
  cache_dir: string;
  /** All files for the selected model are present. */
  cached: boolean;
  /** A SHA-256 pin applies to this model. */
  pinned?: boolean;
  ready: boolean;
  saved_enabled: boolean;
  enabled: boolean;
  override_reason: string | null;
  model_bytes: number;
  can_delete: boolean;
  error?: string;
};

export const EMBEDDING_MODELS = ["all-MiniLM-L6-v2-q", "all-MiniLM-L6-v2", "all-MiniLM-L12-v2"] as const;

/** Explicitly prepare the saved model, downloading missing files if needed. */
export async function embedPreflight(): Promise<EmbedderInfo> {
  return api<EmbedderInfo>("embed.preflight");
}

export function embedEnable(): Promise<EmbedderInfo> {
  return api<EmbedderInfo>("embed.enable");
}

export function embedDisable(): Promise<EmbedderInfo> {
  return api<EmbedderInfo>("embed.disable");
}

export function embedDelete(): Promise<EmbedderInfo> {
  return api<EmbedderInfo>("embed.delete");
}

/** Report cache / pin / ready state only; never downloads or loads the model. */
export async function embedStatus(): Promise<EmbedderInfo> {
  return api<EmbedderInfo>("embed.status");
}

export async function upsertJob(job: Job & { jd_text: string }): Promise<{ id: string }> {
  return api<{ id: string }>("job.upsert", { job });
}

export async function matchJob(jobId: string): Promise<MatchProposal> {
  return api<MatchProposal>("match", { job_id: jobId });
}

export async function buildResume(options: {
  job: Job & { jd_text: string };
  pageTarget: number;
  density: Density;
  label: string | null;
  fileKind: ResumeFileKind;
  enforceRules?: boolean | null;
  /** Accept all matched skills (same as CLI `pack --accept-matches`). */
  acceptMatches?: boolean | null;
  /** Exact confirmed skill ids (same as CLI `pack --skills`). Tailored builds need this or `acceptMatches`. */
  confirmedSkills?: string[] | null;
}): Promise<{ selection_id: string; warnings: string[]; omitted_required_skills?: OmittedSkill[] }> {
  try {
    const res = await api<{
      selection_id: string;
      warnings?: string[];
      omitted_required_skills?: OmittedSkill[];
    }>("pack", {
      job: options.job,
      page_target: options.pageTarget,
      density: options.density,
      label: options.label,
      file_kind: options.fileKind,
      enforce_rules: options.enforceRules ?? null,
      accept_matches: options.acceptMatches ?? false,
      confirmed_skills: options.confirmedSkills ?? null,
      strict_page_target: true,
    });
    return {
      selection_id: res.selection_id,
      warnings: res.warnings ?? [],
      omitted_required_skills: res.omitted_required_skills,
    };
  } catch (e) {
    throw String(e).replace(/^invalid params:\s*/i, "");
  }
}

const BUILD_WARNINGS_KEY = "ablebase:build-warnings:";
const BUILD_OMITTED_KEY = "ablebase:build-omitted:";

/** Hand pack warnings from the build page to the resume page it navigates to. */
export function stashBuildWarnings(selectionId: string, warnings: string[]): void {
  if (warnings.length) sessionStorage.setItem(BUILD_WARNINGS_KEY + selectionId, JSON.stringify(warnings));
}

export function takeBuildWarnings(selectionId: string): string[] {
  const key = BUILD_WARNINGS_KEY + selectionId;
  const raw = sessionStorage.getItem(key);
  sessionStorage.removeItem(key);
  try {
    const parsed: unknown = raw ? JSON.parse(raw) : [];
    return Array.isArray(parsed) ? parsed.map(String) : [];
  } catch {
    return [];
  }
}

/**
 * Remember the build's omitted required skills for this selection. Kept in localStorage so the
 * list survives page reloads and reopening the resume; the next build of the same selection
 * replaces it (an empty list clears it).
 */
export function stashOmittedSkills(selectionId: string, omitted: OmittedSkill[]): void {
  const key = BUILD_OMITTED_KEY + selectionId;
  if (omitted.length) localStorage.setItem(key, JSON.stringify(omitted));
  else localStorage.removeItem(key);
}

/** Read (without clearing) the omitted required skills from this selection's last build. */
export function readOmittedSkills(selectionId: string): OmittedSkill[] {
  const raw = localStorage.getItem(BUILD_OMITTED_KEY + selectionId);
  try {
    const parsed: unknown = raw ? JSON.parse(raw) : [];
    return Array.isArray(parsed) ? (parsed as OmittedSkill[]) : [];
  } catch {
    return [];
  }
}

export type RepairReport = {
  renames: { from: string; to: string }[];
  /** Problems that still need a manual fix; also the library's new `migration_warnings`. */
  warnings: string[];
  /** Settings rewrites made by repair (e.g. the retired category_map.devops). */
  settings_changes?: string[];
  backup_path?: string | null;
};

/** Re-run skill-id migration (`library.repair`) after fixing collisions. */
export async function repairLibrary(): Promise<RepairReport> {
  return api<RepairReport>("library.repair");
}

export async function renderSelection(selectionId: string): Promise<RenderResult> {
  return tauriInvoke("render_selection", { selectionId });
}

export async function previewDocx(selectionId: string): Promise<DocxPreview> {
  return tauriInvoke("preview_docx", { selectionId });
}

export async function saveResume(selectionId: string, path: string, fileKind: ResumeFileKind): Promise<PdfSaveResult | null> {
  return tauriInvoke("save_resume", { selectionId, path, fileKind });
}

export function pdfAssetUrl(pdfPath: string): string {
  requireTauri();
  return convertFileSrc(pdfPath);
}

/** Encode selection ids that contain `/` for use in a single path segment. */
export function encodeSelectionId(id: string): string {
  return encodeURIComponent(id);
}

export function resumeTitle(selection: ResumeSelection, job: Job | undefined): string {
  const jobTitle = [job?.company?.trim(), job?.title?.trim()].filter(Boolean).join(" · ");
  if (selection.label?.trim()) return selection.label.trim();
  if (jobTitle) return jobTitle;
  if (job?.mode === "general") return "General resume";
  const created = new Date(selection.created_at || selection.updated_at);
  return Number.isNaN(created.getTime())
    ? "Untitled resume"
    : `Resume · ${created.toLocaleDateString(undefined, { dateStyle: "medium" })}`;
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

export type FormField = {
  name: string;
  label: string;
  detail?: boolean;
  multiline?: boolean;
};

export type KindDescriptor = {
  kind: string;
  label: string;
  id_prefix: string;
  has_bullets: boolean;
  fields: FormField[];
};

export type EvidenceCatalog = {
  selection_id: string;
  included_ids: string[];
  sections: Array<{
    title: string;
    kind: string;
    groups: Array<{
      id: string;
      title: string;
      choice?: {
        id: string;
        text: string;
        kind: keyof IncludedEvidence;
        parent_id?: string;
      };
      bullets: Array<{
        id: string;
        text: string;
        kind: "bullets";
        parent_id?: string;
      }>;
    }>;
  }>;
};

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
