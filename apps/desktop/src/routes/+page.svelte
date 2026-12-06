<script lang="ts">
  import { onMount } from "svelte";
  import {
    api,
    ENTITY_KINDS,
    entityTitle,
    labelForKind,
    type EntityKind,
  } from "$lib/api";
  import BulletEditor from "$lib/components/BulletEditor.svelte";
  import EntityForm from "$lib/components/EntityForm.svelte";
  import EntityLinks from "$lib/components/EntityLinks.svelte";

  type Bullet = {
    id: string;
    entity_id: string;
    entity_kind: string;
    position: number;
    text: string;
  };

  let kind = $state<EntityKind>("experience");
  let items = $state<Record<string, unknown>[]>([]);
  let selected = $state<Record<string, unknown> | null>(null);
  let bullets = $state<Bullet[]>([]);
  let loading = $state(false);
  let error = $state("");
  let notice = $state("");
  let creating = $state(false);

  const supportsBullets = $derived(
    kind === "experience" ||
      kind === "education" ||
      kind === "project" ||
      kind === "award" ||
      kind === "certification" ||
      kind === "class" ||
      kind === "publication",
  );

  async function loadKind(next: EntityKind, keepId?: string) {
    kind = next;
    creating = false;
    selected = null;
    bullets = [];
    loading = true;
    error = "";
    notice = "";
    try {
      const res = await api<{ items: Record<string, unknown>[] }>("entity.list", {
        kind: next,
      });
      items = res.items ?? [];
      if (keepId) {
        const found = items.find((i) => String(i.id) === keepId);
        if (found) await selectItem(found);
      } else if (next === "profile" && items[0]) {
        await selectItem(items[0]);
      } else if (items.length === 0) {
        creating = true;
      }
    } catch (e) {
      error = String(e);
      items = [];
    } finally {
      loading = false;
    }
  }

  async function selectItem(item: Record<string, unknown>) {
    creating = false;
    selected = item;
    bullets = [];
    if (!supportsBullets) return;
    const id = String(item.id ?? "");
    if (!id) return;
    try {
      const res = await api<{ items: Bullet[] }>("entity.list", {
        kind: "bullet",
        entity_id: id,
      });
      bullets = res.items ?? [];
    } catch {
      bullets = [];
    }
  }

  function startCreate() {
    if (kind === "profile" && items[0]) {
      selectItem(items[0]);
      return;
    }
    creating = true;
    selected = null;
    bullets = [];
  }

  async function onSaved(entity: Record<string, unknown>) {
    creating = false;
    notice = "";
    await loadKind(kind, String(entity.id));
  }

  async function onDeleted(warnings?: string[]) {
    creating = false;
    selected = null;
    bullets = [];
    await loadKind(kind);
    notice = warnings?.length ? warnings.join(" ") : "";
  }

  onMount(() => {
    loadKind("experience");
  });
</script>

<section class="library">
  <header class="head">
    <div>
      <h1>Library</h1>
      <p class="muted">Record evidence. Build resume uses only what you wrote.</p>
    </div>
    <div class="head-actions">
      {#if kind !== "profile"}
        <button class="primary" type="button" onclick={startCreate}>Add {labelForKind(kind)}</button>
      {/if}
      <a class="cta" href="/build">Build resume →</a>
    </div>
  </header>

  <div class="kinds">
    {#each ENTITY_KINDS as k}
      <button type="button" class:active={kind === k} onclick={() => loadKind(k)}>
        {labelForKind(k)}
      </button>
    {/each}
  </div>

  {#if error}
    <p class="err">{error}</p>
  {/if}
  {#if notice}
    <p class="muted" role="status">{notice}</p>
  {/if}

  <div class="split">
    <aside class="list">
      {#if loading}
        <p class="muted">Loading…</p>
      {:else if items.length === 0}
        <div class="empty">
          <p class="muted">
            {#if kind === "experience"}
              Your library is empty for experience. Add a role to start building resumes from real
              evidence.
            {:else}
              No {labelForKind(kind).toLowerCase()} yet.
            {/if}
          </p>
          {#if kind !== "profile"}
            <button class="primary" type="button" onclick={startCreate}>
              Add {labelForKind(kind)}
            </button>
          {:else}
            <button class="primary" type="button" onclick={startCreate}>Edit profile</button>
          {/if}
        </div>
      {:else}
        {#each items as item}
          <button
            type="button"
            class="row"
            class:selected={!creating && selected?.id === item.id}
            onclick={() => selectItem(item)}
          >
            <span class="title">{entityTitle(kind, item)}</span>
          </button>
        {/each}
      {/if}
    </aside>

    <article class="detail">
      {#if creating}
        <h2>New {labelForKind(kind)}</h2>
        <EntityForm
          {kind}
          entity={null}
          isNew={true}
          onsaved={onSaved}
          oncancel={() => (creating = false)}
        />
      {:else if !selected}
        <div class="empty detail-empty">
          <p class="muted">
            {#if items.length === 0}
              Nothing selected. Use <strong>Add {labelForKind(kind)}</strong> to record your first
              entry.
            {:else}
              Select an item to edit, or add a new one.
            {/if}
          </p>
          {#if items.length === 0 && kind !== "profile"}
            <button class="primary" type="button" onclick={startCreate}>
              Add {labelForKind(kind)}
            </button>
          {/if}
        </div>
      {:else}
        <h2>{entityTitle(kind, selected)}</h2>
        <EntityForm
          {kind}
          entity={selected}
          onsaved={onSaved}
          ondeleted={onDeleted}
        />
        {#if supportsBullets && selected.id}
          <BulletEditor
            entityId={String(selected.id)}
            entityKind={kind}
            bind:bullets
          />
        {/if}
        {#if kind !== "profile" && selected.id}
          <EntityLinks
            entityId={String(selected.id)}
            entityKind={kind}
          />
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

  .head-actions {
    display: flex;
    align-items: center;
    gap: 0.65rem;
    flex-wrap: wrap;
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

  .detail {
    overflow: auto;
    max-height: calc(100vh - 12rem);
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

  .empty {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 0.75rem;
    padding: 0.75rem 0.5rem;
  }

  .detail-empty {
    padding: 1.5rem 0.75rem;
  }

  @media (max-width: 840px) {
    .split {
      grid-template-columns: 1fr;
    }
  }
</style>
