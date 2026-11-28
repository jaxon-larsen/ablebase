<script lang="ts">
  import type { DocxPreview } from "$lib/api";

  let { preview, onEdit, disabled }: {
    preview: DocxPreview;
    onEdit: (blockId: string) => void;
    disabled: boolean;
  } = $props();

  const tags = { title: "h2", heading: "h3", contact: "p", entry: "p", detail: "p", body: "p", bullet: "p" } as const;
  const editableIds = $derived(new Set(preview.document_map.filter((block) =>
    block.kind === "bullet" || block.kind === "entity" || block.kind === "skill",
  ).map((block) => block.id)));
</script>

<article
  class="word"
  class:compact={preview.density === "compact"}
  class:spacious={preview.density === "spacious"}
  class:serif={preview.font_preset === "serif"}
  style:--word-accent={preview.accent_color}
  aria-label="Word resume content"
>
  {#each preview.paragraphs as paragraph}
    <svelte:element this={tags[paragraph.kind]} class={'word-' + paragraph.kind}>
      {#if paragraph.kind === "bullet"}<span class="bullet-mark" aria-hidden="true">•</span>{/if}{#each paragraph.runs as run}{#if run.block_id && editableIds.has(run.block_id)}{@const id = run.block_id}<button type="button" class="word-edit" {disabled} onclick={() => onEdit(id)} title="Edit text">{run.text}</button>{:else if run.href}<a href={run.href} target="_blank" rel="noreferrer">{run.text}</a>{:else}<span class="word-run">{run.text}</span>{/if}{/each}
    </svelte:element>
  {/each}
</article>

<style>
  .word {
    width: min(100%, 52rem);
    min-height: 32rem;
    padding: clamp(1.5rem, 5vw, 3.5rem);
    background: #fff;
    color: #1c2421;
    box-shadow: 0 4px 20px rgb(28 36 33 / 12%);
    --word-font: Arial, sans-serif;
    --word-accent: #0B57D0;
    font: 0.95rem / 1.3 var(--word-font);
    overflow-wrap: anywhere;
    --paragraph-gap: 0.22rem;
  }

  .word.serif { --word-font: Georgia, "Times New Roman", serif; }
  .word.compact { --paragraph-gap: 0.15rem; font-size: 0.88rem; }
  .word.spacious { --paragraph-gap: 0.35rem; }
  .word :global(a) { color: var(--word-accent); }
  .word :global(p) { margin: 0 0 var(--paragraph-gap); }
  .word :global(.word-title) { font: 700 1.7rem / 1.12 var(--word-font); }
  .word :global(.word-heading) { font: 700 1.07rem / 1.25 var(--word-font); margin: 0.9rem 0 0.25rem; }
  .word :global(.word-entry) { margin-top: 0.28rem; font-weight: 700; }
  .word :global(.word-detail) { color: #424a46; font-style: italic; }
  .word :global(.word-bullet) { position: relative; padding-left: 0.9rem; }
  .bullet-mark { position: absolute; left: 0.18rem; }

  .word-run,
  .word-edit {
    white-space: pre-wrap;
  }

  .word-edit {
    padding: 0;
    border: 0;
    background: transparent;
    box-shadow: none;
    font: inherit;
    color: inherit;
    text-align: inherit;
    white-space: inherit;
    max-width: 100%;
    overflow-wrap: inherit;
  }
  .word-edit:hover:not(:disabled) { text-decoration: underline dotted var(--accent); }
  .word-edit:disabled { opacity: 1; }
</style>
