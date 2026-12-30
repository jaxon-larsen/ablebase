<script lang="ts">
  import type { Section, Placement, Params } from "$lib/api";
  import { placementTitle as title } from "$lib/text";
  let {
    sections,
    apply,
  }: { sections: Section[]; apply: (op: Params) => void } = $props();
</script>

{#snippet buttons(label: string, i: number, count: number, op: Params)}
  <div class="moves">
    <button
      type="button"
      disabled={!i}
      aria-label={"Move " + label + " up"}
      onclick={() => apply({ ...op, index: i - 1 })}>Up</button
    >
    <button
      type="button"
      disabled={i + 1 === count}
      aria-label={"Move " + label + " down"}
      onclick={() => apply({ ...op, index: i + 1 })}>Down</button
    >
  </div>
{/snippet}
{#snippet row(p: Placement, i: number, count: number)}
  <div class="line">
    <span
      >{title(p)}{#if p.hidden}
        · Hidden{/if}</span
    >
    {#if count > 1}{@render buttons(title(p), i, count, {
        op: "move_placement",
        placement_id: p.id,
      })}{/if}
  </div>
{/snippet}
{#each sections as s, i (s.id)}
  <div class="line heading">
    <h3>
      {s.title}{#if s.hidden}
        · Hidden{/if}
    </h3>
    {@render buttons(s.title, i, sections.length, {
      op: "move_section",
      section_id: s.id,
    })}
  </div>
  {#each s.placements as item, j (item.id)}
    {@render row(item, j, s.placements.length)}
    <div class="child">
      {#each item.children as c, k (c.id)}{@render row(
          c,
          k,
          item.children.length,
        )}{/each}
    </div>
  {:else}<p class="muted">No entries selected.</p>{/each}
{:else}<p class="muted">Choose entries to start your outline.</p>{/each}

<style>
  .line {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
    padding: 0.38rem 0;
    overflow-wrap: anywhere;
  }
  .heading {
    border-bottom: 1px solid var(--line);
    margin-top: 0.85rem;
  }
  h3 {
    margin: 0;
  }
  .moves {
    flex: none;
    display: flex;
    gap: 0.3rem;
  }
  button {
    font-size: 0.84rem;
    min-height: 2rem;
    padding: 0.25rem 0.5rem;
  }
  .child {
    padding-left: 1.25rem;
    color: var(--ink-muted);
    font-size: 0.93rem;
  }
</style>
