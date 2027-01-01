<script lang="ts">
  import { onMount, tick } from "svelte";
  import {
    api,
    type Fields,
    type Params,
    type Placement,
    type Preview,
    type Source,
  } from "$lib/api";
  import { changes, ask } from "$lib/changes.svelte";
  import Share from "./Share.svelte";
  import { eventDates } from "$lib/text";

  let {
    item,
    section,
    parent,
    kind,
    save,
    cancel,
    invalidate,
    draft,
    done,
    included,
    inline = $bindable(),
  }: {
    inline?: { text: string };
    included?: import("svelte").Snippet;
    item?: Placement;
    section: string;
    parent?: string;
    kind: string;
    draft: Preview;
    save: (edit: Params, preview: boolean) => Promise<boolean>;
    cancel: () => void;
    invalidate: () => void;
    done: () => Promise<void>;
  } = $props();
  const titles: Fields = {
    full_name: "Full name",
    email: "Email",
    phone: "Phone",
    location: "Location",
    headline: "Headline",
    title: "Title",
    organization: "Organization",
    gpa: "GPA",
    project_type: "Project type",
    graduation: "Graduation date",
    semester: "Semester",
    text: "Text",
    name: "Skill name",
  };
  const defaults: Record<string, string[]> = {
    profile: ["full_name", "headline", "email", "phone", "location"],
    role: ["title", "organization", "location", "dates"],
    entry: ["title", "dates"],
    skill_group: ["title"],
    skill: ["name"],
    paragraph: ["text"],
    bullet: ["text"],
  };
  let fields = $state<Fields>({}),
    links = $state<{ key: string; url: string; visible: boolean }[]>([]),
    hidden = $state<string[]>([]),
    extra = $state(""),
    bullets = $state("");
  let source = $state<Source>(),
    sourceError = $state(""),
    sharing = $state<{ placement: Placement; edit: Params }>(),
    input = $state<HTMLTextAreaElement>();
  const profile = $derived(kind === "profile");
  const short = $derived(kind === "paragraph" || kind === "bullet");
  const origin = $derived(
    draft.document.sections
      .flatMap((s) => s.placements)
      .find(
        (row) =>
          row.id === parent || row.children.some((c) => c.id === item?.id),
      ),
  );
  const localId = crypto.randomUUID();
  const duplicate = $derived(
    new Set(links.map((l) => l.key.trim().toLowerCase())).size !== links.length,
  );
  const canShare = $derived(kind !== "skill_group" && !sourceError);
  function start() {
    fields = Object.fromEntries(
      [...new Set([...defaults[kind], ...Object.keys(item?.fields ?? {})])].map(
        (k) => [k, item?.fields[k] ?? ""],
      ),
    );
    const omit = draft.document.hidden_contact ?? [];
    hidden = profile ? omit.filter((k) => !k.startsWith("links.")) : [];
    links = Object.entries(item?.links ?? {}).map(([key, url]) => ({
      key,
      url,
      visible: !profile || !omit.includes("links." + key),
    }));
  }
  start();
  onMount(() => {
    if (!item?.source_id || profile) return;
    void api("entry.get", { entry_id: item.source_id })
      .then((s) => (source = s))
      .catch((e) => (sourceError = String(e)));
  });
  function changed() {
    changes.dirty = true;
    invalidate();
  }
  async function expand() {
    if (inline) fields.text = inline.text;
    inline = undefined;
    await tick();
    input?.focus();
  }
  async function submit(action: "local" | "preview" | "share") {
    if (duplicate) return;
    if (inline) {
      fields.text = inline.text;
      inline = undefined;
    }
    const data = {
      fields: Object.fromEntries(
        Object.entries(fields).filter(
          ([k, v]) => v || item?.fields[k] !== undefined,
        ),
      ),
      links: Object.fromEntries(links.map((l) => [l.key.trim(), l.url.trim()])),
    };
    const children: Placement[] =
      item?.children ??
      bullets
        .split("\n")
        .map((v) => v.trim())
        .filter(Boolean)
        .map((text) => ({
          id: crypto.randomUUID(),
          kind: "bullet",
          fields: { text },
          links: {},
          hidden: false,
          children: [],
          source_id: null,
        }));
    const placement: Placement = {
      ...item,
      id: item?.id ?? localId,
      kind,
      ...data,
      children,
      source_id: item?.source_id ?? null,
      hidden: item?.hidden ?? false,
    };
    const local = {
      id: placement.id,
      kind,
      ...data,
      children: children.map(({ id, kind, fields }) => ({ id, kind, fields })),
    };
    const edit: Params = profile
      ? {
          op: "set_profile",
          ...data,
          hidden_contact: [
            ...hidden,
            ...links
              .filter((l) => !l.visible)
              .map((l) => "links." + l.key.trim()),
          ],
        }
      : item
        ? { op: "update_placement", placement_id: item.id, ...data }
        : parent
          ? { op: "add_child", parent_id: parent, placement: local }
          : { op: "add_placement", section_id: section, placement: local };
    if (action === "share") {
      changed();
      if (await save(edit, true)) sharing = { placement, edit };
      return;
    }
    save(edit, action === "preview");
  }
  async function variant(id: string | null) {
    if (!item) return;
    if (
      changes.dirty &&
      !(await ask("Replace your unsaved wording with this version?"))
    )
      return;
    save(
      { op: "select_variant", placement_id: item.id, variant_id: id },
      false,
    );
  }
  async function returnToText() {
    sharing = undefined;
    await tick();
    input?.focus();
  }
</script>

{#if sharing}
  <Share
    item={sharing.placement}
    pending={sharing.edit}
    {draft}
    {done}
    cancel={returnToText}
  />
{:else}
  <form
    class="stack"
    oninput={changed}
    onsubmit={(e) => {
      e.preventDefault();
      const action = (e.submitter as HTMLButtonElement | null)?.value;
      if (action === "local" || action === "preview" || action === "share")
        submit(action);
    }}
  >
    <h2>
      {profile
        ? "Contact details"
        : (item ? "Edit " : "Add ") + kind.replace("_", " ")}
    </h2>
    {#if origin}<div class="context">
        {origin.fields.title}{origin.fields.organization
          ? " · " + origin.fields.organization
          : ""}
      </div>{/if}
    {#each Object.keys(fields) as key}
      {#if inline && key === "text"}<button type="button" onclick={expand}
          >Edit in panel</button
        >{:else}<div class:contact={profile}>
          <label
            >{key === "dates"
              ? kind === "role" ? "Start and end dates" : eventDates[source?.kind ?? ""] ?? "Dates"
              : titles[key] ?? key.replaceAll("_", " ")}
            {#if key === "text" || key === "details"}
              <textarea
                rows={short ? 5 : 3}
                required={key === "text"}
                bind:this={input}
                bind:value={fields[key]}
              ></textarea>
            {:else}<input
                required={key === "title" || key === "name"}
                bind:value={fields[key]}
              />{/if}
          </label>
          {#if profile}
            <button
              type="button"
              class="text"
              aria-label={(hidden.includes(key) ? "Show " : "Hide ") +
                (titles[key] ?? key)}
              onclick={() => {
                hidden = hidden.includes(key)
                  ? hidden.filter((k) => k !== key)
                  : [...hidden, key];
                changed();
              }}>{hidden.includes(key) ? "Show" : "Hide"}</button
            >
          {/if}
        </div>{/if}
    {/each}
    {#if kind === "bullet" && item?.source_id && source}
      <details open={!!item.variant_id}>
        <summary>Library wording</summary>
        <p>{String(source.data.text)}</p>
        {#if item.variant_id || (inline?.text ?? fields.text) !== source.data.text}<button
            type="button"
            onclick={() => variant(null)}>Use primary wording</button
          >{/if}
        {#each Object.entries(source.variants ?? {}) as [id, text]}
          <div class="variant">
            <p>{text}</p>
            <button
              type="button"
              disabled={id === item.variant_id &&
                (inline?.text ?? fields.text) === text}
              onclick={() => variant(id)}
              >{id === item.variant_id
                ? "Current alternative"
                : "Use alternative"}</button
            >
          </div>
        {/each}
      </details>
    {/if}
    {#if !item && (kind === "role" || kind === "entry")}
      <label
        >Bullets (one per line)<textarea rows="4" bind:value={bullets}
        ></textarea></label
      >
    {/if}
    {#if !short || links.length}
      {#each links as link, i}
        <div class="link">
          <label>Link label<input required bind:value={link.key} /></label>
          <label
            >Link address<input
              required
              placeholder="https://"
              bind:value={link.url}
            /></label
          >
          <div class="row">
            {#if profile}<button
                type="button"
                class="text"
                onclick={() => {
                  link.visible = !link.visible;
                  changed();
                }}>{link.visible ? "Hide link" : "Show link"}</button
              >{/if}
            <button
              type="button"
              class="text"
              onclick={() => {
                links.splice(i, 1);
                changed();
              }}>Remove link</button
            >
          </div>
        </div>
      {/each}
      {#if duplicate}<p role="alert" class="err">
          Give each link a different label.
        </p>{/if}
    {/if}
    <details>
      <summary>Fields and links</summary>
      <div class="row">
        <input
          aria-label="New field label"
          placeholder="Field label"
          bind:value={extra}
        />
        <button
          type="button"
          disabled={!extra.trim() || extra.trim() in fields}
          onclick={() => {
            fields = { ...fields, [extra.trim()]: "" };
            extra = "";
            changed();
          }}>Add field</button
        >
        <button
          type="button"
          onclick={() => {
            links.push({ key: "", url: "", visible: true });
            changed();
          }}>Add link</button
        >
      </div>
    </details>
    {#if sourceError}<p class="err" role="alert">
        Library source unavailable. You can keep this edit on the résumé.
      </p>{/if}
    <div class="row">
      <button
        class="primary"
        value="local"
        disabled={duplicate || (!!inline && !inline.text.trim())}
        >{kind !== "skill_group" ? "Just this résumé" : "Save changes"}</button
      >
      {#if canShare}<button
          value="share"
          disabled={duplicate || (!!inline && !inline.text.trim())}
          >{profile
            ? "Update profile"
            : kind === "paragraph"
              ? "Share as summary"
              : item?.source_id
                ? "Apply to Library"
                : "Add to Library"}</button
        >{/if}
    </div>
    <div class="row">
      <button
        value="preview"
        class="text"
        disabled={duplicate || (!!inline && !inline.text.trim())}
        >Preview changes</button
      >
      <button type="button" class="text" onclick={cancel}>Discard</button>
    </div>
  </form>
  {#if item && ["entry", "role", "skill_group"].includes(kind)}<h3>
      {kind === "skill_group" ? "Skills" : "Bullets"}
    </h3>
    {@render included?.()}{/if}
{/if}

<style>
  .context {
    color: var(--ink-muted);
    font-size: 0.93rem;
    overflow-wrap: anywhere;
  }
  .contact {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    align-items: end;
    gap: 0.4rem;
  }
  .link,
  .variant {
    display: grid;
    gap: 0.5rem;
    padding: 0.65rem 0;
    border-top: 1px solid var(--line);
  }
  p {
    overflow-wrap: anywhere;
  }
  textarea {
    resize: vertical;
  }
</style>
