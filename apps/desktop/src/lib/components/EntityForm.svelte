<script lang="ts">
  import {
    api,
    type EntityKind,
    type FormField,
    type KindDescriptor,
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
    ondeleted?: (warnings?: string[]) => void;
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
  let kindFields = $state<FormField[]>([]);
  let descriptorsLoaded = $state(false);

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
        aliases: listToCsv(e.aliases),
        needs_context: listToCsv(e.needs_context),
        case_sensitive: e.case_sensitive ? "true" : "false",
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
      const settings = await api<{
        presentation: {
          skill_headings: string[];
          skill_heading_overrides: Record<string, string>;
        };
      }>("settings.get");
      const currentId = isNew ? "" : String(entity?.id ?? "");
      if (kind !== "skill" || currentId !== skillId) return;
      skillHeadings = settings.presentation.skill_headings;
      headingOverride = skillId
        ? (settings.presentation.skill_heading_overrides[skillId] ?? "")
        : "";
      savedHeading = headingOverride;
    } catch {
      const currentId = isNew ? "" : String(entity?.id ?? "");
      if (kind === "skill" && currentId === skillId) {
        headingOverride = "";
      }
    }
  }

  let lastKey = $state("");
  let lastKind = $state("");
  $effect(() => {
    if (kind !== lastKind) {
      lastKind = kind;
      descriptorsLoaded = false;
      kindFields = [];
      void (async () => {
        try {
          const { items } = await api<{ items: KindDescriptor[] }>("entity.kinds");
          if (kind !== lastKind) return;
          const match = items.find((item) => item.kind === kind);
          if (match) kindFields = match.fields;
          descriptorsLoaded = true;
        } catch (e) {
          if (kind === lastKind) error = String(e);
        }
      })();
    }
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

  /** Required text field: refuse blank input instead of inventing placeholder text. */
  function required(s: string | undefined, label: string): string {
    const t = (s ?? "").trim();
    if (!t) throw new Error(`${label} is required.`);
    return t;
  }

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
        full_name: required(form.full_name, "Full name"),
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
        "";
      if (!label.trim()) throw new Error("A name is required.");
      id = newEntityId(kind, label);
      form.id = id;
    }

    const common = { id, keywords, tags, exclude, exclude_from_portfolio: form.exclude_from_portfolio === "true", sort_hint };

    if (kind === "experience") {
      return {
        ...common,
        title: required(form.title, "Title"),
        organization: required(form.organization, "Organization"),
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
        institution: required(form.institution, "Institution"),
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
        name: required(form.name, "Name"),
        project_type: opt(form.project_type),
        status: opt(form.status),
        date: opt(form.date),
        url: opt(form.url),
        github: opt(form.github),
        notes: opt(form.notes),
      };
    }
    if (kind === "skill") {
      const parsedYears = form.years.trim() ? Number(form.years) : NaN;
      return {
        ...common,
        name: required(form.name, "Name"),
        category: opt(form.category),
        skill_kind: form.skill_kind.trim() || "skill",
        years: Number.isFinite(parsedYears) ? parsedYears : null,
        started: opt(form.started),
        aliases: csvToList(form.aliases ?? ""),
        needs_context: csvToList(form.needs_context ?? ""),
        case_sensitive: form.case_sensitive === "true",
        notes: opt(form.notes),
      };
    }
    if (kind === "award") {
      return {
        ...common,
        name: required(form.name, "Name"),
        issuer: opt(form.issuer),
        date: opt(form.date),
        notes: opt(form.notes),
      };
    }
    if (kind === "class") {
      return {
        ...common,
        code: required(form.code, "Course code"),
        name: required(form.name, "Course name"),
        semester: opt(form.semester),
        institution: opt(form.institution),
        notes: opt(form.notes),
      };
    }
    if (kind === "publication") {
      return {
        ...common,
        title: required(form.title, "Title"),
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
      name: required(form.name, "Name"),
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
        await api("skill.set_heading", {
          skill_id: savedId,
          heading: headingOverride || null,
        });
        savedHeading = headingOverride;
      }
      const got = await api<Record<string, unknown>>("entity.get", {
        kind,
        id: savedId,
      });
      onsaved(got);
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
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
      const res = await api<{ warnings?: string[] }>("entity.delete", { kind, id });
      ondeleted?.(res.warnings);
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  const fields = $derived(kindFields);
</script>

{#snippet inputField(f: FormField)}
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
      {#if kind === "skill"}
        <label class="check">
          <input
            type="checkbox"
            checked={form.case_sensitive === "true"}
            onchange={(e) => {
              form.case_sensitive = e.currentTarget.checked ? "true" : "false";
            }}
          />
          <span>Match the name and spellings only with this exact case (e.g. Go, AI)</span>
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
    <button class="primary" type="button" disabled={busy || !descriptorsLoaded} onclick={save}>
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
