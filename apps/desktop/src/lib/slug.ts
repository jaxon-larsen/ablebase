/** Slugify a human label for entity ids. */
export function slugify(s: string): string {
  return (
    s
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, "-")
      .replace(/^-|-$/g, "")
      .slice(0, 48) || "item"
  );
}

export function prefixForKind(kind: string): string {
  switch (kind) {
    case "experience":
      return "experience";
    case "education":
      return "education";
    case "project":
      return "projects";
    case "skill":
      return "skills";
    case "award":
      return "awards";
    case "certification":
      return "certifications";
    case "class":
      return "classes";
    case "publication":
      return "publications";
    case "profile":
      return "profile";
    default:
      return kind;
  }
}

export function newEntityId(kind: string, label: string): string {
  if (kind === "profile") return "profile";
  const prefix = prefixForKind(kind);
  const suffix = globalThis.crypto?.randomUUID?.() ?? `${Date.now().toString(36)}-${Math.random().toString(36).slice(2)}`;
  return `${prefix}/${slugify(label)}-${suffix}`;
}

export function csvToList(s: string): string[] {
  return s
    .split(",")
    .map((x) => x.trim())
    .filter(Boolean);
}

export function listToCsv(xs: unknown): string {
  if (Array.isArray(xs)) return xs.map(String).join(", ");
  return "";
}
