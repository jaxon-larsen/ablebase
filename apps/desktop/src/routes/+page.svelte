<script lang="ts">
  import { onMount } from "svelte";
  import {
    api,
    ENTITY_KINDS,
    entityTitle,
    labelForKind,
    type EntityKind,
  } from "$lib/api";

  let kind = $state<EntityKind>("experience");
  let items = $state<Record<string, unknown>[]>([]);
  let selected = $state<Record<string, unknown> | null>(null);
  let bullets = $state<Record<string, unknown>[]>([]);
  let loading = $state(false);
  let error = $state("");

  async function loadKind(next: EntityKind) {
    kind = next;
    selected = null;
    bullets = [];
    loading = true;
    error = "";
    try {
      const res = await api<{ items: Record<string, unknown>[] }>("entity.list", {
        kind: next,
      });
      items = res.items ?? [];
    } catch (e) {
      error = String(e);
      items = [];
    } finally {
      loading = false;
    }
  }

  async function selectItem(item: Record<string, unknown>) {
    selected = item;
    bullets = [];
    if (kind === "profile" || kind === "skill") return;
    const id = String(item.id ?? "");
    if (!id) return;
    try {
      const res = await api<{ items: Record<string, unknown>[] }>("entity.list", {
        kind: "bullet",
        entity_id: id,
      });
      bullets = res.items ?? [];
    } catch {
      bullets = [];
    }
  }

  onMount(() => {
    loadKind("experience");
  });
</script>

<section class="library">
  <header class="head">
    <div>
      <h1>Library</h1>
      <p class="muted">Browse evidence. Build resume uses only what you wrote.</p>
    </div>
    <a class="cta" href="/build">Build resume →</a>
  </header>

  <div class="kinds">
    {#each ENTITY_KINDS as k}
      <button
        type="button"
        class:active={kind === k}
        onclick={() => loadKind(k)}
      >
        {labelForKind(k)}
      </button>
    {/each}
  </div>

  {#if error}
    <p class="err">{error}</p>
  {/if}

  <div class="split">
    <aside class="list">
      {#if loading}
        <p class="muted">Loading…</p>
      {:else if items.length === 0}
        <p class="muted">No {labelForKind(kind).toLowerCase()} yet.</p>
      {:else}
        {#each items as item}
          <button
            type="button"
            class="row"
            class:selected={selected?.id === item.id}
            onclick={() => selectItem(item)}
          >
            <span class="title">{entityTitle(kind, item)}</span>
            <span class="id muted">{String(item.id ?? "")}</span>
          </button>
        {/each}
      {/if}
    </aside>

    <article class="detail">
      {#if !selected}
        <p class="muted">Select an item to inspect.</p>
      {:else}
        <h2>{entityTitle(kind, selected)}</h2>
        <p class="id muted">{String(selected.id ?? "")}</p>
        <pre class="json">{JSON.stringify(selected, null, 2)}</pre>
        {#if bullets.length}
          <h3>Bullets</h3>
          <ul>
            {#each bullets as b}
              <li>{String(b.text ?? "")}</li>
            {/each}
          </ul>
        {/if}
      {/if}
    </article>
  </div>
</section>

<style>
  .head {
    display: flex;
    justify-content: space-between;
    align-items: flex-end;
    gap: 1rem;
    margin-bottom: 1rem;
  }

  .cta {
    font-weight: 650;
    white-space: nowrap;
  }

  .kinds {
    display: flex;
    flex-wrap: wrap;
    gap: 0.35rem;
    margin-bottom: 1rem;
  }

  .kinds button.active {
    background: var(--ink);
    color: var(--panel);
    border-color: var(--ink);
  }

  .split {
    display: grid;
    grid-template-columns: minmax(16rem, 22rem) 1fr;
    gap: 1rem;
    min-height: 28rem;
  }

  .list,
  .detail {
    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: 10px;
    padding: 0.75rem;
    box-shadow: var(--shadow);
  }

  .list {
    overflow: auto;
    max-height: calc(100vh - 12rem);
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
    padding-top: 0.35rem;
  }

  .row {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 0.15rem;
    text-align: left;
    width: 100%;
    background: transparent;
    box-shadow: none;
    border-color: transparent;
    padding: 0.55rem 0.65rem;
  }

  .row:hover,
  .row.selected {
    background: var(--paper-2);
    border-color: var(--line);
  }

  .title {
    font-weight: 600;
  }

  .id {
    font-size: 0.78rem;
    word-break: break-all;
  }

  .json {
    margin: 0.75rem 0 0;
    padding: 0.75rem;
    background: #fff;
    border: 1px solid var(--line);
    border-radius: 8px;
    overflow: auto;
    font-size: 0.82rem;
    max-height: 22rem;
  }

  ul {
    margin: 0.5rem 0 0;
    padding-left: 1.1rem;
  }

  li {
    margin: 0.35rem 0;
  }

  @media (max-width: 840px) {
    .split {
      grid-template-columns: 1fr;
    }
  }
</style>
