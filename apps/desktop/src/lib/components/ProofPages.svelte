<script lang="ts">
  import type { Preview } from "$lib/api";
  let {
    preview,
    edit,
    active,
    inline,
    typeText,
    fitPage = false,
  }: {
    inline?: { text: string };
    typeText?: (v: string) => void;
    active?: string;
    preview: Preview;
    fitPage?: boolean;
    edit?: (id: string) => void;
  } = $props();
  let labels = $derived(
    new Map(preview.document_map.map((row) => [row.id, row.text])),
  );
</script>

{#each preview.svg?.split("<!-- PAGE_BREAK -->") ?? [] as svg, i}
  {@const regions = inline
    ? (preview.edit_regions[i] ?? []).filter((a) => a.id === active)
    : []}
  {@const src =
    "data:image/svg+xml;charset=utf-8," + encodeURIComponent(svg.trim())}
  <div
    class="sheet"
    class:fit={fitPage}
    style:--paper-ratio={preview.document.style.paper_size === "a4" ? 210 / 297 : 8.5 / 11}
  >
    {#if inline && regions.length}
      {@const top = Math.min(...regions.map((a) => a.y))}
      {@const end = Math.max(...regions.map((a) => a.y + a.height))}
      {@const ratio =
        preview.document.style.paper_size === "a4" ? 297 / 210 : 11 / 8.5}
      <div class="slice" style:aspect-ratio={1 / (top * ratio)}>
        <img alt={"Résumé page " + (i + 1)} {src} />
      </div>
      <textarea
        aria-label={"Edit " + (labels.get(active ?? "") || "text")}
        data-placement={active}
        rows="1"
        value={inline.text}
        oninput={(e) => typeText?.(e.currentTarget.value)}
      ></textarea>
      <div class="slice lower" style:aspect-ratio={1 / ((1 - end) * ratio)}>
        <img alt="" {src} />
      </div>
    {:else}
      <img style:aspect-ratio="var(--paper-ratio)" alt={"Résumé page " + (i + 1)} {src} />
      {#if edit || active}
        {#each preview.edit_regions[i] ?? [] as area, j}
          <button
            type="button"
            disabled={!edit}
            data-placement={area.id}
            class:active={area.id === active ||
              (active === "profile" && area.id === "profile/contact")}
            aria-label={"Edit " + (labels.get(area.id) || "text")}
            tabindex={preview.edit_regions[i][j - 1]?.id === area.id ? -1 : 0}
            style:left={area.x * 100 + "%"}
            style:top={area.y * 100 + "%"}
            style:width={area.width * 100 + "%"}
            style:height={area.height * 100 + "%"}
            onclick={() => edit?.(area.id)}
          ></button>
        {/each}
      {/if}{/if}
  </div>
{/each}

<style>
  .sheet {
    position: relative;
    background: white;
    border: 1px solid var(--line);
    overflow: hidden;
    scroll-margin-top: 5rem;
  }
  .sheet.fit {
    width: min(100%, calc((var(--page-height, 100dvh - 12rem) - 2px) * var(--paper-ratio)));
    margin-inline: auto;
  }
  .slice {
    position: relative;
    overflow: hidden;
  }
  .slice img {
    position: absolute;
    top: 0;
  }
  .lower img {
    bottom: 0;
    top: auto;
  }
  textarea {
    display: block;
    field-sizing: content;
    resize: vertical;
    margin: 0.25rem 5%;
    width: 90%;
    line-height: 1.45;
    min-height: 3.2rem;
    max-height: 16rem;
    padding: 0.55rem 0.75rem;
    font-size: 1rem;
    color: #24231f;
    background: #fffbf1;
    border: 1px solid #a53c20;
    outline-offset: 1px;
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
  button:disabled {
    opacity: 1;
    pointer-events: none;
  }
  button.active,
  button:hover,
  button:focus-visible {
    background: rgb(160 57 32 / 13%);
    outline: 1px solid var(--accent);
    outline-offset: 1px;
  }
</style>
