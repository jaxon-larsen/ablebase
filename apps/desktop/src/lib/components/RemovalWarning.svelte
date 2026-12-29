<script lang="ts">
  let { items }: { items: string[] } = $props();
</script>

{#if items.length}
  <div class="warn">
    Remove from this résumé
    <ul>
      {#each items as text}<li>{text}</li>{/each}
    </ul>
  </div>
{/if}
