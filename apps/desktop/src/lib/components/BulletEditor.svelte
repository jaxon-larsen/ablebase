<script lang="ts">
  import { api } from "$lib/api";

  type Bullet = {
    id: string;
    entity_id: string;
    entity_kind: string;
    position: number;
    text: string;
    exclude?: boolean;
  };

  let {
    entityId,
    entityKind,
    bullets = $bindable([] as Bullet[]),
  }: {
    entityId: string;
    entityKind: string;
    bullets: Bullet[];
  } = $props();

  let draft = $state("");
  let busy = $state(false);
  let error = $state("");
  let editingId = $state<string | null>(null);
  let editText = $state("");

  async function reload() {
    const res = await api<{ items: Bullet[] }>("entity.list", {
      kind: "bullet",
      entity_id: entityId,
    });
    bullets = (res.items ?? []).map((b, i) => ({
      ...b,
      position: Number(b.position ?? i),
    }));
  }

  async function addBullet() {
    const text = draft.trim();
    if (!text) return;
    busy = true;
    error = "";
    try {
      const position = bullets.length;
      const id = `${entityId}:${position}`;
      await api("entity.upsert", {
        kind: "bullet",
        entity: {
          id,
          entity_id: entityId,
          entity_kind: entityKind,
          position,
          text,
          exclude: false,
        },
      });
      draft = "";
      await reload();
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  async function saveBullet(b: Bullet) {
    busy = true;
    error = "";
    try {
      await api("entity.upsert", {
        kind: "bullet",
        entity: {
          ...b,
          text: editText.trim(),
        },
      });
      editingId = null;
      await reload();
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  async function deleteBullet(b: Bullet) {
    if (!confirm("Delete this bullet?")) return;
    busy = true;
    error = "";
    try {
      await api("entity.delete", { kind: "bullet", id: b.id });
      await reload();
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  function startEdit(b: Bullet) {
    editingId = b.id;
    editText = b.text;
  }
</script>

<div class="bullets">
  <h3>Bullets</h3>
  {#if error}
    <p class="err">{error}</p>
  {/if}

  {#if bullets.length === 0}
    <p class="muted">No bullets yet.</p>
  {:else}
    <ul>
      {#each bullets as b (b.id)}
        <li>
          {#if editingId === b.id}
            <textarea bind:value={editText} rows="3"></textarea>
            <div class="row-actions">
              <button class="primary" type="button" disabled={busy} onclick={() => saveBullet(b)}>
                Save
              </button>
              <button type="button" disabled={busy} onclick={() => (editingId = null)}>Cancel</button>
            </div>
          {:else}
            <p>{b.text}</p>
            <div class="row-actions">
              <button type="button" disabled={busy} onclick={() => startEdit(b)}>Edit</button>
              <button type="button" disabled={busy} onclick={() => deleteBullet(b)}>Delete</button>
            </div>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}

  <label>
    <span>Add bullet</span>
    <textarea bind:value={draft} rows="2" placeholder="Describe what you did…"></textarea>
  </label>
  <button class="primary" type="button" disabled={busy || !draft.trim()} onclick={addBullet}>
    Add bullet
  </button>
</div>

<style>
  .bullets {
    margin-top: 1rem;
    display: flex;
    flex-direction: column;
    gap: 0.65rem;
  }

  h3 {
    margin: 0;
  }

  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 0.55rem;
  }

  li {
    background: #fff;
    border: 1px solid var(--line);
    border-radius: 8px;
    padding: 0.55rem 0.65rem;
  }

  li p {
    margin: 0 0 0.4rem;
  }

  .row-actions {
    display: flex;
    gap: 0.4rem;
  }

  label {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
    font-weight: 600;
    font-size: 0.9rem;
  }

  label span {
    color: var(--ink-muted);
  }
</style>
