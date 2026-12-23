<script lang="ts">
  import type { Preview } from "$lib/api";
  let { preview, edit }: { preview: Preview; edit?: (id: string) => void } =
    $props();
  let labels = $derived(
    new Map(preview.document_map.map((row) => [row.id, row.text])),
  );
</script>

{#each preview.svg?.split("<!-- PAGE_BREAK -->") ?? [] as svg, i}
  <div class="sheet">
    <img
      alt={"Résumé page " + (i + 1)}
      src={"data:image/svg+xml;charset=utf-8," + encodeURIComponent(svg.trim())}
    />
    {#if edit}
      {#each preview.edit_regions[i] ?? [] as area, j}
        <button
          type="button"
          aria-label={"Edit " + (labels.get(area.id) || "text")}
          tabindex={preview.edit_regions[i][j - 1]?.id === area.id ? -1 : 0}
          style:left={area.x * 100 + "%"}
          style:top={area.y * 100 + "%"}
          style:width={area.width * 100 + "%"}
          style:height={area.height * 100 + "%"}
          onclick={() => edit?.(area.id)}
        ></button>
      {/each}
    {/if}
  </div>
{/each}

<style>
  .sheet {
    position: relative;
    background: white;
    border: 1px solid var(--line);
    overflow: hidden;
  }
  img {
    display: block;
    width: 100%;
  }
  button {
    position: absolute;
    padding: 0;
    min-height: 0;
    min-width: 0;
    background: transparent;
    border: none;
    border-radius: 2px;
    box-shadow: none;
    cursor: text;
  }
  button:hover,
  button:focus-visible {
    background: rgb(15 107 92 / 13%);
    outline: 1px solid var(--accent);
    outline-offset: 1px;
  }
</style>
