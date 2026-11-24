<script lang="ts">
  import { api, type EntityKind } from "$lib/api";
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
  let showJson = $state(false);

  function syncFromEntity() {
    const e = entity ?? {};
    const base: Record<string, string> = {
      id: String(e.id ?? ""),
      keywords: listToCsv(e.keywords),
      tags: listToCsv(e.tags),
      exclude: e.exclude ? "true" : "false",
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
      });
    } else if (kind === "project") {
      Object.assign(base, {
        name: String(e.name ?? ""),
        project_type: String(e.project_type ?? ""),
        status: String(e.status ?? ""),
        date: String(e.date ?? ""),
        url: String(e.url ?? ""),
        github: String(e.github ?? ""),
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
      });
    } else if (kind === "certification") {
      Object.assign(base, {
        name: String(e.name ?? ""),
        issuer: String(e.issuer ?? ""),
        date: String(e.date ?? ""),
        expires: String(e.expires ?? ""),
        credential_id: String(e.credential_id ?? ""),
        url: String(e.url ?? ""),
      });
    }
    form = base;
  }

  let lastKey = $state("");
  $effect(() => {
    const key = `${kind}:${isNew ? "new" : String(entity?.id ?? "")}`;
    if (key !== lastKey) {
      lastKey = key;
      syncFromEntity();
    }
  });

  function opt(s: string): string | null {
    const t = s.trim();
    return t ? t : null;
  }

  function buildPayload(): Record<string, unknown> {
    const keywords = csvToList(form.keywords ?? "");
    const tags = csvToList(form.tags ?? "");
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
    if (isNew || !id) {
      const label =
        form.title ||
        form.name ||
        form.institution ||
        form.organization ||
        form.full_name ||
        "item";
      id = newEntityId(kind, label);
    }

    const common = { id, keywords, tags, exclude, sort_hint };

    if (kind === "experience") {
      return {
        ...common,
        title: form.title.trim() || "Role",
        organization: form.organization.trim() || "Organization",
        location: opt(form.location),
        start_date: opt(form.start_date),
        end_date: opt(form.end_date),
        employment_type: opt(form.employment_type),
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
    };
  }

  async function save() {
    busy = true;
    error = "";
    try {
      const payload = buildPayload();
      await api("entity.upsert", { kind, entity: payload });
      const got = await api<Record<string, unknown>>("entity.get", {
        kind,
        id: String(payload.id),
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
    if (!confirm(`Delete ${id}?`)) return;
    busy = true;
    error = "";
    try {
      await api("entity.delete", { kind, id });
      ondeleted?.();
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  function field(name: string, label: string, opts?: { multiline?: boolean; type?: string }) {
    return { name, label, ...opts };
  }

  const fields = $derived.by(() => {
    if (kind === "profile") {
      return [
        field("full_name", "Full name"),
        field("headline", "Headline"),
        field("email", "Email"),
        field("phone", "Phone"),
        field("location", "Location"),
        field("summary", "Summary", { multiline: true }),
        field("github", "GitHub URL"),
        field("linkedin", "LinkedIn URL"),
        field("website", "Website"),
      ];
    }
    if (kind === "experience") {
      return [
        field("title", "Title"),
        field("organization", "Organization"),
        field("location", "Location"),
        field("start_date", "Start (YYYY-MM)"),
        field("end_date", "End (YYYY-MM or present)"),
        field("employment_type", "Employment type"),
      ];
    }
    if (kind === "education") {
      return [
        field("institution", "Institution"),
        field("degree", "Degree"),
        field("minor", "Minor"),
        field("gpa", "GPA"),
        field("graduation", "Graduation"),
        field("status", "Status"),
        field("location", "Location"),
      ];
    }
    if (kind === "project") {
      return [
        field("name", "Name"),
        field("project_type", "Type"),
        field("status", "Status"),
        field("date", "Date"),
        field("url", "URL"),
        field("github", "GitHub"),
      ];
    }
    if (kind === "skill") {
      return [
        field("name", "Name"),
        field("category", "Category (languages, libraries, …)"),
        field("skill_kind", "Kind"),
        field("years", "Years"),
        field("started", "Started"),
        field("notes", "Notes", { multiline: true }),
      ];
    }
    if (kind === "award") {
      return [field("name", "Name"), field("issuer", "Issuer"), field("date", "Date")];
    }
    return [
      field("name", "Name"),
      field("issuer", "Issuer"),
      field("date", "Date"),
      field("expires", "Expires"),
      field("credential_id", "Credential ID"),
      field("url", "URL"),
    ];
  });
</script>

<div class="form">
  {#if error}
    <p class="err">{error}</p>
  {/if}

  {#if kind !== "profile"}
    <label>
      <span>Id {isNew ? "(auto if blank)" : ""}</span>
      <input bind:value={form.id} disabled={!isNew && !!entity?.id} />
    </label>
  {/if}

  {#each fields as f}
    <label>
      <span>{f.label}</span>
      {#if f.multiline}
        <textarea bind:value={form[f.name]} rows="3"></textarea>
      {:else}
        <input bind:value={form[f.name]} type={f.type ?? "text"} />
      {/if}
    </label>
  {/each}

  {#if kind !== "profile"}
    <label>
      <span>Keywords (comma-separated)</span>
      <input bind:value={form.keywords} />
    </label>
    <label>
      <span>Tags (comma-separated)</span>
      <input bind:value={form.tags} />
    </label>
    <label class="check">
      <input
        type="checkbox"
        checked={form.exclude === "true"}
        onchange={(e) => {
          form.exclude = e.currentTarget.checked ? "true" : "false";
        }}
      />
      <span>Exclude from packing</span>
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

  {#if entity && !isNew}
    <button type="button" class="linkish" onclick={() => (showJson = !showJson)}>
      {showJson ? "Hide" : "Show"} advanced JSON
    </button>
    {#if showJson}
      <pre class="json">{JSON.stringify(entity, null, 2)}</pre>
    {/if}
  {/if}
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

  .linkish {
    align-self: flex-start;
    background: transparent;
    border: none;
    box-shadow: none;
    color: var(--accent);
    padding: 0;
    font-weight: 600;
  }

  .json {
    margin: 0;
    padding: 0.65rem;
    background: #fff;
    border: 1px solid var(--line);
    border-radius: 8px;
    overflow: auto;
    font-size: 0.78rem;
    max-height: 14rem;
  }
</style>
