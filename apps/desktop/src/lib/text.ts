import { primary, type Entry, type Placement } from "./api";

export const eventDates: Record<string, string> = {
  project: "Project date",
  award: "Award date",
  certification: "Issue date",
  publication: "Publication date",
};

export const fold = (s: string) =>
  s.trim().normalize("NFKD").replace(/\p{M}/gu, "").toLowerCase();

export function skillMatches(entries: Entry[], name: string) {
  const target = fold(name);
  if (!target) return [];
  return entries.filter(
    (e) =>
      e.preset === "skill" &&
      [
        primary(e),
        ...(Array.isArray(e.data.aliases) ? e.data.aliases.map(String) : []),
      ].some((n) => fold(n) === target),
  );
}

export const placementTitle = (p: Placement) =>
  p.fields.title || p.fields.name || p.fields.text || "";

const WARNING_LABELS: Record<string, string> = {
  omitted_required_skill: "Required skill omitted",
  page_overflow: "Over page target",
  missing_source: "Library entry deleted",
  excluded_source: "Excluded in Library",
  contact_changed: "Contact detail changed",
  library_difference: "Differs from Library",
  link_check_failed: "Link check failed",
  hidden_fields: "Private Library fields",
};

export const warningLabel = (code: string) =>
  WARNING_LABELS[code] ?? "Needs review";

export const fieldLabel = (key: string) => {
  const known: Record<string, string> = {
    full_name: "Full name",
    gpa: "GPA",
    text: "Wording",
    project_type: "Project type",
    exclude: "Excluded from automatic drafts",
    exclude_from_portfolio: "Excluded from portfolio",
    fields: "Extra fields",
    description: "Portfolio description",
    source: "Library link",
    skills: "Skills",
    page_target: "Page target",
  };
  const clean = key.replace(/^data\./, "");
  return (
    known[clean] ??
    (clean.startsWith("links.")
      ? clean.slice(6)
      : clean
          .split(/[._]/)
          .filter(Boolean)
          .map((part, i) =>
            i === 0 ? part[0].toUpperCase() + part.slice(1) : part,
          )
          .join(" "))
  );
};
