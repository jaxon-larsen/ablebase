<script lang="ts">
  import type { Review, Issue, Params } from "$lib/api";
  let {
    view,
    ack,
    edit,
  }: { view: Review; ack: (ids: string[]) => void; edit: (e: Params) => void } =
    $props();
  const eligible = (issues: Issue[]) =>
    issues
      .filter((i) => i.allowed_actions.includes("acknowledge"))
      .map((i) => i.id);
</script>

{#snippet items(issues: Issue[])}
  {#each issues as issue}
    <div class="stack sub">
      <strong>{issue.code.replaceAll("_", " ")} · {issue.field}</strong>
      <p>Résumé · {JSON.stringify(issue.draft)}</p>
      <p>Library or target · {JSON.stringify(issue.library)}</p>
      <div class="row">
        {#if issue.allowed_actions.includes("acknowledge")}<button
            onclick={() => ack([issue.id])}
          >
            Keep résumé version
          </button>{/if}
        {#if issue.allowed_actions.includes("use_library")}<button
            onclick={() =>
              edit({
                op: "use_library",
                placement_id: issue.placement_id,
                field: issue.field,
              })}
          >
            Use library version
          </button>{/if}
        {#if issue.allowed_actions.includes("remove_placement")}<button
            onclick={() =>
              edit({
                op: "remove_placement",
                placement_id: issue.placement_id,
              })}
          >
            Remove from résumé
          </button>{/if}
      </div>
    </div>
  {/each}
  {#if eligible(issues).length > 1}<button
      onclick={() => ack(eligible(issues))}
    >
      Keep all eligible résumé versions
    </button>{/if}
{/snippet}
{#if view.warnings.length}<div class="warn stack">
    <h3>Warnings ({view.warnings.length})</h3>
    {@render items(view.warnings)}
  </div>{/if}
<details>
  <summary>
    Library differences ({view.differences.length})
  </summary>{@render items(view.differences)}
</details>
