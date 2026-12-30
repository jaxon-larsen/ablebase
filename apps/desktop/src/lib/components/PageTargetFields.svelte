<script lang="ts">
  let {
    pages = $bindable(),
    strict = $bindable(),
    onchange,
  }: {
    pages: number;
    strict: boolean;
    onchange?: () => void;
  } = $props();
  let custom = $state(pages > 2);
</script>

<label
  >Page target<select
    value={pages === 0 ? "0" : custom ? "custom" : String(pages)}
    onchange={(e) => {
      const v = e.currentTarget.value;
      custom = v === "custom";
      pages = custom ? Math.max(3, pages || 3) : Number(v);
      if (!pages) strict = false;
      onchange?.();
    }}
  >
    <option value="1">1 page</option>
    <option value="2">2 pages</option>
    <option value="custom">Custom</option>
    <option value="0">Unlimited</option>
  </select></label
>
{#if custom && pages > 0}
  <label
    >Pages<input
      type="number"
      min="1"
      required
      step="1"
      value={pages}
      oninput={(event) => {
        const input = event.currentTarget;
        if (input.validity.valid) pages = input.valueAsNumber;
        onchange?.();
      }}
    /></label
  >
{/if}
<label class="strict"
  ><input
    type="checkbox"
    disabled={!pages}
    bind:checked={strict}
    onchange={() => onchange?.()}
  />Require PDF to fit</label
>

<style>
  .strict {
    padding-bottom: 0.65rem;
    font-weight: 400;
  }
</style>
