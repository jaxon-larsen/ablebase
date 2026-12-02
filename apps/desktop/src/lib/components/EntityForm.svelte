<script lang="ts">
  import {
    api,
    getSettings,
    saveSettings,
    type EntityKind,
    type LibrarySettings,
  } from "$lib/api";
  import { csvToList, listToCsv, newEntityId } from "$lib/slug";

  let {
    kind,
    entity = $bindable(null as Record<string, unknown> | null),
    isNew = false,
    onsaved,
    ondeleted,
    oncancel,
  }: {
    kind: EntityKind;
    entity: Record<string, unknown> | null;
    isNew?: boolean;
    onsaved: (entity: Record<string, unknown>) => void;
    ondeleted?: () => void;
    oncancel?: () => void;
  } = $props();

  let form = $state<Record<string, string>>({});
  let busy = $state(false);
  let error = $state("");
  let showDetails = $state(false);
  let skillHeadings = $state<string[]>([
    "Languages",
    "Libraries",
    "Tools",
    "Platforms",
    "Other",
  ]);
  let headingOverride = $state("");
  let savedHeading = $state<string | null>(null);

  function syncFromEntity() {
    const e = entity ?? {};
    const base: Record<string, string> = {
      id: String(e.id ?? ""),
      keywords: listToCsv(e.keywords),
      exclude: e.exclude ? "true" : "false",
      exclude_from_portfolio: String(e.exclude_from_portfolio ?? Boolean(e.exclude)),
      sort_hint: String(e.sort_hint ?? 0),
    };
    if (kind === "profile") {
      Object.assign(base, {
        id: "profile",
        full_name: String(e.full_name ?? ""),
        headline: String(e.headline ?? ""),
        email: String(e.email ?? ""),
        phone: String(e.phone ?? ""),
        location: String(e.location ?? ""),
        summary: String(e.summary ?? ""),
        github: String((e.links as { github?: string })?.github ?? ""),
        linkedin: String((e.links as { linkedin?: string })?.linkedin ?? ""),
        website: String((e.links as { website?: string })?.website ?? ""),
      });
    } else if (kind === "experience") {
      Object.assign(base, {
        title: String(e.title ?? ""),
        organization: String(e.organization ?? ""),
        location: String(e.location ?? ""),
        start_date: String(e.start_date ?? ""),
        end_date: String(e.end_date ?? ""),
        employment_type: String(e.employment_type ?? ""),
        notes: String(e.notes ?? ""),
      });
    } else if (kind === "education") {
      Object.assign(base, {
        institution: String(e.institution ?? ""),
        location: String(e.location ?? ""),
        degree: String(e.degree ?? ""),
        minor: String(e.minor ?? ""),
        gpa: String(e.gpa ?? ""),
        graduation: String(e.graduation ?? ""),
        status: String(e.status ?? ""),
        notes: String(e.notes ?? ""),
      });
    } else if (kind === "project") {
      Object.assign(base, {
        name: String(e.name ?? ""),
        project_type: String(e.project_type ?? ""),
        status: String(e.status ?? ""),
        date: String(e.date ?? ""),
        url: String(e.url ?? ""),
        github: String(e.github ?? ""),
        notes: String(e.notes ?? ""),
      });
    } else if (kind === "skill") {
      Object.assign(base, {
        name: String(e.name ?? ""),
        category: String(e.category ?? ""),
        skill_kind: String(e.skill_kind ?? "skill"),
        years: e.years != null ? String(e.years) : "",
        started: String(e.started ?? ""),
        notes: String(e.notes ?? ""),
      });
    } else if (kind === "award") {
      Object.assign(base, {
        name: String(e.name ?? ""),
        issuer: String(e.issuer ?? ""),
        date: String(e.date ?? ""),
        notes: String(e.notes ?? ""),
      });
    } else if (kind === "certification") {
      Object.assign(base, {
        name: String(e.name ?? ""),
        issuer: String(e.issuer ?? ""),
        date: String(e.date ?? ""),
        expires: String(e.expires ?? ""),
        credential_id: String(e.credential_id ?? ""),
        url: String(e.url ?? ""),
        notes: String(e.notes ?? ""),
      });
    } else if (kind === "class") {
      Object.assign(base, {
        code: String(e.code ?? ""),
        name: String(e.name ?? ""),
        semester: String(e.semester ?? ""),
        institution: String(e.institution ?? ""),
        notes: String(e.notes ?? ""),
      });
    } else if (kind === "publication") {
      Object.assign(base, {
        title: String(e.title ?? ""),
        pub_type: String(e.pub_type ?? ""),
        venue: String(e.venue ?? ""),
        date: String(e.date ?? ""),
        url: String(e.url ?? ""),
        coauthors: listToCsv(e.coauthors),
        notes: String(e.notes ?? ""),
      });
    }
    form = base;
  }

  async function loadSkillOverride(skillId: string) {
    if (kind !== "skill") return;
    try {
      const settings = await getSettings();
      const currentId = isNew ? "" : String(entity?.id ?? "");
      if (kind !== "skill" || currentId !== skillId) return;
      skillHeadings = settings.presentation.skill_headings;
      headingOverride = skillId ? (settings.presentation.skill_heading_overrides[skillId] ?? "") : "";
      savedHeading = headingOverride;
    } catch {
      const currentId = isNew ? "" : String(entity?.id ?? "");
      if (kind === "skill" && currentId === skillId) {
        headingOverride = "";
      }
    }
  }

  let lastKey = $state("");
  $effect(() => {
    const key = `${kind}:${isNew ? "new" : String(entity?.id ?? "")}`;
    if (key !== lastKey) {
      lastKey = key;
      syncFromEntity();
      showDetails = false;
      savedHeading = null;
      if (kind === "skill") {
        void loadSkillOverride(isNew ? "" : String(entity?.id ?? ""));
      } else {
        headingOverride = "";
      }
    }
  });

  function opt(s: string): string | null {
    const t = s.trim();
    return t ? t : null;
  }

  function buildPayload(): Record<string, unknown> {
    const keywords = csvToList(form.keywords ?? "");
    const tags = entity?.tags ?? [];
    const exclude = form.exclude === "true";
    const sort_hint = Number(form.sort_hint || 0);

    if (kind === "profile") {
      return {
        id: "profile",
        full_name: form.full_name.trim() || "Candidate",
        headline: opt(form.headline),
        email: opt(form.email),
        phone: opt(form.phone),
        location: opt(form.location),
        summary: opt(form.summary),
        links: {
          github: opt(form.github),
          linkedin: opt(form.linkedin),
          website: opt(form.website),
        },
      };
    }

    let id = form.id.trim();
    if (!id) {
      const label =
        form.code ||
        form.title ||
        form.name ||
        form.institution ||
        form.organization ||
        form.full_name ||
        "item";
      id = newEntityId(kind, label);
      form.id = id;
    }

    const common = { id, keywords, tags, exclude, exclude_from_portfolio: form.exclude_from_portfolio === "true", sort_hint };

    if (kind === "experience") {
      return {
        ...common,
        title: form.title.trim() || "Role",
        organization: form.organization.trim() || "Organization",
        location: opt(form.location),
        start_date: opt(form.start_date),
        end_date: opt(form.end_date),
        employment_type: opt(form.employment_type),
        notes: opt(form.notes),
      };
    }
    if (kind === "education") {
      return {
        ...common,
        institution: form.institution.trim() || "Institution",
        location: opt(form.location),
        degree: opt(form.degree),
        minor: opt(form.minor),
        gpa: opt(form.gpa),
        graduation: opt(form.graduation),
        status: opt(form.status),
        notes: opt(form.notes),
      };
    }
    if (kind === "project") {
      return {
        ...common,
        name: form.name.trim() || "Project",
        project_type: opt(form.project_type),
        status: opt(form.status),
        date: opt(form.date),
        url: opt(form.url),
        github: opt(form.github),
        notes: opt(form.notes),
      };
    }
    if (kind === "skill") {
      return {
        ...common,
        name: form.name.trim() || "Skill",
        category: opt(form.category),
        skill_kind: form.skill_kind.trim() || "skill",
        years: form.years.trim() ? Number(form.years) : null,
        started: opt(form.started),
        notes: opt(form.notes),
      };
    }
    if (kind === "award") {
      return {
        ...common,
        name: form.name.trim() || "Award",
        issuer: opt(form.issuer),
        date: opt(form.date),
        notes: opt(form.notes),
      };
    }
    if (kind === "class") {
      return {
        ...common,
        code: form.code.trim() || "CS 1000",
        name: form.name.trim() || "Course",
        semester: opt(form.semester),
        institution: opt(form.institution),
        notes: opt(form.notes),
      };
    }
    if (kind === "publication") {
      return {
        ...common,
        title: form.title.trim() || "Publication",
        pub_type: opt(form.pub_type),
        venue: opt(form.venue),
        date: opt(form.date),
        url: opt(form.url),
        coauthors: csvToList(form.coauthors ?? ""),
        notes: opt(form.notes),
      };
    }
    return {
      ...common,
      name: form.name.trim() || "Certification",
      issuer: opt(form.issuer),
      date: opt(form.date),
      expires: opt(form.expires),
      credential_id: opt(form.credential_id),
      url: opt(form.url),
      notes: opt(form.notes),
    };
  }

  async function save() {
    busy = true;
    error = "";
    try {
      const payload = buildPayload();
      await api("entity.upsert", { kind, entity: payload });
      const savedId = String(payload.id);
      if (kind === "skill" && savedHeading !== null && headingOverride !== savedHeading) {
        const settings: LibrarySettings = await getSettings();
        const existing = settings.presentation.skill_heading_overrides[savedId] ?? "";
        if (headingOverride !== existing) {
          if (headingOverride) {
            settings.presentation.skill_heading_overrides[savedId] = headingOverride;
          } else {
            delete settings.presentation.skill_heading_overrides[savedId];
          }
          await saveSettings(settings);
        }
        savedHeading = headingOverride;
      }
      const got = await api<Record<string, unknown>>("entity.get", {
        kind,
        id: savedId,
      });
      onsaved(got);
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  async function remove() {
    if (kind === "profile") {
      error = "Profile cannot be deleted.";
      return;
    }
    const id = String(entity?.id ?? form.id ?? "");
    if (!id) return;
    if (!confirm("Delete this library item?")) return;
    busy = true;
    error = "";
    try {
      await api("entity.delete", { kind, id });
      if (kind === "skill") {
        try {
          const settings = await getSettings();
          if (id in settings.presentation.skill_heading_overrides) {
            delete settings.presentation.skill_heading_overrides[id];
            await saveSettings(settings);
          }
        } catch {
          // Non-fatal cleanup
        }
      }
      ondeleted?.();
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  function field(name: string, label: string, opts?: { multiline?: boolean; detail?: boolean }) {
    return { name, label, ...opts };
  }

  const fields = $derived.by(() => {
    if (kind === "profile") {
      return [
        field("full_name", "Full name"),
        field("email", "Email"),
        field("phone", "Phone"),
        field("location", "Location"),
        field("github", "GitHub URL"),
        field("linkedin", "LinkedIn URL"),
        field("website", "Website"),
        field("headline", "Headline", { detail: true }),
        field("summary", "Summary", { detail: true, multiline: true }),
      ];
    }
    if (kind === "experience") {
      return [
        field("title", "Title"),
        field("organization", "Organization"),
        field("location", "Location"),
        field("start_date", "Start (YYYY-MM)"),
        field("end_date", "End (YYYY-MM or present)"),
        field("employment_type", "Employment type", { detail: true }),
        field("notes", "Notes", { detail: true, multiline: true }),
      ];
    }
    if (kind === "education") {
      return [
        field("institution", "Institution"),
        field("degree", "Degree"),
        field("minor", "Minor"),
        field("gpa", "GPA"),
        field("graduation", "Graduation"),
        field("status", "Status", { detail: true }),
        field("location", "Location"),
        field("notes", "Notes", { detail: true, multiline: true }),
      ];
    }
    if (kind === "project") {
      return [
        field("name", "Name"),
        field("project_type", "Type", { detail: true }),
        field("status", "Status", { detail: true }),
        field("date", "Date"),
        field("url", "URL"),
        field("github", "GitHub"),
        field("notes", "Notes", { detail: true, multiline: true }),
      ];
    }
    if (kind === "skill") {
      return [
        field("name", "Name"),
        field("category", "Category", { detail: true }),
        field("skill_kind", "Kind", { detail: true }),
        field("years", "Years", { detail: true }),
        field("started", "Started", { detail: true }),
        field("notes", "Notes", { detail: true, multiline: true }),
      ];
    }
    if (kind === "award") {
      return [
        field("name", "Name"),
        field("issuer", "Issuer"),
        field("date", "Date"),
        field("notes", "Notes", { detail: true, multiline: true }),
      ];
    }
    if (kind === "class") {
      return [
        field("code", "Course code (e.g. CS 3520)"),
        field("name", "Name"),
        field("semester", "Semester", { detail: true }),
        field("institution", "Institution", { detail: true }),
        field("notes", "Notes", { detail: true, multiline: true }),
      ];
    }
    if (kind === "publication") {
      return [
        field("title", "Title"),
        field("pub_type", "Publication type", { detail: true }),
        field("venue", "Venue"),
        field("date", "Date"),
        field("url", "URL"),
        field("coauthors", "Coauthors (comma-separated)"),
        field("notes", "Notes", { detail: true, multiline: true }),
      ];
    }
    return [
      field("name", "Name"),
      field("issuer", "Issuer"),
      field("date", "Date"),
      field("expires", "Expires", { detail: true }),
      field("credential_id", "Credential ID", { detail: true }),
      field("url", "URL"),
      field("notes", "Notes", { detail: true, multiline: true }),
    ];
  });
</script>

{#snippet inputField(f: ReturnType<typeof field>)}
    <label>
      <span>{f.label}</span>
      {#if f.multiline}
        <textarea bind:value={form[f.name]} rows="3"></textarea>
      {:else}
        <input bind:value={form[f.name]} />
      {/if}
    </label>
{/snippet}

<div class="form">
  {#if error}
    <p class="err" role="alert">{error}</p>
  {/if}

  {#each fields.filter((f) => !f.detail) as f (f.name)}
    {@render inputField(f)}
  {/each}

  <details bind:open={showDetails}>
    <summary>More details</summary>
    <div class="details-fields">
      {#each fields.filter((f) => f.detail) as f (f.name)}
        {@render inputField(f)}
      {/each}
      {#if kind === "skill" && savedHeading !== null}
        <label>
          <span>Resume heading</span>
          <select bind:value={headingOverride}>
            <option value="">Automatic</option>
            {#each skillHeadings as heading}
              <option value={heading}>{heading}</option>
            {/each}
            {#if headingOverride && !skillHeadings.includes(headingOverride)}
              <option value={headingOverride}>{headingOverride}</option>
            {/if}
          </select>
        </label>
      {/if}
      {#if kind !== "profile"}
        <label>
          <span>Matching keywords (comma-separated)</span>
          <input bind:value={form.keywords} />
        </label>
      {/if}
    </div>
  </details>

  {#if kind !== "profile"}
    <label class="check">
      <input
        type="checkbox"
        checked={form.exclude === "true"}
        onchange={(e) => {
          form.exclude = e.currentTarget.checked ? "true" : "false";
        }}
      />
      <span>Exclude from resume selection</span>
    </label>
    <label class="check">
      <input
        type="checkbox"
        checked={form.exclude_from_portfolio === "true"}
        onchange={(e) => {
          form.exclude_from_portfolio = e.currentTarget.checked ? "true" : "false";
        }}
      />
      <span>Hide from portfolio export</span>
    </label>
  {/if}

  <div class="actions">
    <button class="primary" type="button" disabled={busy} onclick={save}>
      {busy ? "Saving…" : "Save"}
    </button>
    {#if oncancel}
      <button type="button" disabled={busy} onclick={() => oncancel?.()}>Cancel</button>
    {/if}
    {#if !isNew && kind !== "profile" && ondeleted}
      <button type="button" class="danger" disabled={busy} onclick={remove}>Delete</button>
    {/if}
  </div>

</div>

<style>
  .form {
    display: flex;
    flex-direction: column;
    gap: 0.65rem;
  }

  label {
    display: flex;
    flex-direction: column;
    gap: 0.28rem;
    font-weight: 600;
    font-size: 0.9rem;
  }

  label span {
    color: var(--ink-muted);
  }

  .check {
    flex-direction: row;
    align-items: center;
    gap: 0.5rem;
  }

  .check span {
    color: var(--ink);
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 0.45rem;
    margin-top: 0.25rem;
  }

  button.danger {
    color: var(--danger);
    border-color: color-mix(in srgb, var(--danger) 35%, var(--line));
  }

  .check input {
    width: auto;
    margin: 0;
    accent-color: var(--accent);
  }

  summary {
    width: fit-content;
    cursor: pointer;
    color: var(--accent);
  }

  .details-fields {
    display: grid;
    gap: 0.65rem;
    margin-top: 0.6rem;
  }
</style>
