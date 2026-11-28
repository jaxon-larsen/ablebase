<script lang="ts">
  import { onMount, tick } from "svelte";
  import { SvelteSet } from "svelte/reactivity";
  import {
    api,
    ENTITY_KINDS,
    entityTitle,
    labelForKind,
    type EvidencePatch,
    type IncludedEvidence,
    type ResumeSelection,
  } from "$lib/api";

  type Entity = Record<string, unknown> & { id: string; exclude?: boolean };
  type Bullet = { entity_id: string; position: number; text: string; exclude?: boolean };
  type Choice = { id: string; text: string; kind: keyof IncludedEvidence; parentId?: string };
  type Group = { id: string; title: string; choice?: Choice; bullets: Choice[] };
  type Section = { title: string; groups: Group[] };

  let { selectionId, renderedIds, onApply, onClose }: {
    selectionId: string;
    renderedIds: ReadonlySet<string> | null;
    onApply: (patch: EvidencePatch) => Promise<void>;
    onClose: () => void;
  } = $props();

  let dialog: HTMLDialogElement;
  let searchInput: HTMLInputElement | undefined = $state();
  let sections = $state<Section[]>([]);
  const original = new SvelteSet<string>();
  const chosen = new SvelteSet<string>();
  let query = $state("");
  let adding = $state(false);
  let loading = $state(true);
  let saving = $state(false);
  let error = $state("");

  let filteredSections = $derived.by(() => {
    const term = adding ? query.trim().toLowerCase() : "";
    return sections.map(({ title, groups }) => ({
      title,
      groups: groups.flatMap((group) => {
        const matchesGroup = `${title} ${group.title}`.toLowerCase().includes(term);
        const visibleBullets = group.bullets.filter(({ id, text }) =>
          adding ? !original.has(id) && (matchesGroup || text.toLowerCase().includes(term))
            : original.has(id) || chosen.has(id),
        );
        const choice = group.choice;
        const originallyIncluded = original.has(group.id) || group.bullets.some(({ id }) => original.has(id));
        const currentlyIncluded = chosen.has(group.id) || group.bullets.some(({ id }) => chosen.has(id));
        const visibleChoice = (adding ? !originallyIncluded && matchesGroup : originallyIncluded || currentlyIncluded)
          ? choice : undefined;
        return visibleChoice || visibleBullets.length ? [{ ...group, visibleChoice, visibleBullets }] : [];
      }),
    })).filter((section) => section.groups.length);
  });

  let choices = $derived(sections.flatMap((section) => section.groups.flatMap((group) =>
    group.choice ? [group.choice, ...group.bullets] : group.bullets,
  )));
  let changed = $derived(choices.some(({ id }) => chosen.has(id) !== original.has(id)));

  onMount(() => {
    dialog.showModal();
    void load();
  });

  async function load() {
    loading = true;
    error = "";
    try {
      const kinds = ENTITY_KINDS.filter((kind) => kind !== "profile");
      const [selection, { items: bullets }, lists] = await Promise.all([
        api<ResumeSelection>("selection.get", { id: selectionId }),
        api<{ items: Bullet[] }>("entity.list", { kind: "bullet" }),
        Promise.all(kinds.map((kind) => api<{ items: Entity[] }>("entity.list", { kind }))),
      ]);
      const hidden = new Set(selection.presentation.hidden ?? []);
      const { entities, bullets: includedBullets, skills } = selection.included;
      original.clear();
      chosen.clear();
      for (const id of entities) {
        if (!hidden.has(id)) {
          original.add(id);
          chosen.add(id);
        }
      }
      for (const id of includedBullets) {
        const sep = id.indexOf(":");
        const parentHidden = sep !== -1 && hidden.has(id.slice(0, sep));
        if (!hidden.has(id) && !parentHidden) {
          original.add(id);
          chosen.add(id);
        }
      }
      for (const id of skills) {
        if (!hidden.has(id)) {
          original.add(id);
          chosen.add(id);
        }
      }

      const byParent = new Map<string, Bullet[]>();
      for (const bullet of bullets) {
        const group = byParent.get(bullet.entity_id);
        if (group) group.push(bullet);
        else byParent.set(bullet.entity_id, [bullet]);
      }

      sections = kinds.map((kind, index) => ({
        title: labelForKind(kind),
        groups: lists[index].items.flatMap((entity): Group[] => {
          const id = entity.id;
          const needsBullet = kind === "experience" || kind === "project";
          const title = selection.presentation.text[id] ?? entityTitle(kind, entity);
          const bullets: Choice[] = needsBullet || kind === "publication"
            ? (byParent.get(id) ?? []).flatMap((bullet): Choice[] => {
                const ref = `${id}:${bullet.position}`;
                if ((entity.exclude || bullet.exclude) && !original.has(ref)) return [];
                return [{
                  id: ref,
                  text: selection.presentation.text[ref] ?? bullet.text,
                  kind: "bullets",
                  parentId: id,
                }];
              })
            : [];
          const choice: Choice | undefined = !needsBullet && (!entity.exclude || original.has(id))
            ? { id, text: title, kind: kind === "skill" ? "skills" : "entities" }
            : undefined;
          return choice || bullets.length ? [{ id, title, choice, bullets }] : [];
        }),
      })).filter((section) => section.groups.length);
    } catch (e) {
      error = String(e);
    } finally {
      loading = false;
    }
  }

  function toggle(choice: Choice, checked: boolean) {
    if (checked) chosen.add(choice.id);
    else chosen.delete(choice.id);
  }

  function toggleGroup(choice: Choice, bullets: Choice[], checked: boolean) {
    toggle(choice, checked);
    if (!checked) {
      for (const bullet of bullets) {
        chosen.delete(bullet.id);
      }
    }
  }

  function restoreGroup(choice: Choice, bullets: Choice[]) {
    if (original.has(choice.id)) chosen.add(choice.id);
    for (const bullet of bullets) {
      if (original.has(bullet.id)) chosen.add(bullet.id);
    }
  }

  async function showAvailable() {
    adding = true;
    await tick();
    searchInput?.focus();
  }

  async function apply() {
    const patch: EvidencePatch = {
      include: { entities: [], skills: [], bullets: [] },
      exclude: [],
      unhide: [],
    };
    const unhide = new Set<string>();
    for (const choice of choices) {
      const before = original.has(choice.id);
      const after = chosen.has(choice.id);
      if (!before && after) {
        patch.include[choice.kind].push(choice.id);
        unhide.add(choice.id);
        if (choice.parentId) unhide.add(choice.parentId);
      } else if (before && !after) {
        patch.exclude.push(choice.id);
      }
    }
    patch.unhide = [...unhide];
    saving = true;
    error = "";
    try {
      await onApply(patch);
    } catch (e) {
      error = String(e);
    } finally {
      saving = false;
    }
  }
</script>

{#snippet omitted(id: string)}
  {#if renderedIds && original.has(id) && chosen.has(id) && !renderedIds.has(id)}
    <small class="muted">Missing from preview</small>
  {/if}
{/snippet}

<dialog bind:this={dialog} aria-labelledby="evidence-heading" onclose={onClose}
  oncancel={(event) => { if (saving) event.preventDefault(); }}>
  <header>
    <h2 id="evidence-heading">Choose evidence</h2>
  </header>
  {#if error}
    <p class="err" role="alert">{error}</p>
  {/if}
  {#if loading}
    <p class="muted" role="status">Loading evidence…</p>
  {:else if sections.length === 0}
    {#if error}
      <button type="button" onclick={load}>Try again</button>
    {:else}
      <p class="muted">Add evidence to your library to include it here.</p>
    {/if}
  {:else}
    <div class="toolbar">
      {#if adding}
        <button type="button" onclick={() => (adding = false)}>← Selected evidence</button>
        <input type="search" bind:this={searchInput} bind:value={query} aria-label="Search library" placeholder="Search library" />
      {:else}
        <h3>Selected evidence</h3>
        <button type="button" disabled={saving} onclick={showAvailable}>Add evidence</button>
      {/if}
    </div>
    <div class="evidence-list">
      {#each filteredSections as section (section.title)}
        <section aria-label={section.title}>
          <h3>{section.title}</h3>
          {#each section.groups as group (group.id)}
            {#if group.visibleChoice}
              {@const choice = group.visibleChoice}
              {@const implied = group.bullets.some((bullet) => chosen.has(bullet.id))}
              {@const included = chosen.has(choice.id) || implied}
              {#if adding}
                <label class="choice">
                  <input type="checkbox" checked={included} disabled={saving}
                    onchange={(event) => toggleGroup(choice, group.bullets, event.currentTarget.checked)} />
                  <span>{choice.text}</span>
                </label>
              {:else}
                {@render selectedRow(choice, included, () => {
                  if (included) toggleGroup(choice, group.bullets, false);
                  else restoreGroup(choice, group.bullets);
                })}
              {/if}
            {:else}
              <p class="group-title">{group.title}</p>
            {/if}
            {#each group.visibleBullets as bullet (bullet.id)}
              {@const included = chosen.has(bullet.id)}
              {#if adding}
                <label class="choice bullet">
                  <input type="checkbox" checked={included} disabled={saving}
                    onchange={(event) => toggle(bullet, event.currentTarget.checked)} />
                  <span>{bullet.text}</span>
                </label>
              {:else}
                {@render selectedRow(bullet, included, () => toggle(bullet, !included))}
              {/if}
            {/each}
          {/each}
        </section>
      {:else}
        <p class="muted">{adding ? "No available evidence matches." : "No evidence selected yet."}</p>
      {/each}
    </div>
  {/if}
  <footer>
    <button type="button" disabled={saving} onclick={() => dialog.close()}>Cancel</button>
    <button type="button" class="primary" disabled={loading || saving || !changed} onclick={apply}>
      {saving ? "Applying…" : "Apply changes"}
    </button>
  </footer>
</dialog>

{#snippet selectedRow(choice: Choice, included: boolean, action: () => void)}
  <div class="selected-row" class:bullet={choice.kind === "bullets"}>
    <span class:removed={!included}>{choice.text} {@render omitted(choice.id)}</span>
    <button type="button" disabled={saving} aria-label={`${included ? "Remove" : "Restore"} ${choice.text}`} onclick={action}>
      {included ? "Remove" : "Undo"}
    </button>
  </div>
{/snippet}

<style>
  dialog {
    width: min(44rem, calc(100vw - 2rem));
    height: min(43rem, calc(100vh - 2rem));
    padding: 1rem 1.2rem;
    border: 1px solid var(--line);
    border-radius: 10px;
    background: var(--panel);
    color: var(--ink);
  }

  dialog[open] {
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
  }

  dialog::backdrop {
    background: rgb(28 36 33 / 45%);
  }

  p {
    margin: 0;
  }

  .toolbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.65rem;
  }

  .toolbar h3 {
    margin: 0;
  }

  .toolbar button {
    white-space: nowrap;
  }

  .evidence-list {
    flex: 1;
    min-height: 0;
    overflow: auto;
    overscroll-behavior: contain;
  }

  section + section {
    margin-top: 0.8rem;
    padding-top: 0.75rem;
    border-top: 1px solid var(--line);
  }

  .choice {
    display: flex;
    align-items: baseline;
    gap: 0.55rem;
    padding: 0.3rem 0.25rem;
    overflow-wrap: anywhere;
  }

  .selected-row {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    align-items: baseline;
    gap: 0.6rem;
    padding: 0.3rem 0.25rem;
    overflow-wrap: anywhere;
  }

  .selected-row button {
    font-size: 0.85rem;
    padding: 0.2rem 0.5rem;
  }

  .removed {
    text-decoration: line-through;
    color: var(--ink-muted);
  }

  .choice input {
    flex: none;
    width: auto;
    margin: 0;
    accent-color: var(--accent);
  }

  .selected-row small {
    display: block;
  }

  .group-title {
    margin-top: 0.4rem;
    font-weight: 600;
  }

  .bullet {
    margin-left: 0.9rem;
  }

  footer {
    display: flex;
    margin-top: auto;
    justify-content: flex-end;
    gap: 0.5rem;
  }
</style>
