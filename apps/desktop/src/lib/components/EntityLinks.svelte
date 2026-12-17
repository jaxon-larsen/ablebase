<script lang="ts">
  import {
    api,
    ENTITY_KINDS,
    entityTitle,
    labelForKind,
    type EntityKind,
    type EntityLink,
  } from "$lib/api";

  let {
    entityId,
    entityKind,
  }: {
    entityId: string;
    entityKind: EntityKind;
  } = $props();

  type TargetOption = {
    id: string;
    kind: EntityKind;
    label: string;
  };

  let links = $state<EntityLink[]>([]);
  let candidates = $state<TargetOption[]>([]);
  let selectedTarget = $state("");
  let loading = $state(false);
  let busy = $state(false);
  let error = $state("");

  const titleById = $derived(new Map(candidates.map((c) => [c.id, c])));
  const linkableKinds = $derived<EntityKind[]>(
    entityKind === "skill"
      ? ["experience", "project", "class", "certification", "award", "publication", "education"]
      : ["skill"],
  );
  const linkedOtherIds = $derived(
    new Set(links.map((l) => (l.from_id === entityId ? l.to_id : l.from_id))),
  );
  // A non-skill entry links only to skills; other kinds are still loaded so existing links show titles.
  const availableTargets = $derived(
    candidates.filter(
      (c) =>
        c.id !== entityId &&
        !linkedOtherIds.has(c.id) &&
        (entityKind === "skill" ? c.kind !== "skill" : c.kind === "skill"),
    ),
  );

  let query = $state("");
  const matches = $derived(availableTargets.filter(item => item.label.toLowerCase().includes(query.trim().toLowerCase())));

  let loadedFor = $state("");
  $effect(() => {
    const key = `${entityKind}:${entityId}`;
    if (entityId && entityKind !== "profile" && key !== loadedFor) {
      loadedFor = key;
      void loadAll();
    }
  });

  async function loadAll() {
    loading = true;
    error = "";
    try {
      const kindsToFetch =
        entityKind === "skill"
          ? linkableKinds
          : ENTITY_KINDS.filter((k) => k !== "profile");
      const [linkRes, ...lists] = await Promise.all([
        api<{ items: EntityLink[] }>("link.list", { entity_id: entityId }),
        ...kindsToFetch.map((k) =>
          api<{ items: Record<string, unknown>[] }>("entity.list", { kind: k }).then((res) =>
            (res.items ?? []).map((item) => ({
              id: String(item.id ?? ""),
              kind: k,
              label: `${labelForKind(k)} · ${entityTitle(k, item)}`,
            })),
          ),
        ),
      ]);
      links = linkRes.items ?? [];
      candidates = lists.flat().filter((c) => c.id);
    } catch (e) {
      error = String(e);
    } finally {
      loading = false;
    }
  }

  async function addLink() {
    if (!selectedTarget || busy) return;
    const target = candidates.find((c) => c.id === selectedTarget);
    if (!target) return;
    busy = true;
    error = "";
    try {
      const from_id = entityKind === "skill" ? entityId : target.kind === "skill" ? target.id : entityId;
      const to_id = from_id === entityId ? target.id : entityId;
      const rel = entityKind === "skill" || target.kind === "skill" ? "skills" : "related";
      await api("link.upsert", { from_id, to_id, rel });
      selectedTarget = "";
      query = "";
      await loadAll();
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  async function removeLink(link: EntityLink) {
    if (busy) return;
    busy = true;
    error = "";
    try {
      await api("link.delete", { from_id: link.from_id, to_id: link.to_id });
      await loadAll();
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  function displayOther(link: EntityLink): string {
    const otherId = link.from_id === entityId ? link.to_id : link.from_id;
    return titleById.get(otherId)?.label ?? otherId;
  }
</script>

<div class="links">
  <h3>{entityKind === "skill" ? "Supporting evidence" : "Linked skills"}</h3>
  {#if error}
    <p class="err" role="alert">{error}</p>
  {/if}

  {#if loading}
    <p class="muted">Loading links…</p>
  {:else if links.length === 0}
    <p class="muted">
      {entityKind === "skill"
        ? "No linked experience, projects, classes, or credentials yet."
        : "No linked skills yet."}
    </p>
  {:else}
    <ul>
      {#each links as link (`${link.from_id}:${link.to_id}:${link.rel}`)}
        <li>
          <span>{displayOther(link)}</span>
          <button type="button" disabled={busy} onclick={() => removeLink(link)}>Remove</button>
        </li>
      {/each}
    </ul>
  {/if}

  {#if availableTargets.length}
    <input type="search" aria-label="Search available links"
      placeholder={entityKind === "skill" ? "Search evidence" : "Search skills"}
      bind:value={query} oninput={() => selectedTarget = ""} />
    <div class="add-row">
      <select
        aria-label={entityKind === "skill" ? "Choose evidence to link" : "Choose skill to link"}
        bind:value={selectedTarget}
        disabled={busy || loading}
      >
        <option value="">
          {!matches.length ? "No matches" : entityKind === "skill" ? "Link to project, role, class, or credential…" : "Link a skill…"}
        </option>
        {#each matches as opt (opt.id)}
          <option value={opt.id}>{opt.label}</option>
        {/each}
      </select>
      <button type="button" class="primary" disabled={busy || loading || !selectedTarget} onclick={addLink}>
        Add link
      </button>
    </div>
  {/if}
</div>

<style>
  .links {
    margin-top: 1.4rem;
    padding-top: 1rem;
    border-top: 1px solid var(--line);
    display: grid;
    gap: 0.55rem;
  }

  ul {
    list-style: none;
    padding: 0;
    margin: 0;
    display: grid;
    gap: 0.4rem;
  }

  li {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 0.6rem;
    padding: 0.45rem 0.6rem;
    border: 1px solid var(--line);
    border-radius: 8px;
    background: #fff;
  }

  .add-row {
    display: grid;
    grid-template-columns: 1fr auto;
    gap: 0.5rem;
    align-items: center;
  }

  p {
    margin: 0;
  }
</style>
