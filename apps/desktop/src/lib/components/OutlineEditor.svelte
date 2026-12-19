<script lang="ts">
  import PackingOptions from "./PackingOptions.svelte";
  import DraftComparison from "./DraftComparison.svelte";
  import type { DraftPreview, PackingChoices } from "$lib/api";
  let packing = $state<PackingChoices>({ fill_strategy: "ranked" });
  let notice = $state("");
  let comparison = $state<DraftPreview>();
  let compared = $state("");
  let savedOutline = $state("");
  let generalSkills = $state(false);
  let titleOnly = $state(false);
  import { tick } from "svelte";
  import { api, encodeSelectionId, type DocumentBlock } from "$lib/api";
  import { beforeNavigate, goto } from "$app/navigation";
  type Item = { id: string; source: string; manual: boolean; bullets: string[]; arrangement: string };
  type Section = {
    id: string;
    title: string;
    hidden: boolean;
    hide_source: boolean;
    manual_only: boolean;
    priority: number;
    order: string;
    arrangement: string;
    sources: string[];
    tags: string[];
    exclude_tags: string[];
    placements: Item[];
    max_entries?: number;
    max_bullets?: number;
    per_entry?: number;
  };
  type Style = {
    name: string;
    serif: boolean;
    centered: boolean;
    uppercase: boolean;
    rule: boolean;
    color: string;
    size: number;
    name_size: number;
    margin: number;
    leading: number;
    gap: number;
    indent: number;
    marker: string;
  };
  type Outline = { sections: Section[]; style: Style; unlimited: boolean; general_skills: boolean };
  type Extra = { label: string; value: string; hidden: boolean; role: string };
  type Saved = {
    id: string;
    name: string;
    kind: string;
    outline: Outline;
    pages: number;
    style: Style;
    fields: Extra[];
    preset: string;
  };
  type Entry = {
    id: string;
    description: string | null;
    fields: Extra[];
    preset: string;
    data: Record<string, string>;
    bullets: { id: string; text: string; exclude: boolean }[];
  };
  type State = {
    outline: Outline;
    selection: {
      job_id: string;
      confirmed_skills?: string[] | null;
      page_target: number;
      presentation: { hidden?: string[]; fields?: Record<string, string>; outline?: Outline; file_kind?: string; text: Record<string, string> };
    };
    undo: boolean;
    redo: boolean;
    warnings: string[];
  };
  type Kind = { kind: string; label: string; fields: { name: string; label: string; detail?: boolean }[] };
  let {
    selectionId,
    revision,
    onSaved,
  }: { selectionId: string; revision: number; onSaved: () => Promise<void> } = $props();
  let draft = $state<State>();
  let entries = $state<Entry[]>([]);
  let kinds = $state<Kind[]>([]);
  let styles = $state<Style[]>([]);
  let saved = $state<Saved[]>([]);
  let shared = $state<Entry>();
  let wording = $state<Record<string, string>>({});
  let starterOptions = $state<Saved[]>([]);
  let libraryName = $state("");
  type ExportRecord = { id: string; format: string; time: string; path: string; sha256: string };
  let exportsList = $state<ExportRecord[]>([]);
  let excluded = $state(false);
  let tags = $state("");
  async function showExports() {
    try {
      const history = await api<{ items: ExportRecord[] }>("history.exports", { selection_id: selectionId });
      exportsList = history.items.sort((a, b) => b.time.localeCompare(a.time));
    } catch (e) {
      error = String(e);
    }
  }
  let design = $state(false),
    busy = $state(false),
    error = $state(""),
    active = $state(""),
    selected = $state(""),
    newSection = $state(""),
    source = $state(""),
    text = $state(""),
    presetName = $state(""),
    preset = $state("experience");
  let fields = $state<Record<string, string>>({});
  let extras = $state<{ label: string; value: string; hidden: boolean; role: string }[]>([]);
  let drag = -1;
  let preview = $state<{ outline: Outline; removed: string[]; page_count: number }>();

  let available = $derived(entries.filter((e) => !e.data.exclude));
  let query = $state("");
  const filtered = $derived.by(() => {
    const q = query.trim().toLowerCase();
    return q ? available.filter(e => [name(e), e.preset, e.data.aliases, e.data.organization, ...e.bullets.map(b => b.text)]
      .join(" ").toLowerCase().includes(q)) : available;
  });
  const modes = ["", "dated", "compact", "paragraph", "bullet", "grouped", "labeled", "citation"];
  const get = (id: string) => entries.find((e) => e.id === id.split(":")[0]);
  function name(e?: Entry) {
    return (
      e?.data.title || e?.data.name || e?.data.institution || e?.data.full_name || e?.id || "Unavailable evidence"
    );
  }
  function move<T>(items: T[], from: number, to: number) {
    if (from >= 0 && to >= 0 && to < items.length) {
      items.splice(to, 0, items.splice(from, 1)[0]);
    }
  }
  let original = $state("");
  function fingerprint() {
    return JSON.stringify([draft?.outline, draft?.selection.page_target, wording]);
  }
  export function hasPendingChanges() {
    return !!draft && fingerprint() !== original;
  }
  beforeNavigate(({ cancel }) => {
    if (hasPendingChanges() && !window.confirm("Leave this résumé and discard unapplied changes?")) cancel();
  });

  async function discardChanges() {
    busy = true;
    error = "";
    try {
      await load(selectionId);
    } finally {
      busy = false;
    }
  }

  function requireApplied() {
    if (!hasPendingChanges()) return true;
    error = "Apply your outline changes before continuing.";
    return false;
  }
  let generation = 0;
  async function load(id: string) {
    const token = ++generation;
    try {
      const [next, library, options, types] = await Promise.all([
        api<State>("resume.get", { id }),
        api<{ items: Entry[] }>("entry.list"),
        api<{ styles: Style[]; saved: Saved[]; starters: Saved[] }>("preset.list"),
        api<{ items: Kind[] }>("entity.kinds"),
      ]);
      if (token !== generation) return;
      draft = next;
      savedOutline = JSON.stringify(next.outline);
      comparison = undefined;
      generalSkills = next.outline.general_skills;
      entries = library.items;
      saved = options.saved;
      starterOptions = [...options.starters, ...saved.filter((p) => p.kind === "starter")];
      styles = [...options.styles, ...saved.filter((p) => p.kind === "style").map((p) => p.style)];
      wording = { ...next.selection.presentation.text };
      original = fingerprint();
      preview = undefined;
      kinds = types.items;
      if (!draft.outline.sections.some((s) => s.id === active)) active = draft.outline.sections[0]?.id ?? "";
    } catch (e) {
      error = String(e);
    }
  }
  $effect(() => {
    void revision;
    void load(selectionId);
  });
  async function change(command: string, params: Record<string, unknown> = {}) {
    if (busy || (command !== "resume.update" && !requireApplied())) return;
    busy = true;
    error = "";
    try {
      const payload =
        command === "entry.update" || command.startsWith("preset.")
          ? params
          : command === "selection.patch"
            ? { id: selectionId, ...params }
            : { selection_id: selectionId, ...params };
      notice = "";
      const result = await api<{ id: string; visible?: boolean; warnings?: string[] }>(command, payload);
      if (result.visible === false || command === "resume.build") notice = result.warnings?.join(" ") ?? "";
      if (command === "resume.duplicate") {
        await goto("/resume/" + encodeSelectionId(result.id));
        return;
      }
      if (command === "bullet.create") text = "";
      if (command === "entry.create") {
        fields = {};
        extras = [];
      }
      source = "";
      titleOnly = false;
      query = "";
      preview = undefined;
      shared = undefined;
      libraryName = "";
      presetName = "";
      await onSaved();
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }
  function updateParams() {
    if (!draft) return {};
    return {
      ...(JSON.stringify(draft.outline) !== savedOutline ? { outline: $state.snapshot(draft.outline) } : {}),
      page_target: draft.selection.page_target,
      text: $state.snapshot(wording),
    };
  }
  async function compare() {
    if (!draft || busy) return;
    busy = true;
    error = "";
    try {
      compared = fingerprint();
      comparison = await api<DraftPreview>("resume.update", { selection_id: selectionId, ...updateParams(), dry_run: true });
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }
  function save() {
    if (!draft) return;
    if (!Number.isInteger(draft.selection.page_target) || draft.selection.page_target < 0) {
      error = "Enter a whole number of pages, or 0 for unlimited length.";
      return;
    }
    void change("resume.update", updateParams());
  }
  function refresh(fresh: boolean) {
    if (!draft) return;
    const sel = draft.selection;
    void change("resume.build", {
      ...packing, fresh, refill: !fresh,
      job_id: sel.job_id,
      confirmed_skills: sel.confirmed_skills ?? null,
      page_target: sel.page_target,
      general_skills: generalSkills,
      file_kind: sel.presentation.file_kind ?? "pdf",
    });
  }
  async function fit() {
    if (!requireApplied()) return;
    try {
      preview = await api("resume.refit", { selection_id: selectionId });
    } catch (e) {
      error = String(e);
    }
  }
  function addSection() {
    if (!draft || !newSection.trim()) return;
    active = crypto.randomUUID();
    draft.outline.sections.push({
      id: active,
      title: newSection.trim(),
      sources: [],
      tags: [],
      exclude_tags: [],
      placements: [],
      priority: 0,
      arrangement: "",
      order: "",
      hidden: false,
      manual_only: true,
      hide_source: false,
    });
    newSection = "";
    save();
  }
  function editShared(e: Entry) {
    if (!requireApplied()) return;
    shared = $state.snapshot(e);
    libraryName = name(e);
    excluded = !!e.data.exclude;
    tags = Array.isArray(e.data.tags) ? e.data.tags.join(", ") : "";
  }
  function saveShared() {
    if (!shared) return;
    const key =
      ["title", "name", "institution", "full_name"].find((k) => typeof shared?.data[k] === "string") ?? "title";
    void change("entry.update", {
      id: shared.id,
      preset: shared.preset,
      data: {
        [key]: libraryName,
        ...(shared.id === "profile"
          ? {}
          : {
              exclude: excluded,
              tags: tags
                .split(",")
                .map((t) => t.trim())
                .filter(Boolean),
            }),
        ...(shared.id.startsWith("custom/")
          ? { organization: shared.data.organization, date: shared.data.date }
          : {}),
      },
      description: shared.description,
      fields: $state.snapshot(shared.fields),
    });
  }
  function submitEntry() {
    const data: Record<string, unknown> = { ...fields };
    for (const k of ["coauthors", "aliases", "needs_context", "keywords", "tags"]) {
      if (typeof data[k] === "string")
        data[k] = fields[k]
          .split(",")
          .map((s) => s.trim())
          .filter(Boolean);
    }
    if (data.years) data.years = Number(data.years);
    void change("entry.create", { section_id: active, preset, data, fields: $state.snapshot(extras) });
  }
  const labels: Record<string, string> = {
    status: "Status", organization: "Organization", location: "Location", degree: "Degree", minor: "Minor", gpa: "GPA",
    project_type: "Project type", issuer: "Issuer", code: "Code", start_date: "Start date",
    end_date: "End date", graduation: "Graduation", date: "Date", semester: "Semester",
    coauthors: "Authors", venue: "Venue", volume: "Volume", issue: "Issue", pages: "Pages", doi: "DOI"
  };
  let dialog: HTMLDialogElement;
  let editing = $state<DocumentBlock>();
  let primary = $state("");
  let initial = $state("");
  let values = $state<Record<string, string>>({});
  let originals = $state<Record<string, string>>({});
  let defaults = $state<Record<string, string>>({});

  export async function editBlock(block: DocumentBlock) {
    if (!draft || busy || !requireApplied()) return;
    const section = draft.outline.sections.find(s => s.id === block.section);
    const entry = get(block.id);
    const summary = block.id === "profile/summary";
    const header = block.kind === "header";
    if (!header && (!section || (!entry && !summary && block.kind !== "section"))) return;
    editing = block;
    error = "";
    const isHeading = block.kind === "section";
    primary = initial = isHeading ? section!.title : summary || header ? block.text : wording[block.id] ?? name(entry);
    const data = entry?.data ?? {};
    const overrides = draft.selection.presentation.fields ?? {};
    if (entry?.preset === "education") primary = initial = overrides[block.id + "/institution"] ?? primary;
    defaults = {};
    values = {};
    if (!isHeading && !summary && !header) {
      for (const key of Object.keys(labels)) {
        const path = block.id + "/" + key;
        if (key === "status" && entry?.preset !== "education") continue;
        if (data[key] == null && !(path in overrides) &&
            !(entry?.preset === "education" && ["location", "degree", "minor", "gpa", "graduation", "status"].includes(key)) &&
            !(entry?.preset === "experience" && ["start_date", "end_date", "location"].includes(key))) continue;
        defaults[key] = Array.isArray(data[key]) ? data[key].join(", ") : String(data[key] ?? "");
        values[key] = overrides[path] ?? defaults[key];
      }
    }
    originals = { ...values };
    await tick();
    dialog.showModal();
    dialog.querySelector<HTMLElement>("input, textarea")?.focus();
  }

  async function applyBlock(event: SubmitEvent) {
    event.preventDefault();
    if (!editing || !draft || !primary.trim()) return;
    const id = editing.id;
    if (editing.kind === "section") {
      const section = draft.outline.sections.find(s => s.id === editing?.section);
      await change("section.update", { section: { ...section, title: primary.trim() } });
    } else {
      const fields: Record<string, string | null> = {};
      for (const [key, value] of Object.entries(values)) {
        if (value !== originals[key]) fields[id + "/" + key] = value === defaults[key] ? null : value;
      }
      const education = get(id)?.preset === "education";
      if (education && primary !== initial) fields[id + "/institution"] = primary.trim();
      const text = primary === initial || education ? {} : { [id]: primary.trim() };
      await change("resume.update", { text, fields });
    }
    if (!error) dialog.close();
  }
</script>

<dialog bind:this={dialog} aria-labelledby="entry-heading" onclose={() => editing = undefined}
  oncancel={e => { if (busy) e.preventDefault() }}>
  {#if editing}
    <form onsubmit={applyBlock}>
      <h2 id="entry-heading">{editing.kind === "section" ? "Rename section" : editing.id === "profile/summary" ? "Edit summary" : "Edit entry"}</h2>
      <p class="muted">Changes apply only to this résumé.</p>
      {#if editing.id === "profile/summary"}
        <label>Summary<textarea rows="5" bind:value={primary}></textarea></label>
      {:else}
        <label>{editing.kind === "section" ? "Section title" : editing.kind === "header" ? "Full name" : "Title or name"}<input required bind:value={primary}/></label>
      {/if}
      <div class="parts">
        {#each Object.keys(values) as key}
          <label>{labels[key]}<input bind:value={values[key]}/></label>
        {/each}
      </div>
      {#if error}<p class="err" role="alert">{error}</p>{/if}
      <footer>
        <button type="button" disabled={busy} onclick={() => dialog.close()}>Cancel</button>
        <button class="primary" disabled={busy || !primary.trim()}>Save changes</button>
      </footer>
    </form>
  {/if}
</dialog>

<aside aria-label="Résumé builder">
  <div class="row tabs">
    <button class:active={!design} onclick={() => (design = false)}>Content</button>
    <button class:active={design} onclick={() => (design = true)}>Design</button>
    <button disabled={!draft?.undo || busy} onclick={() => change("history.undo")}>Undo</button>
    <button disabled={!draft?.redo || busy} onclick={() => change("history.redo")}>Redo</button>
  </div>
  {#if error}<p class="err" role="alert">{error}</p>{/if}
  {#if notice}<p role="status">{notice}</p>{/if}
  {#if comparison && compared === fingerprint()}<DraftComparison preview={comparison} />{/if}
  {#if hasPendingChanges()}
    <div class="row pending" role="status">
      <span>Unapplied changes</span>
      <button disabled={busy} onclick={compare}>Preview changes</button>
      <button class="primary" disabled={busy} onclick={save}>Apply all</button>
      <button disabled={busy} onclick={discardChanges}>Discard</button>
    </div>
  {/if}
  {#snippet fieldEditor(extras: Extra[])}
    {#each extras as field, k}
      <div class="row">
        <input aria-label="Field label" placeholder="Label" bind:value={field.label} /><input
          aria-label="Field value"
          placeholder={field.role === "skills" ? "Skill IDs" : "Value"}
          bind:value={field.value}
        /><button aria-label="Remove field" onclick={() => extras.splice(k, 1)}>×</button>
      </div>
      <div class="row">
        <select aria-label="Field meaning" bind:value={field.role}>
          {#each ["", "date", "skills", "authors", "venue", "year", "url", "keywords"] as role}<option
              value={role}>{role || "Plain text"}</option
            >{/each}
        </select>
        <label><input type="checkbox" bind:checked={field.hidden} /> Private</label>
      </div>
      {#if field.role === "skills"}
        <select
          aria-label="Link a skill"
          value=""
          onchange={(ev) => {
            const id = ev.currentTarget.value;
            if (id)
              field.value = [
                ...new Set([
                  ...(field.value || "")
                    .split(",")
                    .map((v) => v.trim())
                    .filter(Boolean),
                  id,
                ]),
              ].join(", ");
            ev.currentTarget.value = "";
          }}
        >
          <option value="">Link a skill…</option>
          {#each available.filter((e) => e.preset === "skill") as skill}<option value={skill.id}
              >{name(skill)}</option
            >{/each}
        </select>
      {/if}
    {/each}
    <button onclick={() => extras.push({ label: "", value: "", hidden: false, role: "" })}>Add field</button>
  {/snippet}
  {#if draft}
    <fieldset disabled={busy}>
      {#if shared}
        <strong>Update linked library entry</strong>
        <p>Changes apply to every linked résumé. Undo in this panel only affects the current draft.</p>
        <label>Title<input bind:value={libraryName} /></label>
        {#if shared.id.startsWith("custom/") && shared.preset !== "summary"}
          <label>Organization<input bind:value={shared.data.organization} /></label>
          <label>Date<input bind:value={shared.data.date} /></label>
        {/if}
        {#if shared.id !== "profile"}
          <label>Tags<input placeholder="Comma separated" bind:value={tags} /></label>
          <label><input type="checkbox" bind:checked={excluded} /> Exclude from all résumés</label>
        {/if}
        {#if !shared.id.startsWith("custom/") && shared.id !== "profile"}
          <label>Portfolio description<textarea bind:value={shared.description}></textarea></label>
          <small>Public when this entry is included on the portfolio. Notes stay private.</small>
        {/if}
        {@render fieldEditor(shared.fields)}
        <button class="primary" disabled={!libraryName.trim()} onclick={saveShared}>Update library</button>
        <button
          onclick={() => { shared = undefined; }}>Cancel</button
        >
      {:else if design}
        <label
          >Style<select
            value={draft.outline.style.name}
            onchange={(e) => {
              const s = styles.find((s) => s.name === e.currentTarget.value);
              if (draft && s) {
                draft.outline.style = { ...s };
                save();
              }
            }}
          >
            {#if !styles.some((s) => s.name === draft?.outline.style.name)}<option
                >{draft.outline.style.name}</option
              >{/if}
            {#each styles as s}<option>{s.name}</option>{/each}
          </select></label
        >
        <label>Accent<input type="color" bind:value={draft.outline.style.color} /></label>
        <label><input type="checkbox" bind:checked={draft.outline.style.serif} /> Serif type</label>
        <label
          ><input type="checkbox" bind:checked={draft.outline.style.centered} /> Center contact information</label
        >
        <label><input type="checkbox" bind:checked={draft.outline.style.rule} /> Underline headings</label>
        <label><input type="checkbox" bind:checked={draft.outline.style.uppercase} /> Uppercase headings</label>
        <details>
          <summary>Customize typography and spacing</summary>
          <label
            >Body size<input
              type="number"
              min="7"
              max="18"
              step=".5"
              bind:value={draft.outline.style.size}
            /></label
          >
          <label
            >Name size<input type="number" min="10" max="48" bind:value={draft.outline.style.name_size} /></label
          >
          <label
            >Margins (pt)<input type="number" min="12" max="108" bind:value={draft.outline.style.margin} /></label
          >
          <label
            >Section spacing<input type="number" min="0" max="40" bind:value={draft.outline.style.gap} /></label
          >
          <label
            >Leading<input
              type="number"
              min="0"
              max="16"
              step=".5"
              bind:value={draft.outline.style.leading}
            /></label
          >
          <label
            >Indentation<input type="number" min="0" max="50" bind:value={draft.outline.style.indent} /></label
          >
          <label
            >Marker<select bind:value={draft.outline.style.marker}
              >{#each ["•", "–", "▪", "·"] as m}<option>{m}</option>{/each}</select
            ></label
          >
        </details>
        <button class="primary" onclick={save}>Apply design</button>
        <details>
          <summary>Save this style</summary>
          <label>Style name<input bind:value={presetName} /></label>
          <button
            disabled={!presetName.trim() || styles.some((s) => s.name === presetName.trim())}
            onclick={() =>
              change("preset.save", {
                kind: "style",
                name: presetName.trim(),
                style: $state.snapshot(draft?.outline.style),
              })}>Save style</button
          >
        </details>
        <button
          onclick={() => {
            if (draft) {
              const s = styles.find((s) => s.name === draft?.outline.style.name);
              if (s) draft.outline.style = { ...s };
              save();
            }
          }}>Reset style</button
        >
      {:else}
        {#each draft.outline.sections as s, i (s.id)}
          <section class:expanded={s.id === active}>
            <div class="row">
              <button
                class="title"
                draggable="true"
                ondragstart={() => (drag = i)}
                ondragover={(e) => e.preventDefault()}
                ondrop={() => {
                  if (draft) {
                    move(draft.outline.sections, drag, i);
                    drag = -1;
                    save();
                  }
                }}
                aria-expanded={s.id === active}
                onclick={() => {
                  active = active === s.id ? "" : s.id;
                  selected = "";
                  source = "";
                  query = "";
                  fields = {};
                  extras = [];
                  text = "";
                }}>{s.id === active ? "▾" : "▸"} {s.title} {s.hidden ? "(hidden)" : ""}</button
              >
              <button
                aria-label={"Move " + s.title + " up"}
                disabled={!i}
                onclick={() => {
                  if (draft) {
                    move(draft.outline.sections, i, i - 1);
                    save();
                  }
                }}>↑</button
              >
              <button
                aria-label={"Move " + s.title + " down"}
                disabled={i === draft.outline.sections.length - 1}
                onclick={() => {
                  if (draft) {
                    move(draft.outline.sections, i, i + 1);
                    save();
                  }
                }}>↓</button
              >
            </div>
            {#if active === s.id}
              <div class="inner">
                {#each s.placements as x, j (x.id)}
                  {@const e = get(x.source)}
                  {@const hidden = draft.selection.presentation.hidden ?? []}
                  {@const hiddenId = hidden.includes(x.source.split(":")[0]) ? x.source.split(":")[0] : hidden.includes(x.source) ? x.source : null}
                  <div class="row">
                    <button
                      class="entry"
                      onclick={() => {
                        selected = selected === x.id ? "" : x.id;
                        text = "";
                      }}
                      >{hiddenId ? "(hidden) " : ""}{draft.selection.presentation.fields?.[x.source + "/institution"] ?? wording[x.source] ??
                        (x.source.includes(":")
                          ? (e?.bullets.find((b) => b.id === x.source)?.text ?? "Unavailable bullet")
                          : name(e))}</button
                    >
                    <button
                      aria-label="Move entry up"
                      disabled={!j}
                      onclick={() => {
                        move(s.placements, j, j - 1);
                        save();
                      }}>↑</button
                    >
                    <button
                      aria-label="Move entry down"
                      disabled={j === s.placements.length - 1}
                      onclick={() => {
                        move(s.placements, j, j + 1);
                        save();
                      }}>↓</button
                    >
                  </div>
                  {#if selected === x.id}
                    {@const key = x.source === "profile" ? "profile/summary" : x.source}
                    <label
                      >Résumé wording<textarea
                        placeholder={x.source.includes(":")
                          ? e?.bullets.find((b) => b.id === x.source)?.text
                          : x.source === "profile"
                            ? e?.data.summary
                            : name(e)}
                        bind:value={wording[key]}
                      ></textarea></label
                    >
                    <small>Clear to use the linked wording.</small>
                    {#if e && !x.source.includes(":")}<button onclick={() => editShared(e)}
                        >Edit linked library entry…</button
                      >{/if}
                    <label
                      >Arrangement<select bind:value={x.arrangement}
                        >{#each modes as m}<option value={m}>{m || "Automatic"}</option>{/each}</select
                      ></label
                    >
                    <label><input type="checkbox" bind:checked={x.manual} /> Keep when refitting</label>
                    {#if e && !x.source.includes(":")}
                      {#each x.bullets as bid, index}
                        <div class="row">
                          <span class="picked"
                            >{wording[bid] ??
                              e.bullets.find((b) => b.id === bid)?.text ??
                              "Unavailable bullet"}</span
                          >
                          <button
                            aria-label="Move bullet up"
                            disabled={!index}
                            onclick={() => {
                              move(x.bullets, index, index - 1);
                              x.manual = true;
                              save();
                            }}>↑</button
                          >
                          <button
                            aria-label="Move bullet down"
                            disabled={index === x.bullets.length - 1}
                            onclick={() => {
                              move(x.bullets, index, index + 1);
                              x.manual = true;
                              save();
                            }}>↓</button
                          >
                        </div>
                      {/each}
                      <details>
                        <summary>Choose bullets</summary>
                        {#each e.bullets.filter((b) => !b.exclude) as b}
                          <label class="bullet"
                            ><input
                              type="checkbox"
                              value={b.id}
                              bind:group={x.bullets}
                              onchange={() => (x.manual = true)}
                            />{draft.selection.presentation.text[b.id] ?? b.text}</label
                          >
                        {/each}
                      </details>
                      {#if !["profile", "skill"].includes(e.preset)}
                        <textarea placeholder="New library bullet" aria-label="New bullet" bind:value={text}
                        ></textarea>
                        <button
                          disabled={!text.trim()}
                          onclick={() =>
                            change("bullet.create", {
                              entity_id: e.id,
                              section_id: s.id,
                              placement_id: x.id,
                              text,
                            })}>Add bullet</button
                        >
                      {/if}
                    {/if}
                    <div class="row">
                      <button class="primary" onclick={save}>Apply</button><button
                        onclick={() => {
                          s.placements.splice(j, 1);
                          save();
                        }}>Remove placement</button
                      >
                      {#if hiddenId}
                        <button onclick={() => change("selection.patch", { unhide: [hiddenId] })}>Unhide on résumé</button>
                      {:else}
                        <button onclick={() => change("selection.patch", { exclude: [x.source] })}>Exclude from résumé</button>
                      {/if}
                    </div>
                  {/if}
                {/each}
                <details>
                  <summary>+ From library</summary>
                  <input type="search" placeholder="Search skills, entries or bullets" aria-label="Search library evidence"
                    bind:value={query} oninput={() => source = ""} />
                  <select aria-label="Library evidence" bind:value={source} onchange={() => titleOnly = false}>
                    <option value="">{filtered.length ? "Choose evidence…" : "No matches"}</option>
                    {#each filtered as e}<option value={e.id}>{name(e)}</option>
                      {#each e.bullets.filter((b) => !b.exclude) as b}<option value={b.id}>↳ {b.text}</option
                        >{/each}
                    {/each}
                  </select>
                  {#if source && !source.includes(":") && get(source)?.bullets.length}
                    <label><input type="checkbox" bind:checked={titleOnly} /> Title only</label>
                  {/if}
                  <button
                    disabled={!source}
                    onclick={() => change("placement.add", { section_id: active, source, ...(titleOnly ? { bullets: [] } : {}) })}>Add to section</button
                  >
                </details>
                <details>
                  <summary>+ Create entry</summary>
                  <label
                    >Entry type<select bind:value={preset} onchange={() => (fields = {})}>
                      {#each kinds as k}<option value={k.kind}>{k.label}</option>{/each}
                      {#each ["summary", "activity", "service", "volunteering", "presentation", "grant", "membership", "research", "teaching", "achievement", "custom"] as k}<option
                          >{k}</option
                        >{/each}
                    </select></label
                  >
                  {#if preset === "summary"}
                    <label>Summary<textarea rows="4" bind:value={fields.title}></textarea></label>
                  {:else}
                    {#each kinds
                      .find((k) => k.kind === preset)
                      ?.fields.filter((f) => !["github", "website", "linkedin", "notes", "skill_kind"].includes(f.name)) ?? [{ name: "title", label: "Title" }, { name: "organization", label: "Organization" }, { name: "date", label: "Date" }] as f}
                      <label>{f.label}<input bind:value={fields[f.name]} /></label>
                    {/each}
                  {/if}
                  {#if preset !== "profile"}
                    <label>Tags<input placeholder="Comma separated" bind:value={fields.tags} /></label>
                  {/if}
                  {@render fieldEditor(extras)}
                  <details>
                    <summary>Entry presets</summary>
                    {#each saved.filter((item) => item.kind === "entry") as item}
                      <button
                        onclick={() => {
                          preset = item.preset;
                          fields = {};
                          extras = item.fields.map((f) => ({ ...f, value: "" }));
                        }}>Use {item.name}</button
                      >
                    {/each}
                    <label>Preset name<input bind:value={presetName} /></label>
                    <button
                      disabled={!presetName.trim()}
                      onclick={() =>
                        change("preset.save", {
                          name: presetName,
                          kind: "entry",
                          preset,
                          fields: $state.snapshot(extras),
                        })}>Save fields as preset</button
                    >
                  </details>
                  <button class="primary" onclick={submitEntry}>Save to library and add</button>
                </details>
                <details>
                  <summary>Section settings</summary>
                  <label>Heading<input bind:value={s.title} /></label>
                  <label><input type="checkbox" bind:checked={s.hidden} /> Hide section</label>
                  <label><input type="checkbox" bind:checked={s.hide_source} /> Hide bullet attribution</label>
                  <label
                    >Arrangement<select bind:value={s.arrangement}
                      >{#each modes as m}<option value={m}>{m || "Automatic"}</option>{/each}</select
                    ></label
                  >
                  <label><input type="checkbox" bind:checked={s.manual_only} /> Only hand-picked evidence</label>
                  {#if !s.manual_only}
                    <label
                      >Source types<input
                        value={s.sources.join(", ")}
                        onchange={(e) =>
                          (s.sources = e.currentTarget.value
                            .split(",")
                            .map((v) => v.trim())
                            .filter(Boolean))}
                      /></label
                    >
                    <label
                      >Required tags<input
                        value={s.tags.join(", ")}
                        onchange={(e) =>
                          (s.tags = e.currentTarget.value
                            .split(",")
                            .map((v) => v.trim())
                            .filter(Boolean))}
                      /></label
                    >
                    <label
                      >Excluded tags<input
                        value={s.exclude_tags.join(", ")}
                        onchange={(e) =>
                          (s.exclude_tags = e.currentTarget.value
                            .split(",")
                            .map((v) => v.trim())
                            .filter(Boolean))}
                      /></label
                    >
                    <label
                      >Order<select bind:value={s.order}
                        ><option value="">Most recent</option><option value="name">Alphabetical</option><option
                          value="rank">Relevance</option
                        ></select
                      ></label
                    >
                    <label>Priority<input type="number" bind:value={s.priority} /></label>
                    <label>Max entries<input type="number" min="0" bind:value={s.max_entries} /></label>
                    <label>Max bullets<input type="number" min="0" bind:value={s.max_bullets} /></label>
                    <label>Bullets per entry<input type="number" min="0" bind:value={s.per_entry} /></label>
                  {/if}
                  <button class="primary" onclick={save}>Apply settings</button>
                  <button
                    onclick={() => {
                      if (draft) {
                        const copy = $state.snapshot(s);
                        copy.id = crypto.randomUUID();
                        copy.placements = [];
                        copy.title += " copy";
                        draft.outline.sections.splice(i + 1, 0, copy);
                        save();
                      }
                    }}>Duplicate structure</button
                  >
                  <button
                    onclick={() => {
                      if (draft) {
                        draft.outline.sections.splice(i, 1);
                        save();
                      }
                    }}>Remove section</button
                  >
                </details>
              </div>
            {/if}
          </section>
        {/each}
        <div class="row">
          <input placeholder="New section title" aria-label="Section title" bind:value={newSection} /><button
            disabled={!newSection.trim()}
            onclick={addSection}>+ Add</button
          >
        </div>
      {/if}
      <details>
        <summary>Document options</summary>
        <details
          ontoggle={(ev) => {
            if (ev.currentTarget.open) void showExports();
          }}
        >
          <summary>Export history</summary>
          {#each exportsList as item (item.id)}
            <p class="picked">
              <strong>{item.format.toUpperCase()} · {new Date(item.time).toLocaleString()}</strong><br
              />{item.path}<br /><small>SHA-256 {item.sha256}</small>
            </p>
          {:else}<small>No exports recorded.</small>{/each}
        </details>
        {#if entries.some((e) => e.data.exclude)}
          <details>
            <summary>Excluded library entries</summary>
            {#each entries.filter((e) => e.data.exclude) as e}
              <button onclick={() => editShared(e)}>{name(e)}</button>
            {/each}
          </details>
        {/if}
        <label
          >Page target (0 for unlimited)<input
            type="number"
            min="0"
            bind:value={draft.selection.page_target}
          /></label
        >
        <button onclick={save}>Update target</button>
          <details>
            <summary>Refresh automatic picks</summary>
            <p>
              Refill keeps current choices and adds evidence that fits. A fresh build replaces automatic picks
              and keeps manual placements, exclusions and wording.
            </p>
            {#if draft.selection.confirmed_skills}
              <label
                ><input type="checkbox" bind:checked={generalSkills} /> Allow general skills</label
              >
            {/if}
            <PackingOptions bind:choices={packing} disabled={busy} />
            <button disabled={packing.fill_strategy === "none"} onclick={() => refresh(false)}>Refill available space</button>
            <button onclick={() => refresh(true)}>Rebuild automatic picks</button>
          </details>
        {#if draft.selection.presentation.file_kind !== "docx"}
          <button disabled={!draft.selection.page_target} onclick={fit}>Fit to target</button>
        {/if}
        {#if preview && !hasPendingChanges()}
          <p>{preview.page_count} pages after removing {preview.removed.length} items</p>
          {#each preview.removed as id}<p>
              {get(id)?.bullets.find((b) => b.id === id)?.text ?? name(get(id))}
            </p>{/each}
          <button
            onclick={() => change("resume.refit", { apply: true })}>Apply fit</button
          >
        {/if}
        <button onclick={() => change("resume.duplicate")}>Duplicate résumé</button>
        <label>Starter name<input bind:value={presetName} /></label>
        <button
          disabled={!presetName.trim()}
          onclick={() =>
            change("preset.save", {
              name: presetName,
              kind: "starter",
              outline: $state.snapshot(draft?.outline),
              pages: draft?.selection.page_target,
            })}>Save as starter</button
        >
        <details>
          <summary>Merge another starter</summary>
          <p>Adds missing sections and applies its design. Keeps current entries.</p>
          {#each starterOptions as p}
            <button
              onclick={() => {
                if (draft) {
                  draft.outline.style = { ...p.outline.style };
                  for (const s of p.outline.sections) {
                    if (!draft.outline.sections.some((x) => x.title === s.title))
                      draft.outline.sections.push({ ...s, id: crypto.randomUUID() });
                  }
                  save();
                }
              }}>Merge {p.name}</button
            >
          {/each}
        </details>
        {#if saved.length}<details>
            <summary>Manage saved presets</summary>
            {#each saved as p}<button onclick={() => change("preset.delete", { id: p.id })}
                >Delete {p.kind} · {p.name}</button
              >{/each}
          </details>{/if}
      </details>
    </fieldset>
  {:else}<p>Loading outline…</p>{/if}
</aside>

<style>
  dialog { width:min(36rem,95vw); max-height:90vh; border:1px solid var(--line); border-radius:10px; background:var(--panel); color:var(--ink) }
  dialog::backdrop { background:rgb(28 36 33 / 45%) }
  form, .parts { display:grid; gap:.7rem }
  .parts { grid-template-columns:repeat(2,minmax(0,1fr)) }
  dialog p, dialog h2 { margin:0 }
  footer { display:flex; justify-content:end; gap:.5rem }
  .pending {
    position: sticky;
    top: 0;
    z-index: 1;
    flex-wrap: wrap;
    background: var(--panel);
    padding: .4rem 0;
    border-bottom: 1px solid var(--line);
  }
  .pending span { flex: 1 }
  aside {
    position: sticky;
    top: 4.5rem;
    max-height: calc(100vh - 5rem);
    overflow: auto;
    min-width: 0;
    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: 12px;
    padding: 0.8rem;
    font-size: 0.89rem;
  }
  fieldset,
  .inner,
  details[open] {
    display: grid;
    gap: 0.55rem;
    min-width: 0;
    margin: 0;
    border: none;
    padding: 0;
  }
  .inner {
    padding: 0.5rem 0.25rem 0.7rem;
  }
  .row,
  .tabs {
    display: flex;
    align-items: center;
    gap: 0.3rem;
    min-width: 0;
  }
  .tabs {
    margin-bottom: 0.65rem;
    padding-bottom: 0.65rem;
    border-bottom: 1px solid var(--line);
  }
  button {
    font-size: 0.83rem;
    padding: 0.38rem 0.48rem;
    white-space: normal;
  }
  .row input,
  .entry,
  .title {
    min-width: 0;
    flex: 1;
    text-align: left;
  }
  .entry,
  .title {
    border: 0;
    background: transparent;
    overflow-wrap: anywhere;
  }
  .title {
    font-weight: 650;
    font-size: 0.95rem;
    cursor: grab;
  }
  .entry:hover,
  .active,
  .expanded .title {
    color: var(--accent);
    background: color-mix(in srgb, var(--accent) 7%, var(--panel));
  }
  summary {
    font-weight: 600;
    color: var(--accent);
    cursor: pointer;
    padding: 0.35rem 0;
  }
  label {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    justify-content: space-between;
  }
  input,
  select,
  textarea {
    min-width: 0;
    max-width: 100%;
    width: 100%;
    font-size: 0.88rem;
    padding: 0.45rem;
  }
  label input:not([type="checkbox"]),
  label select {
    width: 55%;
  }
  input[type="checkbox"] {
    width: auto;
  }
  label:has([type="checkbox"]) {
    justify-content: flex-start;
  }
  .picked {
    overflow-wrap: anywhere;
    flex: 1;
    font-size: 0.83rem;
  }
  .bullet {
    align-items: flex-start;
    line-height: 1.35;
  }
  section {
    border-bottom: 1px solid var(--line);
    padding-bottom: 0.4rem;
  }
  @media (max-width: 880px) {
    aside {
      position: static;
      max-height: 50vh;
    }
  }
</style>
