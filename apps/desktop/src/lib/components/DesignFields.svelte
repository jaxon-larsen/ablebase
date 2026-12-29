<script lang="ts">
  import type { Style } from "$lib/api";
  let { style = $bindable() }: { style: Style } = $props();
  const measurements = [
    ["size", "Body text size", 7, 18],
    ["name_size", "Name text size", 10, 48],
    ["margin", "Page margins", 12, 108],
    ["gap", "Space above headings", 0, 40],
    ["leading", "Line spacing", 0, 16],
    ["indent", "Bullet indent", 0, 50],
  ] as const;
</script>

<div class="fields">
  <label>Design name<input required bind:value={style.name} /></label>
  <label>
    Paper size
    <select bind:value={style.paper_size}>
      <option value="us-letter">US Letter</option>
      <option value="a4">A4</option>
    </select>
  </label>
  <label><input type="checkbox" bind:checked={style.show_gpa} />Show GPA</label>
  <label>
    <input type="checkbox" bind:checked={style.show_project_type} />Show project
    type
  </label>
</div>
<h3>Typography and spacing</h3>
<div class="fields">
  {#each measurements as [key, label, min, max]}
    <label>
      {label} (pt)<input
        type="number"
        required
        step="any"
        {min}
        {max}
        bind:value={style[key]}
      />
    </label>
  {/each}
  <label>
    Bullet marker
    <select bind:value={style.marker}>
      {#each ["•", "–", "▪", "·"] as marker}<option>{marker}</option>{/each}
    </select>
  </label>
  <label
    >Accent color<input
      class="swatch"
      type="color"
      bind:value={style.color}
    /></label
  >
  <label>
    <input type="checkbox" bind:checked={style.serif} />Use a serif font
  </label>
  <label>
    <input type="checkbox" bind:checked={style.centered} />Center name and
    contact details
  </label>
  <label>
    <input type="checkbox" bind:checked={style.uppercase} />Capitalize section
    headings
  </label>
  <label>
    <input type="checkbox" bind:checked={style.rule} />Draw a line below
    headings
  </label>
</div>

<style>
  .swatch {
    padding: 0.14rem 0.24rem;
    height: 2.35rem;
    cursor: pointer;
  }
</style>
