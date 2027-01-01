<script lang="ts">
  import { primary, type Entry } from "$lib/api";
  import { fold, skillMatches } from "$lib/text";
  import { changes } from "$lib/changes.svelte";
  import { searchTerms, type LibraryRow } from "$lib/library.svelte";
  import type { EntryForm } from "$lib/entryForm";
  let {
    draft = $bindable(),
    entries,
    rows,
    selected,
  }: {
    draft: EntryForm;
    entries: Entry[];
    rows: LibraryRow[];
    selected?: Entry;
  } = $props();
  let search: HTMLInputElement;
  let results = $state<HTMLDivElement>();
  const term = $derived(fold(draft.skill));
  const terms = $derived(searchTerms(draft.related));
  const names = (s: Entry) =>
    [
      primary(s),
      ...(Array.isArray(s.data.aliases) ? s.data.aliases.map(String) : []),
    ].map(fold);
  const skills = $derived(entries.filter((e) => e.preset === "skill"));
  const matches = $derived(skillMatches(entries, draft.skill));
  const suggestions = $derived(
    matches.length
      ? matches
      : skills.filter((e) => names(e).some((n) => n.includes(term))),
  );
  const linked = $derived(
    draft.linked
      .map((id) => entries.find((e) => e.id === id))
      .filter((e): e is Entry => !!e),
  );
  const evidence = $derived.by(() => {
    const excluded = new Set(draft.linked);
    const counts = new Map<string, number>();
    const candidates = rows
      .filter(({ entry, searchable }) =>
        entry.preset !== "skill" &&
        entry.id !== selected?.id &&
        !excluded.has(entry.id) &&
        terms.every((t) => searchable.includes(t) || entry.id.toLowerCase().includes(t)),
      )
      .map(({ entry, title, subtitle, label, period }) => {
        const caption = [label, subtitle, period].filter(Boolean).join(" · ");
        const key = title + " · " + caption;
        counts.set(key, (counts.get(key) ?? 0) + 1);
        return { entry, title, caption, key };
      });
    return candidates.map((item) => ({
      ...item,
      duplicate: (counts.get(item.key) ?? 0) > 1,
    }));
  });
  const support = $derived(linked.filter((e) => e.preset !== "skill"));
  function link(e: Entry) {
    if (!draft.linked.includes(e.id)) {
      draft.linked.push(e.id);
      changes.dirty = true;
    }
    if (e.preset === "skill") draft.skill = "";
    else {
      draft.related = "";
      search.focus();
    }
  }
  function create() {
    if (!term || matches.length) return;
    if (!draft.names.some((n) => fold(n) === term))
      draft.names.push(draft.skill.trim());
    draft.skill = "";
    changes.dirty = true;
  }
  function navigate(event: KeyboardEvent) {
    if (event.isComposing) return;
    if (event.key === "Enter" && event.target === search) {
      event.preventDefault();
      if (terms.length && evidence.length === 1) link(evidence[0].entry);
    } else if (event.key === "Escape" && draft.related) {
      event.preventDefault();
      draft.related = "";
      search.focus();
    } else if (results && (event.key === "ArrowDown" || event.key === "ArrowUp")) {
      event.preventDefault();
      const buttons = Array.from(results.querySelectorAll("button"));
      const current = buttons.findIndex((button) => button === event.target);
      const next = event.key === "ArrowDown" ? current + 1
        : current === -1 ? buttons.length - 1 : current - 1;
      (buttons[next] ?? search).focus();
    }
  }
</script>

{#snippet association(entry: Entry)}
  <button
    type="button"
    class="pill"
    aria-label={"Unlink " + primary(entry)}
    title={"Unlink " + primary(entry)}
    onclick={() => {
      draft.linked = draft.linked.filter((id) => id !== entry.id);
      changes.dirty = true;
    }}>{primary(entry)} <span aria-hidden="true">×</span></button
  >
{/snippet}

{#if draft.kind !== "skill"}
  <div class="stack">
    <label
      >Skills<input
        placeholder="Find or create a skill"
        autocomplete="off"
        bind:value={draft.skill}
        onkeydown={(e) => {
          if (e.key === "Enter" && !e.isComposing) {
            e.preventDefault();
            if (matches.length === 1) link(matches[0]);
          }
        }}
      /></label
    >
    {#if term}
      <div class="results">
        {#if matches.length > 1}<p role="status">
            Choose which skill you mean.
          </p>{/if}
        {#each suggestions as s}
          <button
            type="button"
            disabled={draft.linked.includes(s.id)}
            onclick={() => link(s)}
          >
            {primary(s)}
            {#if draft.linked.includes(s.id)}
              · Linked{/if}
            {#if matches.length > 1 || suggestions.filter((x) => primary(x) === primary(s)).length > 1}<small
                >{s.id}</small
              >{/if}
          </button>
        {/each}
        {#if !matches.length}<button type="button" class="text" onclick={create}
            >Create “{draft.skill.trim()}”</button
          >{/if}
      </div>
    {/if}
    {#if linked.some((e) => e.preset === "skill") || draft.names.length}
      <div class="row">
        {#each linked.filter((e) => e.preset === "skill") as entry}{@render association(
            entry,
          )}{/each}
        {#each draft.names as name, i}
          <button
            class="pill"
            aria-label={"Remove " + name}
            type="button"
            onclick={() => {
              draft.names.splice(i, 1);
              changes.dirty = true;
            }}>{name} <span aria-hidden="true">×</span></button
          >
        {/each}
      </div>
    {/if}
  </div>
{/if}
<div class="stack">
  <label>
    {draft.kind === "skill" ? "Used in" : "Related entries"}
    <input
      type="search"
      aria-label={draft.kind === "skill" ? "Used in" : "Find related entries"}
      placeholder="Find related entries"
      autocomplete="off"
      bind:this={search}
      bind:value={draft.related}
      oninput={(event) => event.stopPropagation()}
      onkeydown={navigate}
    />
  </label>
  {#if terms.length}
    <div class="results" bind:this={results}>
      {#each evidence as row (row.entry.id)}
        <button type="button" onkeydown={navigate} onclick={() => link(row.entry)}>
          {row.title}
          <small>{row.caption}{row.duplicate ? " · " + row.entry.id.slice(-8) : ""}</small>
        </button>
      {:else}
        <p role="status" class="muted">No matching entries</p>
      {/each}
    </div>
  {/if}
  {#if support.length}
    <div class="row">
      {#each support as e}{@render association(e)}{/each}
    </div>
  {/if}
</div>

<style>
  .results {
    display: grid;
    grid-auto-rows: max-content;
    grid-template-columns: minmax(0, 1fr);
    max-height: min(16rem, 35dvh);
    overflow: auto;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--panel);
    padding: 3px;
    scroll-padding: 3px;
  }
  .results button {
    border: none;
    text-align: left;
    overflow-wrap: anywhere;
  }
  .results button:focus-visible {
    background: var(--selected);
    outline-offset: -2px;
  }
  .results p {
    padding: 0.55rem 0.85rem;
  }
  small {
    display: block;
    color: var(--ink-muted);
  }
  .pill {
    font-size: 0.92rem;
    padding: 0.23rem 0.58rem;
    min-height: 2rem;
    background: var(--paper-2);
  }
  .pill:hover {
    background: var(--selected);
  }
  span {
    margin-left: 0.25rem;
    color: var(--accent);
  }
</style>
