<script lang="ts">
  import { tick } from "svelte";
  import { changes } from "$lib/changes.svelte";
  import { newField, type FieldRow } from "$lib/entryForm";
  let {
    rows = $bindable(),
    kind,
    custom,
    parentHidden,
  }: { rows: FieldRow[]; kind: string; custom: boolean; parentHidden: boolean } = $props();
  let adding = $state(false);
  let group: HTMLElement;
  async function add(type: FieldRow["kind"]) {
    adding = false;
    rows.push(newField(type));
    changes.dirty = true;
    await tick();
    group
      .querySelectorAll("input")
      .item(rows.length * 2 - 2)
      ?.focus();
  }
</script>

<section bind:this={group} aria-label="Links and text" class="stack">
  {#each rows as row, i (row.id)}
    {@const printable =
      kind !== "skill" && (kind !== "profile" || row.kind === "link")}
    <div class="field-row">
      <label
        >{row.kind === "link" ? "Link label" : "Text label"}<input
          required
          bind:value={row.label}
        /></label
      >
      <label
        >{row.kind === "link" ? "Web address" : "Value"}<input
          required={!row.original || !!row.original.content}
          bind:value={row.value}
          inputmode={row.kind === "link" ? "url" : "text"}
        /></label
      >
      <label
        >Show in
        <select
          bind:value={row.destination}
          disabled={!!row.original?.role && !row.original?.hidden}
          title={row.original?.role && !row.original?.hidden
            ? "Linked to the existing " + row.original.role + " field"
            : undefined}
        >
          <option value="library">Library only</option>
          {#if printable}<option value="resume">Résumé</option>{/if}
          {#if !custom}<option value="portfolio">Portfolio</option>{/if}
          {#if printable && !custom}<option value="both">Both</option>{/if}
        </select>
      </label>
      <button
        class="text"
        type="button"
        aria-label={"Remove field " + (row.label || i + 1)}
        onclick={() => {
          rows.splice(i, 1);
          changes.dirty = true;
        }}>Remove</button
      >
      {#if row.original?.hidden}
        <small class="muted">Private. Change Show in to include this field.</small>
      {/if}
      {#if parentHidden && !custom && ["portfolio", "both"].includes(row.destination)}
        <small class="muted">Hidden from the portfolio while this entry is off.</small>
      {/if}
    </div>
  {/each}
  <div class="row">
    <button
      type="button"
      class="text"
      aria-expanded={adding}
      onclick={() => (adding = !adding)}>Add field</button
    >
    {#if adding}
      <button type="button" onclick={() => add("link")}>Link</button>
      <button type="button" onclick={() => add("text")}>Text</button>
    {/if}
  </div>
</section>

<style>
  .field-row {
    display: grid;
    grid-template-columns: 1fr 1.8fr 1fr auto;
    align-items: end;
    gap: 0.55rem;
  }
  .field-row small {
    grid-column: 1 / -1;
  }
  @media (max-width: 680px) {
    .field-row {
      grid-template-columns: minmax(0, 1fr) auto;
    }
    .field-row label:nth-child(-n + 2) {
      grid-column: 1/-1;
    }
  }
</style>
