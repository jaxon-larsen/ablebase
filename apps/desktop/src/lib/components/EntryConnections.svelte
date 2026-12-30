<script lang="ts">
  import { primary, type Entry } from "$lib/api";
  import { fold, skillMatches } from "$lib/text";
  import { changes } from "$lib/changes.svelte";
  import type { EntryForm } from "$lib/entryForm";
  let {
    draft = $bindable(),
    entries,
    selected,
  }: { draft: EntryForm; entries: Entry[]; selected?: Entry } = $props();
  const term = $derived(fold(draft.skill));
  const related = $derived(fold(draft.related));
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
  const evidence = $derived(
    entries.filter(
      (e) =>
        e.preset !== "skill" &&
        e.id !== selected?.id &&
        !draft.linked.includes(e.id) &&
        fold(
          [primary(e), e.preset, e.data.organization, e.data.issuer, e.id].join(
            " ",
          ),
        ).includes(related),
    ),
  );
  const support = $derived(linked.filter((e) => e.preset !== "skill"));
  function link(e: Entry) {
    if (!draft.linked.includes(e.id)) {
      draft.linked.push(e.id);
      changes.dirty = true;
    }
    if (e.preset === "skill") draft.skill = "";
    else draft.related = "";
  }
  function create() {
    if (!term || matches.length) return;
    if (!draft.names.some((n) => fold(n) === term))
      draft.names.push(draft.skill.trim());
    draft.skill = "";
    changes.dirty = true;
  }
  function pick(event: KeyboardEvent, query: string, results: Entry[]) {
    if (event.key === "Enter") {
      event.preventDefault();
      if (query && results.length === 1) link(results[0]);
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
        onkeydown={(e) => pick(e, term, matches)}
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
<details open={draft.kind === "skill" || support.length > 0}>
  <summary
    >{draft.kind === "skill" ? "Supporting evidence" : "Related"}{support.length
      ? " (" + support.length + ")"
      : ""}</summary
  >
  <div class="stack">
    {#if support.length}<div class="row">
        {#each support as e}{@render association(e)}{/each}
      </div>{/if}
    <label
      >Find related entries<input
        bind:value={draft.related}
        onkeydown={(e) => pick(e, related, evidence)}
      /></label
    >
    {#if related}
      <div class="results">
        {#each evidence as e}
          <button type="button" onclick={() => link(e)}
            >{primary(e)} · {String(e.data.organization || e.preset)}<small
              >{e.id}</small
            ></button
          >
        {:else}<p class="muted">No matching entries</p>{/each}
      </div>
    {/if}
  </div>
</details>

<style>
  .results {
    display: grid;
    max-height: 12rem;
    overflow: auto;
    gap: 0.25rem;
    padding: 3px;
  }
  .results button {
    text-align: left;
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
