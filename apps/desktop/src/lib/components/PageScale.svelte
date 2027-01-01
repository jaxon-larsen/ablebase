<script lang="ts">
  let { fitPage = $bindable() }: { fitPage: boolean } = $props();
</script>

<div class="scale" role="group" aria-label="Preview size">
  <button type="button" aria-pressed={fitPage} onclick={() => (fitPage = true)}>Fit page</button>
  <button type="button" aria-pressed={!fitPage} onclick={() => (fitPage = false)}>Fit width</button>
</div>

<style>
  .scale {
    display: flex;
    gap: 0.2rem;
  }
  button {
    font-size: 0.9rem;
    padding: 0.3rem 0.5rem;
    min-height: 2.1rem;
  }
</style>
