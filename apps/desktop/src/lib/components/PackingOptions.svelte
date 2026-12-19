<script lang="ts">
  import type { PackingChoices } from "$lib/api";

  let { choices = $bindable(), disabled = false }: { choices: PackingChoices; disabled?: boolean } = $props();
  let tags = $state("");
</script>

<fieldset {disabled}>
  <legend>Automatic selection</legend>
  <label>Project limit
    <input type="number" min="0" step="1" placeholder="No limit" bind:value={choices.max_projects} />
  </label>
  <label>Skip entries with these tags
    <input placeholder="Comma separated" bind:value={tags}
      oninput={(e) => choices.exclude_tags = e.currentTarget.value.split(",").map(t => t.trim()).filter(Boolean)} />
  </label>
  <label>Leftover space
    <select bind:value={choices.fill_strategy}>
      <option value="ranked">Use ranked evidence</option>
      <option value="existing_entries_first">Prefer bullets on selected entries</option>
      <option value="none">Leave unused</option>
    </select>
  </label>
</fieldset>

<style>
  fieldset, label { display:grid; gap:.4rem; min-width:0 }
  fieldset { padding:.5rem 0; border:0 }
  legend { font-weight:600 }
  input, select { min-width:0; width:100% }
</style>
