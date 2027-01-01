import { createContext } from "svelte";
import { primary, type Entry, type Library } from "./api";

export const batchSize = 32;
// Session state only. Each database has its own view. Never stash evidence or forms.
export class LibraryView {
  resumes = $state({
    query: "",
    sort: "recent",
    scroll: 0,
    selected: "",
  });
  query = $state("");
  type = $state("");
  tag = $state("");
  scope = $state("");
  sort = $state("type");
  folded = $state<string[]>([]);
  limit = $state(batchSize);
  scroll = 0;
  selected = "";
  clear() {
    this.query = this.type = this.tag = this.scope = "";
    this.folded = [];
    this.limit = batchSize;
  }
}
export const [getView, provideView] = createContext<() => LibraryView>();
export const [getInitialLibrary, provideInitialLibrary] =
  createContext<() => Library | undefined>();

const text = (v: unknown) => (typeof v === "string" ? v : "");
const strings = (v: unknown): string[] =>
  Array.isArray(v) ? v.filter((s) => typeof s === "string") : [];
const months = [
  "Jan",
  "Feb",
  "Mar",
  "Apr",
  "May",
  "Jun",
  "Jul",
  "Aug",
  "Sep",
  "Oct",
  "Nov",
  "Dec",
];
function dateLabel(value: string) {
  if (/^present$/i.test(value)) return "Present";
  const match = /^(\d{4})-(0[1-9]|1[012])$/.exec(value);
  return match ? months[Number(match[2]) - 1] + " " + match[1] : value;
}

function dateOrder(value: string) {
  if (/^present$/i.test(value)) return Infinity;
  const match = /\b(\d{4})(?:-(\d{2}))?\b/.exec(value);
  if (!match) return 0;
  const month =
    months.findIndex((name) =>
      value.toLowerCase().includes(name.toLowerCase()),
    ) + 1;
  return Number(match[1]) * 100 + (Number(match[2]) || month);
}

function record(entry: Entry, linked: Entry[], label: string, canAdd: boolean) {
  const d = entry.data;
  const date =
    [d.date, d.graduation, d.semester, d.started].map(text).find(Boolean) || "";
  const dates =
    entry.preset === "experience"
      ? [text(d.start_date), text(d.end_date)].filter(Boolean)
      : [date];
  const title = primary(entry);
  const subtitle = [
    d.organization,
    d.degree,
    d.institution,
    d.issuer,
    d.venue,
    d.headline,
    d.code,
    d.category,
    d.project_type,
    d.location,
    d.email,
  ]
    .map(text)
    .filter((t) => t && t !== title)
    .join(" · ");
  const period = dates.map(dateLabel).join(" – ");
  const tags = strings(d.tags);
  const terms = [...strings(d.aliases), ...strings(d.keywords)];
  const summary = text(d.summary);
  const connections = linked.map(primary);
  const visible = [
    title,
    subtitle,
    label,
    period,
    summary,
    ...tags,
    ...entry.bullets.map((b) => b.text),
  ]
    .join(" ")
    .toLowerCase();
  const searchable = [visible, ...connections, ...terms]
    .join(" ")
    .toLowerCase();
  const flags = [d, ...entry.bullets];
  return {
    entry,
    title,
    subtitle,
    period,
    summary,
    tags,
    terms,
    linked,
    visible,
    searchable,
    label,
    canAdd,
    date: dateOrder(dates.at(-1) ?? ""),
    preference: Number(d.sort_hint) || 0,
    generation: flags.some((f) => f.exclude),
    portfolio: flags.some((f) => f.exclude_from_portfolio ?? f.exclude),
    unlinked: !linked.length,
  };
}
export type LibraryRow = ReturnType<typeof record>;

export function indexLibrary(library: Library) {
  const all = new Map(library.entries.map((e) => [e.id, e]));
  const adjacent = new Map<string, Set<Entry>>();
  function add(id: string, other: string) {
    const neighbor = all.get(other);
    if (!neighbor) return;
    if (!adjacent.has(id)) adjacent.set(id, new Set());
    adjacent.get(id)?.add(neighbor);
  }
  for (const l of library.links) {
    add(l.from_id, l.to_id);
    add(l.to_id, l.from_id);
  }
  const kinds = new Map(library.kinds.map((k) => [k.kind, k.label]));
  const tags = new Set<string>();
  const canAdd = new Map(library.kinds.map((k) => [k.kind, k.has_bullets]));
  const rows = library.entries.map((e) => {
    if (!kinds.has(e.preset)) kinds.set(e.preset, e.preset);
    const row = record(
      e,
      Array.from(adjacent.get(e.id) ?? []),
      kinds.get(e.preset) ?? e.preset,
      canAdd.get(e.preset) ?? true,
    );
    for (const tag of row.tags) tags.add(tag);
    return row;
  });
  const used = new Set(rows.map((row) => row.entry.preset));
  return {
    rows,
    kinds: [...kinds].filter(([k]) => used.has(k)),
    tags: [...tags].sort(),
  };
}

export function browseLibrary(
  index: ReturnType<typeof indexLibrary>,
  view: LibraryView,
) {
  const terms = searchTerms(view.query);
  const pool = index.rows.filter(
    (row) =>
      (!view.tag || row.tags.includes(view.tag)) &&
      (view.scope !== "generation" || row.generation) &&
      (view.scope !== "portfolio" || row.portfolio) &&
      (view.scope !== "unlinked" || row.unlinked) &&
      terms.every((t) => row.searchable.includes(t)),
  );
  const buckets = new Map<string, LibraryRow[]>();
  for (const row of pool) {
    const k = row.entry.preset;
    if (!buckets.has(k)) buckets.set(k, []);
    buckets.get(k)?.push(row);
  }
  const kinds = index.kinds.map(([key, label]) => ({
    key,
    label,
    count: buckets.get(key)?.length ?? 0,
  }));
  const selected = view.type ? (buckets.get(view.type) ?? []) : pool;
  if (view.sort === "name")
    selected.sort((a, b) => a.title.localeCompare(b.title));
  if (view.sort === "date") selected.sort((a, b) => b.date - a.date);
  if (view.sort === "preference")
    selected.sort((a, b) => a.preference - b.preference);
  const groups =
    view.sort !== "type"
      ? [{ key: "", label: "", rows: selected }]
      : kinds
          .filter((k) => k.count && (!view.type || k.key === view.type))
          .map((k) => ({ ...k, rows: buckets.get(k.key) ?? [] }));
  return { terms, kinds, groups, total: pool.length, count: selected.length };
}

export const searchTerms = (query: string) =>
  query.trim().toLowerCase().split(/\s+/).filter(Boolean);
