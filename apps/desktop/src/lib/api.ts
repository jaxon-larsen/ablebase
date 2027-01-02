import { invoke } from "@tauri-apps/api/core";

export type Params = Record<string, unknown>;
export type Fields = Record<string, string>;
export type Conversion = {
  status: string;
  destination: string;
  preview_id: string;
  drafts: number;
  postings: number;
  presets: number;
  revisions: number;
  entries: number;
  bullets: number;
  links: number;
  aliases: Record<
    "transferred" | "duplicates" | "conflicts" | "unmatched",
    unknown[]
  >;
  warning?: string;
  ABLEBASE_DB?: string;
};
export type Info = { db_path: string; schema_version: string };
export type Summary = { resume_id: string; label: string; revision: number };
export type SavedResume = Summary & { created_at: string; updated_at: string };
export type Placement = {
  id: string;
  kind: string;
  fields: Fields;
  links: Fields;
  source_id: string | null;
  manual?: boolean;
  variant_id?: string | null;
  children: Placement[];
  hidden: boolean;
};
export type Section = {
  id: string;
  title: string;
  sources: string[];
  tags: string[];
  exclude_tags: string[];
  hidden: boolean;
  manual_only: boolean;
  order: string;
  max_entries: number | null;
  max_bullets: number | null;
  per_entry: number | null;
  linked_only: boolean;
  skill_target: number | null;
  max_skills_per_heading: number | null;
  min_course_number: number | null;
  placements: Placement[];
};
export type Style = {
  name: string;
  paper_size: "us-letter" | "a4";
  show_gpa: boolean;
  show_project_type: boolean;
  serif: boolean;
  centered: boolean;
  uppercase: boolean;
  rule: boolean;
  color: string;
  size: number;
  name_size: number;
  margin: number;
  gap: number;
  leading: number;
  indent: number;
  marker: string;
};
export type Template = {
  template_id: string;
  name: string;
  built_in: boolean;
  revision: number;
  page_target: number;
  style: Style;
  sections: Section[];
};
export type Issue = {
  source_name?: string;
  id: string;
  code: string;
  field: string;
  placement_id: string | null;
  source_id: string | null;
  draft: unknown;
  library: unknown;
  allowed_actions: string[];
};
export type Review = {
  revision: number;
  warnings: Issue[];
  differences: Issue[];
  page_count: number;
};
export type Preview = Summary &
  Review & {
    preview_id?: string;
    fit?: { status: "already_fits" | "fitted" | "overflow"; before: number };
    can_undo?: boolean;
    can_redo?: boolean;
    svg: string | null;
    document_map: { id: string; text: string }[];
    edit_regions: {
      id: string;
      x: number;
      y: number;
      width: number;
      height: number;
    }[][];
    document: {
      profile: Fields;
      profile_links: Fields;
      hidden_contact?: string[];
      presentation?: number;
      strict_fit?: boolean;
      contact_baseline?: { fields: Fields; links: Fields } | null;
      posting: string | null;
      confirmed_skills: string[] | null;
      sections: Section[];
      style: Style;
      page_target: number;
    };
  };
export type Candidate = {
  source_id: string;
  title?: string;
  subtitle?: string;
  parent_id?: string;
  text?: string;
  kind: string;
  eligible: boolean;
  reason?: string;
  confirmed?: boolean;
  confirmation_reason?: string | null;
  variants?: Record<string, string>;
  section_ids: string[];
};
export type Assembly = Preview & {
  preview_id: string;
  basis_id: string;
  overflow_pages: number;
  suggestions: Section[];
  candidates: Candidate[];
  report: { warnings: string[]; trimmed: string[]; low_fit_fallback?: boolean };
};
export type Receipt = Pick<Summary, "resume_id" | "revision"> & {
  receipt_id: string;
  path: string;
  format: string;
  sha256: string;
};
export type Bullet = {
  id: string;
  text: string;
  exclude: boolean;
  exclude_from_portfolio?: boolean;
};
export type Destination = "library" | "resume" | "portfolio" | "both";
export type LibraryField = {
  label: string;
  value?: string;
  role?: string;
  hidden?: boolean;
  id?: string;
  content?: string;
  kind?: "link" | "text";
  destination?: Destination;
  origin?: string;
};
export type Entry = {
  id: string;
  preset: string;
  data: Params;
  fields: LibraryField[];
  description: string | null;
  bullets: Bullet[];
};
export type Descriptor = {
  kind: string;
  label: string;
  has_bullets: boolean;
  fields: {
    label: string;
    name: string;
    multiline?: boolean;
    detail?: boolean;
    printable?: boolean;
    shareable?: boolean;
  }[];
};
export type Link = { from_id: string; to_id: string; rel: string };
export type Library = { kinds: Descriptor[]; entries: Entry[]; links: Link[] };
export type Proposal = {
  skill_id: string;
  name: string;
  term: string;
  reason: string;
  priority: string;
};
export type MatchReview = {
  matched: Proposal[];
  unresolved: Proposal[];
  unmatched_jd_terms: string[];
  skills: Record<
    string,
    {
      name: string;
      aliases: string[];
      category: string | null;
      linked: boolean;
      possible_duplicates: string[];
      general_score: number;
    }
  >;
};
type Model = {
  enabled: boolean;
  saved_enabled: boolean;
  ready: boolean;
  cached: boolean;
  can_delete: boolean;
  override_reason: string | null;
  cache_dir: string;
};
export type Source = {
  entry_id: string;
  kind: string;
  data: Params;
  fields?: LibraryField[];
  bullets?: Bullet[];
  links?: Link[];
  variants?: Fields;
};
export type RecoverySummary = {
  entries: number;
  resumes: { id: string; label: string; revision: number }[];
  templates: number;
  receipts: number;
};
export type RevertDiff = {
  field: string;
  current: unknown;
  target: unknown;
  conflict: boolean;
  privacy: boolean;
};
export type RevertPreview = {
  preview_id: string;
  id: number;
  action: string;
  target_kind: string;
  target_id: string;
  legacy_full_snapshot: boolean;
  has_conflicts: boolean;
  diffs: RevertDiff[];
  applied: boolean;
  backup?: string | null;
};
export type LinkDestination = {
  key: string;
  label: string;
  destination: "resume" | "both";
  existing: boolean;
  storage: "fields" | "legacy";
};
type PublicFields = { label: string; value: string }[];
export type PortfolioEntity = {
  id: string;
  collection: string;
  name: string;
  notes?: string;
  bullets?: string[];
  fields?: PublicFields;
  web: Record<string, string>;
  backlinks: { id: string; name: string }[];
};
export type PortfolioPreview = {
  preview_id: string;
  custom_count: number;
  omitted_bullets: number;
  portfolio: {
    profile: {
      full_name: string;
      headline?: string;
      summary?: string;
      location?: string;
      email?: string;
      links: Record<string, unknown>;
      fields?: PublicFields;
    } | null;
    collections: Record<string, { title: string; order: number }>;
    entities: Record<string, PortfolioEntity>;
  };
  preview: true;
  entity_count: number;
  has_profile: boolean;
  excluded_count: number;
  entries: { id: string; kind: string; name: string; excluded: boolean }[];
};
type Replies = {
  "entry.list": Library;
  "entry.get": Source;
  "entry.create": {
    entry_id: string;
    skill_ids: string[];
    bullet_ids?: string[];
  };
  "entry.update": {
    entry_id: string;
    skill_ids: string[];
    bullet_ids?: string[];
  };
  "entry.delete": { deleted: string };
  "entry.link": Link;
  "entry.unlink": Link;
  "resume.create": Summary;
  "resume.assemble": Assembly | (Summary & { report: Assembly["report"] });
  "resume.build": Summary & { report: { warnings: string[] } };
  "resume.list": { resumes: SavedResume[] };
  "resume.get": Summary & Pick<Preview, "document">;
  "resume.preview": Preview;
  "resume.review": Review;
  "resume.acknowledge": Summary;
  "resume.match": MatchReview;
  "resume.edit": Summary & Partial<Preview>;
  "resume.duplicate": Summary;
  "resume.delete": { deleted: string };
  "resume.undo": Summary;
  "resume.redo": Summary;
  "resume.evidence": { candidates: Candidate[]; selected_ids: string[] };
  "resume.save_evidence": {
    preview_id: string;
    source_id?: string;
    variant_id?: string;
    revision: number;
    applied: boolean;
    patch: Fields;
    shared_links: Fields;
    link_destinations?: LinkDestination[];
    before: Source | null;
    parent?: Source | null;
    children?: { placement_id: string; text: string }[];
    created_children?: { placement_id: string; source_id: string }[];
    skill_changes?: { name: string; reuse: boolean; skill_id?: string }[];
    skill_ids?: string[];
    reuse?: string;
    skills: { name: string }[];
  };
  "resume.export": Receipt & Review;
  "resume.exports": { exports: Receipt[] };
  "template.preview": {
    svg: string | null;
    document_map: Preview["document_map"];
  };
  "template.list": { templates: Template[] };
  "template.sections": { sections: Section[] };
  "template.save": Template;
  "template.delete": { deleted: string };
  "library.settings": { default_template_id: string };
  "library.info": Info & { requires_upgrade: boolean; converted_to?: string };
  "library.upgrade": Conversion;
  "library.restore": {
    preview_id: string;
    format_version: number;
    entries: number;
    bullets: number;
    resumes: number;
    backup?: string;
    skipped: { drafts: number; postings: number; presets: number };
  };
  "library.backup": { path: string };
  "portfolio.export":
    | PortfolioPreview
    | { path: string; preview?: false; entity_count: number; has_profile: boolean };
  "library.revisions": {
    items: {
      id: number;
      action: string;
      can_revert: boolean;
      source: string;
      target_kind: string;
      target_id: string;
      created_at: string;
    }[];
  };
  "library.revert": RevertPreview;
} & Record<
  "resume.refit" | "resume.refill",
  Preview & {
    preview_id: string;
    added: string[];
    removed: string[];
    fit_warnings: string[];
  }
> &
  Record<
    | "embed.status"
    | "embed.enable"
    | "embed.disable"
    | "embed.preflight"
    | "embed.delete",
    Model
  >;

type Response<T> =
  | { ok: true; result: T }
  | { ok: false; error: { message: string; code: string } };
export class ApiError extends Error {
  constructor(
    readonly code: string,
    message: string,
  ) {
    super(message);
  }
}
function unwrap<T>(reply: Response<T>) {
  if (!reply.ok) throw new ApiError(reply.error.code, reply.error.message);
  return reply.result;
}
let path: string | undefined;
export async function openDb(target?: string, create = false, includeEntries = true) {
  const info = unwrap(
    await invoke<Response<Info & { library?: Library }>>("open_db", {
      path: target,
      create,
      includeEntries,
    }),
  );
  path = info.db_path;
  return info;
}
export async function api<C extends keyof Replies>(
  command: C,
  params: Params = {},
): Promise<Replies[C]> {
  return atPath(path, command, params);
}
export async function atPath<C extends keyof Replies>(
  path: string | undefined,
  command: C,
  params: Params = {},
): Promise<Replies[C]> {
  const request = { schema_version: 3, command, params };
  const reply = await invoke<Response<Replies[C]>>("api", { request, path });
  return unwrap(reply);
}
export const split = (s: string) =>
  s
    .split(",")
    .map((x) => x.trim())
    .filter(Boolean);
export const primary = (entry: Entry) =>
  String(
    entry.data.title ||
      entry.data.name ||
      entry.data.full_name ||
      entry.data.institution ||
      entry.id,
  );
export const resumeUrl = (id: string) => "/resume/" + encodeURIComponent(id);

export const openWordExport = (receiptId: string) =>
  invoke<void>("open_word_export", { receiptId });
