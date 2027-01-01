<script lang="ts">
  import { tick } from "svelte";
  import { changes } from "$lib/changes.svelte";
  import { blankBullet, type Wording } from "$lib/entryForm";
  let {
    bullets = $bindable(),
    direct,
    remove,
    custom,
    parentHidden,
  }: {
    bullets: Wording[];
    direct: boolean;
    remove: (i: number) => void;
    custom: boolean;
    parentHidden: boolean;
  } = $props();
  let box: HTMLElement;
  async function add() {
    bullets.push(blankBullet());
    changes.dirty = true;
    await tick();
    box
      .querySelectorAll("textarea")
      .item(bullets.length - 1)
      ?.focus();
  }
  function splitLines(i: number, el: HTMLTextAreaElement) {
    if (bullets[i].id || !el.value.includes("\n")) return;
    const parts = el.value
      .split(/\r?\n/)
      .map((s) => s.trim().replace(/^[•*-]\s+/, ""))
      .filter(Boolean);
    if (parts.length < 2) return;
    const row = bullets[i];
    row.text = parts[0];
    bullets.splice(
      i + 1,
      0,
      ...parts.slice(1).map((text) => ({ ...row, text })),
    );
    void tick().then(() =>
      box
        .querySelectorAll("textarea")
        .item(i + parts.length - 1)
        ?.focus(),
    );
  }
</script>

<section class="stack" bind:this={box} aria-label="Bullets">
  {#if !direct && bullets.length}<h3>Bullets</h3>{/if}
  {#each bullets as b, i (b)}
    <div class="wording">
      <label
        >{#if direct}{b.id
            ? "Edit wording"
            : bullets.length === 1
              ? "New bullet"
              : "Bullet " + (i + 1)}{:else}<span>{i + 1}</span>{/if}
        <textarea
          required
          rows={direct && bullets.length === 1 ? 4 : 2}
          aria-label={direct && bullets.length === 1
            ? b.id
              ? "Edit wording"
              : "New bullet"
            : "Bullet " + (i + 1)}
          placeholder={b.id ? undefined : "One bullet per line"}
          value={b.text}
          oninput={(e) => {
            b.text = e.currentTarget.value;
            splitLines(i, e.currentTarget);
          }}
        ></textarea>
      </label>
      <div class="row controls">
        <details open={direct && bullets.length === 1}>
          <summary
            >{b.exclude && b.exclude_from_portfolio
              ? "Library only"
              : b.exclude
                ? "Excluded from drafts"
                : b.exclude_from_portfolio
                  ? "Off portfolio"
                  : direct
                    ? "Visibility"
                    : "Bullet options"}</summary
          >
          <label
            ><input type="checkbox" bind:checked={b.exclude} />Exclude from
            automatic drafts</label
          >
          {#if !custom}<label
              ><input
                type="checkbox"
                checked={!b.exclude_from_portfolio}
                onchange={(event) => (b.exclude_from_portfolio = !event.currentTarget.checked)}
              />Show this bullet in portfolio</label
            >
            {#if parentHidden}<small class="muted"
                >Hidden while the entry is off the portfolio.</small
              >{/if}
          {/if}
          {#if b.id && !direct}<button
              type="button"
              class="text danger"
              onclick={() => remove(i)}>Delete bullet</button
            >{/if}
        </details>
        {#if (direct && b.id) || (!b.id && (!direct || bullets.length > 1))}
          <button
            type="button"
            class="text"
            class:danger={!!b.id}
            onclick={() => remove(i)}
            >{b.id ? "Delete bullet" : "Remove"}</button
          >
        {/if}
      </div>
    </div>
  {/each}
  {#if !direct || !bullets[0]?.id}<div>
      <button class="text" type="button" onclick={add}>Add bullet</button>
    </div>{/if}
</section>

<style>
  h3 {
    margin: 0;
  }
  .wording {
    min-width: 0;
  }
  .wording:has(span) > label {
    display: grid;
    grid-template-columns: 1.2rem minmax(0, 1fr);
    align-items: start;
    gap: 0.35rem;
  }
  span {
    padding-top: 0.46rem;
    font-variant-numeric: tabular-nums;
    color: var(--ink-muted);
  }
  .wording:has(span) .controls {
    padding-left: 1.55rem;
  }
  .controls {
    align-items: start;
    justify-content: space-between;
    font-size: 0.88rem;
    padding-top: 0.3rem;
  }
  details {
    border: none;
  }
  summary {
    font-weight: 500;
  }
  .controls button {
    min-height: 2rem;
  }
  label:has(input) {
    font-weight: 400;
    min-height: 2rem;
  }
</style>
