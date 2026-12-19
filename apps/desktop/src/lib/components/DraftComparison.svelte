<script lang="ts">
  import type { DraftPreview } from "$lib/api";
  let { preview }: { preview: DraftPreview } = $props();
</script>

<section aria-label="Proposed changes">
  <p role="status">
    PDF pages {preview.page_count_before} → {preview.page_count_after} ·
    {preview.changes.added_blocks.length} added · {preview.changes.removed_blocks.length} removed ·
    {preview.changes.changed_text.length} changed{preview.changes.reordered ? " · Order changed" : ""}
  </p>
  {#each preview.warnings as warning}<p>{warning}</p>{/each}
  <div>
    {#each ["Before", "After"] as title}
      <details>
        <summary>{title}</summary>
        {#each (title === "Before" ? preview.before : preview.after) as block}
          <p class:changed={preview.changes.changed_text.some(t => t.id === block.id) ||
            (title === "Before" ? preview.changes.removed_blocks : preview.changes.added_blocks).includes(block.id)}>
            {block.text}
          </p>
        {/each}
      </details>
    {/each}
  </div>
</section>

<style>
  div { display:grid; grid-template-columns:repeat(2, minmax(0,1fr)); gap:.5rem }
  details { max-height:16rem; overflow:auto; overflow-wrap:anywhere }
  summary { cursor:pointer }
  p { margin:.25rem 0; font-size:.9em }
  .changed { border-left:3px solid var(--accent); padding-left:.35rem; font-weight:600 }
</style>
