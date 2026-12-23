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
export type Placement = {
  id: string;
  kind: string;
  fields: Fields;
  links: Fields;
  source_id: string | null;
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
      posting: string | null;
      sections: Section[];
      style: Style;
      page_target: number;
    };
  };
export type Candidate = {
  source_id: string;
  title?: string;
  text?: string;
  kind: string;
  eligible: boolean;
  reason?: string;
  variants?: Record<string, string>;
  section_ids: string[];
};
export type Receipt = Summary & {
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
export type Entry = {
  id: string;
  preset: string;
  data: Params;
  fields: { label: string; value: string; role?: string }[];
  description: string | null;
  bullets: Bullet[];
};
export type Descriptor = {
  kind: string;
  label: string;
  has_bullets: boolean;
  fields: { label: string; name: string; multiline?: boolean }[];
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
type Replies = {
  "entry.list": Library;
  "entry.create": { entry_id: string };
  "entry.update": { entry_id: string };
  "entry.delete": { deleted: string };
  "entry.link": Link;
  "entry.unlink": Link;
  "resume.create": Summary;
  "resume.build": Summary & { report: { warnings: string[] } };
  "resume.list": { resumes: Summary[] };
  "resume.preview": Preview;
  "resume.review": Review;
  "resume.acknowledge": Summary;
  "resume.match": MatchReview;
  "resume.edit": Summary;
  "resume.duplicate": Summary;
  "resume.delete": { deleted: string };
  "resume.undo": Summary;
  "resume.redo": Summary;
  "resume.evidence": { candidates: Candidate[]; selected_ids: string[] };
  "resume.save_evidence": {
    preview_id: string;
    source_id: string;
    revision: number;
    applied: boolean;
    patch: Fields;
    before: { data: Fields } | null;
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
  "portfolio.export": { path: string };
  "library.revisions": {
    items: {
      id: number;
      action: string;
      target_id: string;
      created_at: string;
    }[];
  };
  "library.revert": unknown;
} & Record<
  "resume.refit" | "resume.refill",
  Preview & { added: string[]; removed: string[]; fit_warnings: string[] }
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
function unwrap<T>(reply: Response<T>) {
  if (!reply.ok) throw new Error(reply.error.message);
  return reply.result;
}
let path: string | undefined;
export async function openDb(target?: string, create = false) {
  const info = unwrap(
    await invoke<Response<Info>>("open_db", { path: target, create }),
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
