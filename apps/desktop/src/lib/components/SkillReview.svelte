<script lang="ts">
  import type { MatchReview, Proposal } from "$lib/api";
  let {
    review,
    confirmed = $bindable(),
  }: { review: MatchReview; confirmed: string[] } = $props();
  let search = $state("");
  let general = $state(false);
  const proposed = $derived(
    new Map(
      [...review.matched, ...review.unresolved].map((m) => [m.skill_id, m]),
    ),
  );
  const selected = $derived(new Set(confirmed));
  const added = $derived(confirmed.filter((id) => !proposed.has(id)));
  const available = $derived(
    Object.keys(review.skills)
      .filter((id) => {
        const s = review.skills[id];
        return (
          !proposed.has(id) &&
          !selected.has(id) &&
          [s.name, s.category, ...s.aliases].some((t) =>
            t?.toLowerCase().includes(search.trim().toLowerCase()),
          )
        );
      })
      .sort((a, b) => {
        const left = review.skills[a],
          right = review.skills[b];
        return (
          (general && right.general_score - left.general_score) ||
          left.name.localeCompare(right.name) ||
          a.localeCompare(b)
        );
      }),
  );
  function explain({ priority, term, reason }: Proposal) {
    const weight =
      priority === "context"
        ? "Mentioned"
        : priority === "required"
          ? "Required"
          : "Preferred";
    const detail =
      reason === "name"
        ? "matched by name"
        : reason
            .replace(/^case_sensitive: /, "different capitalization, ")
            .replace(/^needs_context: /, "missing context, ");
    return weight + " · “" + term + "” · " + detail;
  }
  function toggle(id: string, checked: boolean) {
    confirmed = checked
      ? [...confirmed, id]
      : confirmed.filter((k) => k !== id);
  }
</script>

{#snippet option(id: string, match?: Proposal)}
  {@const skill = review.skills[id]}
  {#if skill}
    <label class="choice">
      <input
        type="checkbox"
        checked={selected.has(id)}
        onchange={(e) => toggle(id, e.currentTarget.checked)}
      />
      <span>
        {skill.name}
        {#if skill.category}<small> · {skill.category}</small>{/if}
        {#if match}<small class="reason">
            {explain(match)}
          </small>{/if}
        {#if !skill.linked}<small class="reason">No linked evidence</small>{/if}
        {#if skill.possible_duplicates.length}
          <small class="reason" title={id}>
            Possible duplicate of {skill.possible_duplicates
              .map((key) => review.skills[key].name)
              .join(", ")}
          </small>
        {/if}
      </span>
    </label>
  {/if}
{/snippet}
<div class="stack review">
  <div class="row">
    <strong role="status">
      {confirmed.length}
      {confirmed.length === 1 ? "skill" : "skills"} selected
    </strong>
    <button
      type="button"
      disabled={!confirmed.length}
      onclick={() => (confirmed = [])}
    >
      Clear selection
    </button>
  </div>
  {#if review.unresolved.length}
    <div>
      <h3>Needs your call</h3>
      <div class="options">
        {#each review.unresolved as m (m.skill_id)}{@render option(
            m.skill_id,
            m,
          )}{/each}
      </div>
    </div>
  {/if}
  <div>
    <h3>Proposed matches</h3>
    <div class="options">
      {#each review.matched as m (m.skill_id)}{@render option(m.skill_id, m)}
      {:else}<p class="muted">
          No clear matches. Choose skills from your library below.
        </p>{/each}
    </div>
  </div>
  {#if added.length}
    <div>
      <h3>Added by you</h3>
      <div class="options">
        {#each added as id (id)}{@render option(id)}{/each}
      </div>
    </div>
  {/if}
  <details>
    <summary>Add skills from your library</summary>
    <div class="stack">
      <label>Find skills<input type="search" bind:value={search} /></label>
      <label>
        <input type="checkbox" bind:checked={general} />Show general résumé
        suggestions first
      </label>
      <div class="options list">
        {#each available as id (id)}{@render option(id)}
        {:else}<p>No additional skills match.</p>{/each}
      </div>
    </div>
  </details>
  {#if review.unmatched_jd_terms.length}
    <details>
      <summary>Unmatched terms ({review.unmatched_jd_terms.length})</summary>
      <p>{review.unmatched_jd_terms.join(", ")}</p>
    </details>
  {/if}
  <small>
    Building confirms only the checked skills. You can leave them all unchecked.
  </small>
</div>

<style>
  .review {
    border-left: 3px solid var(--accent);
    padding-left: 1rem;
    overflow-wrap: anywhere;
  }
  .options {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 210px), 1fr));
    gap: 0.25rem;
  }
  .options .choice {
    align-items: flex-start;
    padding: 0.45rem 0.2rem;
    cursor: pointer;
  }
  .choice input {
    margin-top: 0.28rem;
    flex-shrink: 0;
  }
  .choice small {
    font-weight: 400;
    color: var(--ink-muted);
  }
  .reason {
    display: block;
  }
  .list {
    max-height: 15rem;
    overflow: auto;
  }
</style>
