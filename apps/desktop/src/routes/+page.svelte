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

  import TemplatePreview from "$lib/components/TemplatePreview.svelte";
  import { loadTemplates, type Starter } from "$lib/templates";

  let templates = $state<Starter[]>([]);
  let search = $state("");
  const results = $derived.by(() => {
    const query = search.trim().toLowerCase();
    return query ? items.filter(item =>
      [entityTitle(kind, item), item.id, item.aliases, item.category, item.heading]
        .join(" ").toLowerCase().includes(query)
    ) : items;
  });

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
  let hasUnsavedInput = $state(false);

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
    if (next !== kind) search = "";
    kind = next;
    hasUnsavedInput = false;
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
      if (kind !== next) return;
      items = res.items ?? [];
      if (keepId) {
        const found = items.find((i) => String(i.id) === keepId);
        if (found) await selectItem(found);
      } else if (next === "profile" && items[0]) {
        await selectItem(items[0]);
      } else if (items.length === 0 && next === "profile") {
        creating = true;
      }
    } catch (e) {
      if (kind !== next) return;
      error = String(e);
      items = [];
    } finally {
      if (kind === next) loading = false;
    }
  }

  async function selectItem(item: Record<string, unknown>) {
    hasUnsavedInput = false;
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
      if (selected?.id === id) bullets = res.items ?? [];
    } catch (e) {
      if (selected?.id === id) error = String(e);
    }
  }

  function refreshLibrary() {
    if (loading || creating) return;
    if (hasUnsavedInput && !window.confirm("Refresh the library and discard unsaved edits?")) return;
    return loadKind(kind, selected?.id == null ? undefined : String(selected.id));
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
    void loadKind("experience");
    void loadTemplates().then(items => templates = items.slice(0, 3)).catch(e => error = String(e));
  });
</script>

<section class="library">
  <header class="head">
    <div>
      <h1>Library</h1>
      <p class="muted">Manage the entries you use in your résumés.</p>
    </div>
    <div class="head-actions">
      <button type="button" disabled={loading || creating} onclick={refreshLibrary}>
        Refresh
      </button>
      {#if kind !== "profile"}
        <button class="primary" type="button" onclick={startCreate}>Add {labelForKind(kind)}</button>
      {/if}
      <a class="cta" href="/build">Browse templates →</a>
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
        {#if kind !== "profile"}
          <input type="search" bind:value={search} placeholder={"Search " + labelForKind(kind).toLowerCase()}
            aria-label={"Search " + labelForKind(kind).toLowerCase()} />
        {/if}
        <div class="results">
        {#each results as item (item.id)}
          <button
            type="button"
            class="row"
            class:selected={!creating && selected?.id === item.id}
            onclick={() => selectItem(item)}
          >
            <span class="title">{entityTitle(kind, item)}</span>
          </button>
        {:else}
          <p class="muted" role="status">No matches. Try another name.</p>
        {/each}
        </div>
      {/if}
    </aside>

    <article
      class="detail"
      oninput={() => (hasUnsavedInput = true)}
      onchange={() => (hasUnsavedInput = true)}
    >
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
          {#if templates.length}
            <div class="intro">
              <h2>Résumé templates</h2>
              <a href="/build">View all</a>
            </div>
            <div class="templates">
              {#each templates as item}
                <a href={"/build?starter=" + encodeURIComponent(item.id)}><TemplatePreview {item}/></a>
              {/each}
            </div>
          {/if}
          <p class="muted">
            {#if items.length === 0}
              Nothing selected. Use <strong>Add {labelForKind(kind)}</strong> to record your first
              entry.
            {:else}
              Select an item to edit, or add a new one.
            {/if}
          </p>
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
  .library { display:flex; flex-direction:column; height:100% }
  .head p, .intro h2 { margin:0 }
  .intro { display:flex; width:100%; align-items:center; justify-content:space-between }
  .templates { display:grid; width:100%; grid-template-columns:repeat(3,minmax(0,1fr)); gap:.6rem }
  .templates a { display:flex; align-items:center; padding:.65rem; gap:.65rem; background:var(--paper); border:1px solid var(--line); border-radius:8px }
  .templates a:hover { border-color:var(--accent); text-decoration:none }
  @media (max-width: 1090px) { .templates a { flex-direction:column; text-align:center } }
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
    grid-template-columns: minmax(14rem, 29%) minmax(0, 1fr);
    gap: 1rem;
    flex: 1;
    min-height: 0;
    grid-template-rows: minmax(0, 1fr);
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
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
  }
  .list input { margin-bottom:.35rem }
  .results { overflow:auto }

  .detail {
    overflow: auto;
  }

  .row {
    overflow-wrap: anywhere;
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

  @media (max-width: 740px), (max-height: 490px) {
    .library { height:auto }
    .results { max-height:15rem }
  }
  @media (max-width: 740px) {
    .split {
      grid-template-columns: 1fr;
    }
  }
</style>
