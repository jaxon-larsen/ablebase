import {
  split,
  type Entry,
  type Fields,
  type Library,
  type LibraryField,
  type Destination,
  type Params,
  type Bullet,
} from "./api";

export type FieldRow = {
  original?: LibraryField;
  key?: string;
  label: string;
  value: string;
  kind: "link" | "text";
  destination: Destination;
  id: string;
};
export type Wording = Pick<Bullet, "text" | "exclude"> & {
  id?: string;
  exclude_from_portfolio: boolean;
};
export const blankBullet = (): Wording => ({
  text: "",
  exclude: false,
  exclude_from_portfolio: false,
});
export function wording(b: Bullet): Wording {
  return {
    id: b.id,
    text: b.text,
    exclude: b.exclude,
    exclude_from_portfolio: b.exclude_from_portfolio ?? b.exclude,
  };
}
export const linkKeys = ["github", "linkedin", "website", "url"];
const lists = ["aliases", "needs_context", "coauthors", "tags", "keywords"];
const labels: Fields = {
  github: "GitHub",
  linkedin: "LinkedIn",
  website: "Website",
  url: "Website",
};
export function newField(kind: FieldRow["kind"]): FieldRow {
  return {
    id: crypto.randomUUID(),
    kind,
    label: "",
    value: "",
    destination: "library",
  };
}
function fieldRows(e?: Entry) {
  const rows: FieldRow[] = [];
  if (!e) return rows;
  const links = e.preset === "profile" ? e.data.links : e.data;
  if (links && typeof links === "object") {
    for (const [key, value] of Object.entries(links)) {
      if (
        (e.preset === "profile" || ["url", "github"].includes(key)) &&
        typeof value === "string" &&
        value
      ) {
        rows.push({
          ...newField("link"),
          key,
          label: Object.hasOwn(labels, key) ? labels[key] : key,
          value,
          destination: e.id.startsWith("custom/") ? "resume" : "both",
        });
      }
    }
  }
  for (const f of e.fields) {
    const legacy = f.content === undefined;
    rows.push({
      original: f,
      id: f.id ?? crypto.randomUUID(),
      label: f.label,
      value: f.content ?? f.value ?? "",
      kind: f.kind ?? (f.role === "url" ? "link" : "text"),
      destination: legacy
        ? f.hidden || ["profile", "skill"].includes(e.preset)
          ? "library"
          : "resume"
        : (f.destination ?? "library"),
    });
  }
  return rows;
}
function values(e?: Entry) {
  const fields: Fields = {};
  for (const [k, v] of Object.entries(e?.data ?? {})) {
    fields[k] = Array.isArray(v) ? v.join(", ") : String(v ?? "");
  }
  return fields;
}
export function initForm(
  library: Library,
  entry?: Entry,
  kind = entry?.preset ?? "experience",
  action?: Bullet | "new",
) {
  const d = entry?.data;
  const linked = entry
    ? library.links
        .filter((l) => l.from_id === entry.id || l.to_id === entry.id)
        .map((l) => (l.from_id === entry.id ? l.to_id : l.from_id))
    : [];
  return {
    kind,
    custom: entry?.preset ?? "",
    values: values(entry),
    rows: fieldRows(entry),
    preference: Math.sign(Number(d?.sort_hint) || 0),
    exclude: !!d?.exclude,
    portfolio: !(d?.exclude_from_portfolio ?? d?.exclude),
    description: entry?.description ?? "",
    exact: !!d?.case_sensitive,
    linked,
    originalLinks: [...linked],
    names: [] as string[],
    bullets: action
      ? [action === "new" ? blankBullet() : wording(action)]
      : (entry?.bullets.map(wording) ?? []),
    removed: [] as string[],
    skill: "",
    related: "",
  };
}
export type EntryForm = ReturnType<typeof initForm>;

function patchFields(data: Params, rows: FieldRow[], entry?: Entry) {
  const original = fieldRows(entry);
  const fields: LibraryField[] = [];
  const links = new Map<string, string | null>();
  for (const prev of original) {
    if (prev.key) links.set(prev.key, null);
  }
  for (const row of rows) {
    const { original: f, key, kind, destination, id } = row;
    const label = row.label.trim(),
      value = row.value.trim();
    const before = key ? original.find((r) => r.key === key) : undefined;
    if (
      before &&
      key &&
      row.label === before.label &&
      destination === before.destination
    ) {
      if (row.value === before.value) {
        links.delete(key);
        continue;
      }
      links.set(key, value);
    } else if (f?.content === undefined && f?.hidden && destination === "library") {
      if (row.label === f.label && row.value === f.value) {
        fields.push(f);
        continue;
      }
      fields.push({ ...f, label, value, hidden: true });
    } else if (
      f?.content === undefined &&
      f &&
      (f.role ||
        destination ===
          (entry && ["profile", "skill"].includes(entry.preset)
            ? "library"
            : "resume"))
    ) {
      if (row.label === f.label && row.value === f.value && !f.hidden) {
        fields.push(f);
        continue;
      }
      const published = { ...f, label, value };
      delete published.hidden;
      fields.push(published);
    } else {
      if (
        f &&
        row.label === f.label &&
        row.value === f.content &&
        destination === (f.destination ?? "library")
      ) {
        fields.push(f);
        continue;
      }
      fields.push({
        id,
        label,
        kind,
        content: value,
        destination,
        ...(key || f?.origin ? { origin: key ?? f?.origin } : {}),
      });
    }
    if (!label || !value)
      throw Error("Enter a label and value or remove the empty field.");
    if (kind === "link" && !/^https?:\/\/[^\s/]+(?:[/?#]\S*)?$/i.test(value))
      throw Error(
        "Enter a web address starting with https:// or http:// for " +
          label +
          ".",
      );
  }
  if (links.size) {
    if (entry?.preset === "profile") data.links = Object.fromEntries(links);
    else Object.assign(data, Object.fromEntries(links));
  }
  if (JSON.stringify(fields) !== JSON.stringify(entry?.fields ?? [])) {
    data.fields = fields;
    if (entry) data.expected_fields = entry.fields;
  }
}

export function entryPatch(
  library: Library,
  draft: EntryForm,
  entry?: Entry,
  bulletOnly = false,
): Params {
  const { kind, values: v } = draft;
  const descriptor = library.kinds.find((k) => k.kind === kind);
  const data: Params = entry
    ? { entry_id: entry.id }
    : { kind: descriptor ? kind : draft.custom.trim() };
  if (!bulletOnly) {
    if (
      !descriptor &&
      !entry &&
      (library.kinds.some((k) => k.kind === data.kind) ||
        data.kind === "bullet")
    )
      throw Error(
        "Choose the built-in entry type or use a different custom name.",
      );
    const old = values(entry);
    const names = descriptor?.fields.map((f) => f.name) ?? ["title"];
    if (kind !== "profile") names.push("tags", "keywords");
    for (const name of names) {
      if (linkKeys.includes(name) || (v[name] ?? "") === (old[name] ?? ""))
        continue;
      const value = v[name]?.trim() ?? "";
      data[name] = lists.includes(name)
        ? split(value)
        : name === "years"
          ? value
            ? Number(value)
            : null
          : value;
    }
    patchFields(data, draft.rows, entry);
    if (kind !== "profile") {
      if (draft.description !== (entry?.description ?? "")) {
        data.description = draft.description;
        if (entry) data.expected_description = entry.description ?? null;
      }
      if (draft.preference !== Math.sign(Number(entry?.data.sort_hint) || 0))
        data.sort_hint = draft.preference;
      if (kind === "skill" && draft.exact !== !!entry?.data.case_sensitive)
        data.case_sensitive = draft.exact;
      if (!entry || draft.exclude !== !!entry.data.exclude)
        data.exclude = draft.exclude;
      const oldExclusion =
        entry?.data.exclude_from_portfolio ?? entry?.data.exclude;
      if (
        !entry ||
        !draft.portfolio !== !!oldExclusion ||
        (entry.data.exclude_from_portfolio == null && "exclude" in data)
      )
        data.exclude_from_portfolio = !draft.portfolio;
    }
    if (entry) {
      const expectedData: Params = {};
      for (const key of Object.keys(data)) {
        if (
          [
            "entry_id",
            "fields",
            "expected_fields",
            "description",
            "expected_description",
            "skills",
            "changes",
          ].includes(key)
        )
          continue;
        if (key === "links" && kind === "profile") {
          const prev =
            entry.data.links && typeof entry.data.links === "object"
              ? (entry.data.links as Record<string, unknown>)
              : {};
          const expLinks: Params = {};
          for (const lk of Object.keys(data.links as Record<string, unknown>))
            expLinks[lk] = Object.hasOwn(prev, lk) ? prev[lk] : null;
          expectedData.links = expLinks;
          continue;
        }
        expectedData[key] = Object.hasOwn(entry.data, key)
          ? entry.data[key]
          : null;
      }
      if (Object.keys(expectedData).length) data.expected_data = expectedData;
    }
    if (draft.names.length) data.skills = draft.names.map((name) => ({ name }));
  }
  const bullets = draft.bullets.flatMap((b) => {
    if (!b.text.trim())
      throw Error("Enter wording or remove the empty bullet.");
    const old = entry?.bullets.find((x) => x.id === b.id);
    if (!old) return [b];
    const patch: Params = { id: b.id };
    const expected: Params = {};
    let changed = false;
    if (old.text !== b.text) {
      patch.text = b.text;
      expected.text = old.text;
      changed = true;
    }
    if (old.exclude !== b.exclude) {
      patch.exclude = b.exclude;
      expected.exclude = old.exclude;
      changed = true;
    }
    const oldPortfolio = old.exclude_from_portfolio ?? old.exclude;
    if (oldPortfolio !== b.exclude_from_portfolio) {
      patch.exclude_from_portfolio = b.exclude_from_portfolio;
      expected.exclude_from_portfolio = oldPortfolio;
      changed = true;
    }
    if (!changed) return [];
    patch.expected = expected;
    return [patch];
  });
  const link = draft.linked.filter((id) => !draft.originalLinks.includes(id));
  const unlink = draft.originalLinks.filter((id) => !draft.linked.includes(id));
  if (bullets.length || draft.removed.length || link.length || unlink.length)
    data.changes = { bullets, delete_bullets: draft.removed, link, unlink };
  return data;
}
