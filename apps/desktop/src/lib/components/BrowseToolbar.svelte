<script lang="ts">
  import type { Snippet } from "svelte";
  let {
    title,
    label,
    sortLabel,
    query = $bindable(),
    search = $bindable(),
    sort = $bindable(),
    options,
    change,
    children,
    empty = false,
  }: {
    title: string;
    label: string;
    sortLabel: string;
    query: string;
    search?: HTMLInputElement;
    sort: string;
    options: [string, string][];
    change: () => void;
    children: Snippet;
    empty?: boolean;
  } = $props();
  function shortcut(e: KeyboardEvent) {
    if (
      empty ||
      e.key !== "/" ||
      e.ctrlKey ||
      e.metaKey ||
      e.altKey ||
      document.querySelector("dialog[open], :popover-open") ||
      (e.target instanceof HTMLElement &&
        e.target.matches("input, select, textarea, [contenteditable]"))
    )
      return;
    e.preventDefault();
    search?.focus();
  }
</script>

<svelte:window onkeydown={shortcut} />
<div class="toolbar">
  <h1>{title}</h1>
  {#if !empty}
    <div class="search">
      <svg
        width="17"
        height="17"
        viewBox="0 0 24 24"
        fill="none"
        stroke="currentColor"
        stroke-width="1.7"
        aria-hidden="true"
      >
        <circle cx="10" cy="10" r="7" /><path d="m15 15 6 6" />
      </svg>
      <input
        type="search"
        aria-label={label}
        placeholder={label}
        bind:this={search}
        bind:value={query}
        oninput={change}
      />
      {#if !query}<kbd>/</kbd>{/if}
    </div>

    <select aria-label={sortLabel} bind:value={sort} onchange={change}>
      {#each options as [value, name]}<option {value}>{name}</option>{/each}
    </select>
  {/if}
  {@render children()}
</div>

<style>
  .toolbar {
    display: flex;
    align-items: center;
    gap: 0.85rem;
    border-bottom: 2px solid var(--ink);
    padding-bottom: 1.1rem;
  }
  .toolbar h1 {
    margin: 0 auto 0 0;
  }
  .toolbar input,
  .toolbar select,
  .toolbar :global(.primary) {
    height: 2.7rem;
  }
  .toolbar select {
    width: auto;
    max-width: 13rem;
  }
  .search {
    position: relative;
    width: clamp(14rem, 26vw, 23rem);
  }
  .search input {
    padding-inline: 2.4rem 1.7rem;
  }
  .search svg,
  kbd {
    color: var(--ink-muted);
    position: absolute;
    top: 50%;
    transform: translateY(-50%);
    pointer-events: none;
  }
  .search svg {
    left: 0.8rem;
  }
  kbd {
    right: 0.9rem;
    font: inherit;
  }

  @media (max-width: 960px) {
    .toolbar {
      gap: 0.55rem;
    }
    .toolbar select {
      max-width: 11rem;
    }
  }
  @media (max-width: 800px), (max-height: 500px) {
    .toolbar {
      display: grid;
      grid-template-columns: minmax(0, 1fr) auto;
    }
    .toolbar :global(.primary) {
      grid-area: 1/2;
    }
    .toolbar:has(:global(.new-resume)) {
      grid-template-columns: minmax(0, 1fr) auto auto;
    }
    .toolbar :global(.new-resume) {
      grid-area: 1/3;
    }
    .toolbar:has(:global(.new-resume)) .search {
      grid-column: 1/3;
    }
    .search,
    .toolbar select {
      width: 100%;
      max-width: none;
    }
  }
  @media (max-width: 560px) {
    .toolbar:has(:global(.new-resume)) h1 {
      font-size: clamp(1.55rem, 7vw, 2.3rem);
    }
    .toolbar select {
      width: 8rem;
    }
    .search input {
      padding-right: 0.5rem;
    }
    kbd {
      display: none;
    }
    .toolbar :global(.primary) {
      padding-inline: 0.5rem;
    }
  }
  @media (max-width: 365px) {
    .toolbar:has(:global(.new-resume)) {
      grid-template-columns: minmax(0, 1fr) auto;
    }
    .toolbar:has(:global(.new-resume)) h1 {
      grid-column: 1/-1;
    }
    .toolbar:has(:global(.new-resume)) .search,
    .toolbar:has(:global(.new-resume)) :global(.primary),
    .toolbar :global(.new-resume) {
      grid-area: auto;
    }
  }
</style>
