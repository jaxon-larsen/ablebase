<script lang="ts">
  import { onMount, tick } from "svelte";
  import {
    api,
    primary,
    type Entry,
    type Library,
    type Bullet,
  } from "$lib/api";
  import { ask, canLeave, changes } from "$lib/changes.svelte";
  import { initForm, entryPatch } from "$lib/entryForm";
  import { getInitialLibrary, getView, indexLibrary } from "$lib/library.svelte";
  import LibraryBrowser from "$lib/components/LibraryBrowser.svelte";
  import EntryFacts from "$lib/components/EntryFacts.svelte";
  import EntryFields from "$lib/components/EntryFields.svelte";
  import EntryBullets from "$lib/components/EntryBullets.svelte";
  import EntryConnections from "$lib/components/EntryConnections.svelte";
  import EntryPublication from "$lib/components/EntryPublication.svelte";
  let editor: HTMLDialogElement;
  const empty: Library = { entries: [], kinds: [], links: [] };
  const initial = getInitialLibrary()();
  const view = getView()();
  // Library data is immutable between reads. Only the form needs deep reactivity.
  let library = $state.raw<Library>(initial ?? empty);
  const index = $derived(indexLibrary(library));
  let loaded = $state(!!initial),
    error = $state(""),
    note = $state("");
  let selected = $state<Entry>(),
    action = $state<Bullet | "new">();
  let draft = $state(initForm(empty));
  let initialKind = "experience";
  const descriptor = $derived(library.kinds.find((d) => d.kind === draft.kind));
  const hidden = $derived(
    descriptor?.fields
      .filter(
        (f) =>
          [
            "notes",
            "employment_type",
            "credential_id",
            "expires",
            "pub_type",
            "coauthors",
            "years",
            "started",
            "skill_kind",
            "category",
            "aliases",
            "needs_context",
          ].includes(f.name) ||
          (draft.kind === "class" && f.name === "institution"),
      )
      .filter((f) => draft.values[f.name])
      .map((f) => f.label.split(" (")[0]) ?? [],
  );
  async function load() {
    error = "";
    try {
      library = await api("entry.list");
      loaded = true;
    } catch (e) {
      loaded = false;
      error = String(e);
    }
  }
  onMount(() => {
    if (!loaded) void load();
  });
  async function edit(
    entry?: Entry,
    bullet?: Bullet | "new",
    kind = entry?.preset ?? (view.type && view.type !== "profile" ? view.type : "experience"),
  ) {
    if (changes.busy) return;
    changes.dirty = false;
    note = "";
    error = "";
    selected = entry;
    action = bullet;
    initialKind = kind;
    const custom = !entry && !library.kinds.some((k) => k.kind === kind);
    draft = initForm(library, entry, custom ? "custom" : kind, bullet);
    if (custom && kind !== "custom") draft.custom = kind;
    await tick();
    if (!editor.open) editor.showModal();
    editor.scrollTop = 0;
    editor
      .querySelector<HTMLElement>(
        bullet
          ? "textarea"
          : entry
            ? "input:not(:disabled),textarea"
            : "select",
      )
      ?.focus();
  }
  function close() {
    editor.close();
    changes.dirty = false;
    error = "";
  }
  async function cancel() {
    if (await canLeave()) close();
  }
  async function run(operation: () => Promise<unknown>, message: string) {
    if (changes.busy) return;
    changes.busy = true;
    error = "";
    try {
      await operation();
      close();
      note = message;
      await load();
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    } finally {
      changes.busy = false;
    }
  }
  async function save() {
    try {
      if (draft.skill.trim())
        throw Error("Select a skill or confirm its creation first.");
      const data = entryPatch(library, draft, selected, !!action);
      if (selected && Object.keys(data).length === 1) {
        close();
        return;
      }
      await run(
        () => api(selected ? "entry.update" : "entry.create", data),
        action
          ? draft.bullets.length > 1
            ? "Bullets saved"
            : "Bullet saved"
          : "Entry saved",
      );
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    }
  }
  async function deletion(name: string, bullets: Bullet[], links?: number) {
    error = "";
    changes.busy = true;
    let variants = 0;
    try {
      for (const b of bullets) {
        const detail = await api("entry.get", { entry_id: b.id });
        variants += Object.keys(detail.variants ?? {}).length;
      }
    } catch (e) {
      error = String(e);
      return false;
    } finally {
      changes.busy = false;
    }
    const counts = [
      links && links + " link" + (links === 1 ? "" : "s"),
      links !== undefined &&
        bullets.length &&
        bullets.length + " bullet" + (bullets.length === 1 ? "" : "s"),
      variants &&
        variants + " wording alternative" + (variants === 1 ? "" : "s"),
    ].filter(Boolean);
    return ask(
      "Delete " +
        name +
        "? " +
        (counts.length ? "Also removes " + counts.join(", ") + ". " : "") +
        "Saved résumés keep their wording.",
    );
  }
  async function removeBullet(i: number) {
    const b = draft.bullets[i];
    if (b.id && selected) {
      const original = selected.bullets.find((x) => x.id === b.id);
      if (!original || !(await deletion("this bullet", [original]))) return;
      if (action) {
        await run(
          () => api("entry.delete", { entry_id: b.id }),
          "Bullet deleted",
        );
        return;
      }
      draft.removed.push(b.id);
    }
    draft.bullets.splice(i, 1);
    changes.dirty = true;
  }
  async function removeEntry() {
    const e = selected;
    if (
      e &&
      (await canLeave()) &&
      (await deletion(primary(e), e.bullets, draft.originalLinks.length))
    ) {
      await run(() => api("entry.delete", { entry_id: e.id }), "Entry deleted");
    }
  }
</script>

{#if note}<p class="notice" role="status">{note}</p>{/if}
{#if loaded}
  <LibraryBrowser {index} {edit} />
{:else if error}
  <p role="alert" class="err">{error}</p>
  <button onclick={load}>Retry</button>
{:else}<p role="status" class="muted">Loading library…</p>{/if}

<dialog
  class:direct={!!action}
  bind:this={editor}
  aria-labelledby="entry-name"
  oncancel={(e) => {
    e.preventDefault();
    void cancel();
  }}
>
  <form
    oninput={() => {
      changes.dirty = true;
      error = "";
    }}
    onsubmit={(e) => {
      e.preventDefault();
      void save();
    }}
  >
    <header class="row">
      <h2 id="entry-name">{selected ? primary(selected) : "New entry"}</h2>
      {#if selected && !action}<span class="muted"
          >{descriptor?.label ?? draft.kind}</span
        >{/if}
      <button
        type="button"
        class="text"
        disabled={changes.busy}
        onclick={cancel}>Close</button
      >
    </header>
    <fieldset disabled={changes.busy} class="body stack">
      {#if !action}
        {#if !selected}
          <div class="fields">
            <label
              >Entry type<select
                value={draft.kind}
                oninput={(e) => e.stopPropagation()}
                onchange={async (e) => {
                  const next = e.currentTarget.value;
                  e.currentTarget.value = draft.kind;
                  if (await canLeave()) await edit(undefined, undefined, next);
                }}
              >
                {#each library.kinds as k}<option
                    value={k.kind}
                    disabled={k.kind === "profile" &&
                      library.entries.some((e) => e.id === "profile")}
                    >{k.label}</option
                  >{/each}
                <option value="custom">Custom</option>
              </select></label
            >
            {#if !descriptor}<label
                >Custom type<input required bind:value={draft.custom} /></label
              >{/if}
          </div>
        {/if}
        <EntryFacts bind:draft {descriptor} />
      {/if}
      <div
        class:empty-actions={!action &&
          !draft.bullets.length &&
          !draft.rows.length}
      >
        {#if descriptor?.has_bullets ?? true}
          <EntryBullets
            bind:bullets={draft.bullets}
            direct={!!action}
            custom={!descriptor}
            parentHidden={!draft.portfolio}
            remove={removeBullet}
          />
        {/if}
        {#if !action}
          <EntryFields
            bind:rows={draft.rows}
            parentHidden={draft.kind !== "profile" && !draft.portfolio}
            kind={draft.kind}
            custom={!descriptor}
          />
        {/if}
      </div>
      {#if !action}
        <EntryConnections bind:draft entries={library.entries} rows={index.rows} {selected} />
        {#if draft.kind !== "profile"}
          <div class="fields">
            <label
              >Tags<input
                bind:value={draft.values.tags}
                placeholder="Separate with commas"
              /></label
            >
            <label
              >Job keywords<input
                bind:value={draft.values.keywords}
                placeholder="Separate with commas"
              /></label
            >
          </div>
        {/if}
        <EntryPublication
          bind:draft
          custom={!descriptor}
          {descriptor}
          {hidden}
          entries={library.entries}
        />
      {/if}
    </fieldset>
    <footer>
      {#if error}<p role="alert" class="err">{error}</p>{/if}
      <fieldset class="row" disabled={changes.busy}>
        {#if selected && !action && draft.kind !== "profile"}<button
            type="button"
            class="text danger"
            onclick={removeEntry}>Delete entry</button
          >{/if}
        <button
          type="button"
          class="text reset"
          disabled={!changes.dirty}
          onclick={async () => {
            if (await canLeave()) await edit(selected, action, initialKind);
          }}>Reset</button
        >
        <button class="primary"
          >{action
            ? draft.bullets.length > 1
              ? "Save bullets"
              : "Save bullet"
            : "Save entry"}</button
        >
      </fieldset>
    </footer>
  </form>
</dialog>

<style>
  dialog {
    width: 46rem;
    max-width: 95vw;
    padding: 0;
    scroll-padding: 5rem 0;
  }
  dialog.direct {
    width: 37rem;
  }
  header,
  footer {
    position: sticky;
    background: var(--paper);
    padding: 1rem 1.65rem;
    z-index: 1;
  }
  header {
    top: 0;
    border-bottom: 1px solid var(--line);
  }
  h2 {
    flex: 1;
    min-width: 0;
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    overflow: hidden;
  }
  footer {
    bottom: 0;
    border-top: 1px solid var(--line);
  }
  .reset {
    margin-left: auto;
  }
  .body {
    padding: 1.35rem 1.65rem;
    gap: 1rem;
  }
  .body :global(details) {
    padding-bottom: 0;
  }
  .body > div:not(.fields) {
    display: grid;
    gap: 0.7rem;
    min-width: 0;
  }
  .body > div.empty-actions:not(.fields) {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem;
    margin: -0.45rem 0 -0.45rem -0.45rem;
  }
  .body :global(.stack) {
    gap: 0.55rem;
  }
  .err {
    max-height: 20vh;
    overflow: auto;
    margin-bottom: 0.6rem;
  }
  .notice {
    color: var(--accent);
    margin: 0 0 0.6rem;
  }
  @media (max-width: 560px) {
    header,
    footer,
    .body {
      padding: 0.85rem;
    }
    footer .row {
      gap: 0.15rem;
    }
    footer button {
      padding-inline: 0.5rem;
    }
    header .muted {
      display: none;
    }
  }
</style>
