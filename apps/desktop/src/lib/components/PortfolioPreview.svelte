<script lang="ts">
  import { save } from "@tauri-apps/plugin-dialog";
  import {
    api,
    ApiError,
    type PortfolioEntity,
    type PortfolioPreview,
  } from "$lib/api";
  import { fieldLabel } from "$lib/text";

  let { compact = false }: { compact?: boolean } = $props();
  let dialog: HTMLDialogElement;
  let preview = $state.raw<PortfolioPreview>();
  let showJson = $state(false);
  let busy = $state(false),
    stale = $state(false),
    error = $state(""),
    saved = $state("");
  let groups = $derived.by(() => {
    if (!preview) return [];
    const { collections, entities } = preview.portfolio;
    const entries = Object.values(entities);
    return Object.entries(collections)
      .sort(([, a], [, b]) => a.order - b.order)
      .map(([id, group]) => ({
        ...group,
        id,
        entries: entries.filter((e) => e.collection === id),
      }))
      .filter((group) => group.entries.length);
  });

  async function refresh() {
    if (busy) return;
    if (!dialog.open) dialog.showModal();
    busy = true;
    saved = error = "";
    showJson = false;
    preview = undefined;
    try {
      const result = await api("portfolio.export", { preview: true });
      if (!result.preview || !result.preview_id)
        throw Error("Could not verify portfolio preview.");
      preview = result;
      stale = false;
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  async function download() {
    if (busy || !preview || stale) return;
    busy = true;
    saved = error = "";
    try {
      const path = await save({
        defaultPath: "portfolio.json",
        filters: [{ name: "Portfolio JSON", extensions: ["json"] }],
      });
      if (!path) return;
      await api("portfolio.export", { path, preview_id: preview.preview_id });
      saved = path;
    } catch (e) {
      stale = e instanceof ApiError && e.code === "conflict";
      error = stale
        ? "Portfolio changed. Review the latest version before exporting."
        : String(e);
    } finally {
      busy = false;
    }
  }

  // The exporter mirrors every relationship. Show it once on each entry.
  const structural = new Set([
    "id",
    "collection",
    "slug",
    "name",
    "kind",
    "exclude",
    "notes",
    "bullets",
    "links",
    "backlinks",
    "web",
    "fields",
  ]);
  function facts(entry: PortfolioEntity) {
    return Object.entries(entry).filter(
      ([key, value]) =>
        !structural.has(key) &&
        value !== "" &&
        !(
          ["title", "organization", "institution", "degree"].includes(key) &&
          entry.name.includes(String(value))
        ) &&
        !(key === "end" && "graduation" in entry && entry.graduation === value),
    );
  }
  function display(value: unknown) {
    if (value == null) return "";
    return Array.isArray(value)
      ? value.join(", ")
      : typeof value === "object"
        ? JSON.stringify(value)
        : String(value);
  }
  function jump(id: string) {
    const target = dialog.querySelector<HTMLElement>("#portfolio-" + id);
    target?.focus({ preventScroll: true });
    target?.scrollIntoView({ block: "start" });
  }
</script>

<button type="button" class:compact onclick={refresh}
  >{compact ? "Portfolio preview" : "Preview and export"}</button
>
<dialog
  bind:this={dialog}
  aria-labelledby="portfolio-heading"
  onclose={() => (preview = undefined)}
  oncancel={(event) => {
    if (busy) event.preventDefault();
  }}
>
  <div class="bar">
    <h2 id="portfolio-heading">Portfolio preview</h2>
    <button
      class="text"
      type="button"
      disabled={busy}
      onclick={() => dialog.close()}>Close</button
    >
    {#if stale || (!preview && error)}
      <button type="button" class="primary" disabled={busy} onclick={refresh}
        >Refresh preview</button
      >
    {:else if preview}
      <button type="button" class="primary" disabled={busy} onclick={download}
        >Export JSON</button
      >
    {/if}
  </div>
  {#if error}<p class="err" role="alert">{error}</p>{/if}
  {#if saved}<p role="status">Saved {saved}</p>{/if}
  {#if !preview && busy}<p role="status">Loading portfolio…</p>{/if}
  {#if preview}
    {@const { profile } = preview.portfolio}
    {@const hidden = preview.entries.filter((e) => e.excluded)}
    <div class="overview">
      <span
        >{preview.entity_count}
        {preview.entity_count === 1 ? "entry" : "entries"}{profile
          ? " · Profile included"
          : " · No profile"}</span
      >
      <button type="button" class="text" onclick={() => (showJson = !showJson)}
        >{showJson ? "Show entries" : "View JSON"}</button
      >
      {#if !showJson && groups.length + Number(!!profile) > 1}
        <select
          aria-label="Jump to section"
          onchange={(e) => {
            jump(e.currentTarget.value);
            e.currentTarget.value = "";
          }}
        >
          <option value="" disabled selected>Jump to section</option>
          {#if profile}<option value="profile">Profile</option>{/if}
          {#each groups as group}
            <option value={group.id}
              >{group.title} ({group.entries.length})</option
            >
          {/each}
        </select>
      {/if}
    </div>
    {#key showJson}
      <div class="scroll">
        {#if showJson}
          <pre>{JSON.stringify(preview.portfolio, null, 2)}</pre>
        {:else}
          <details>
            <summary>What’s left out</summary>
            <p>
              Excluding an entry also hides its bullets and relationships. The
              export skips private notes, alternate wording, the profile phone
              number and fields marked Library only or Résumé.
            </p>
            {#if preview.custom_count}
              <p>
                {preview.custom_count}
                {preview.custom_count === 1
                  ? "entry omitted"
                  : "entries omitted"} because the portfolio doesn’t support custom
                types.
              </p>
            {/if}
            {#if preview.omitted_bullets}
              <p>
                {preview.omitted_bullets}
                {preview.omitted_bullets === 1 ? "bullet" : "bullets"} omitted across
                the Library.
              </p>
            {/if}
            {#if hidden.length}
              <strong>Excluded from portfolio</strong>
              <ul>
                {#each hidden as item}<li>{item.name} · {item.kind}</li>{/each}
              </ul>
            {/if}
          </details>
          {#if profile}
            <h3 id="portfolio-profile" tabindex="-1">Profile</h3>
            <article>
              <h4>{profile.full_name}</h4>
              {#if profile.headline}<p>{profile.headline}</p>{/if}
              {#if profile.summary}<p>{profile.summary}</p>{/if}
              <dl>
                {#if profile.email}<dt>Email</dt>
                  <dd>{profile.email}</dd>{/if}
                {#if profile.location}<dt>Location</dt>
                  <dd>{profile.location}</dd>{/if}
                {@render fields(profile.links, profile.fields)}
              </dl>
            </article>
          {:else if !groups.length}
            <p>No public entries or profile to export.</p>
          {/if}
          {#each groups as group}
            <h3 id={"portfolio-" + group.id} tabindex="-1">{group.title}</h3>
            {#each group.entries as entry (entry.id)}
              <article>
                <h4>{entry.name}</h4>
                {#if entry.notes}<p>{entry.notes}</p>{/if}
                {#if entry.bullets?.length}<ul>
                    {#each entry.bullets as bullet}<li>{bullet}</li>{/each}
                  </ul>{/if}
                <dl>
                  {#each facts(entry) as [key, value]}
                    <dt>{fieldLabel(key)}</dt>
                    <dd>{display(value)}</dd>
                  {/each}
                  {@render fields(entry.web, entry.fields)}
                  {#if entry.backlinks.length}
                    <dt>Related</dt>
                    <dd>
                      {entry.backlinks.map((link) => link.name).join(" · ")}
                    </dd>
                  {/if}
                </dl>
              </article>
            {/each}
          {/each}
        {/if}
      </div>
    {/key}
  {/if}
</dialog>

{#snippet fields(
  links: Record<string, unknown>,
  extra?: PortfolioEntity["fields"],
)}
  {#each Object.entries(links) as [label, value]}<dt>{label}</dt>
    <dd>{display(value)}</dd>{/each}
  {#each extra ?? [] as field}<dt>{field.label}</dt>
    <dd>{field.value}</dd>{/each}
{/snippet}

<style>
  .compact {
    background: transparent;
    border: 0;
    color: var(--ink-muted);
    text-align: left;
    font-size: 0.94rem;
    font-weight: 400;
    padding: 0.4rem 0;
    min-height: 0;
  }
  .compact:hover {
    color: var(--accent);
    text-decoration: underline;
  }
  dialog {
    width: 52rem;
    max-width: 94vw;
    padding: 0;
    --pad: clamp(1rem, 3vw, 2rem);
  }
  dialog[open] {
    display: flex;
    flex-direction: column;
  }
  .bar,
  .overview {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem;
  }
  .bar {
    padding: 1rem var(--pad);
    border-bottom: 1px solid var(--line);
  }
  h2 {
    margin: 0 auto 0 0;
    font-size: 1.85rem;
  }
  dialog > p {
    padding: 0.7rem var(--pad);
    margin: 0;
    overflow: auto;
    max-height: 6rem;
  }
  .scroll {
    overflow: auto;
    overscroll-behavior: contain;
    padding: 0 var(--pad) 1rem;
    scroll-padding-top: 1rem;
  }
  .overview {
    padding: 0.75rem var(--pad);
    font-size: 0.94rem;
  }
  .overview span {
    margin-right: auto;
  }
  pre {
    white-space: pre-wrap;
    font-size: 0.9rem;
    margin: 0;
  }
  .bar,
  .overview {
    flex-shrink: 0;
  }
  select {
    width: auto;
    max-width: 100%;
    font-size: 0.93rem;
  }
  details {
    border: 0;
    color: var(--ink-muted);
    font-size: 0.94rem;
    padding: 0 0 1rem;
  }
  details strong {
    display: block;
    margin-top: 0.65rem;
  }
  summary {
    font-weight: 500;
  }
  h3 {
    color: var(--accent);
    font: 600 0.84rem var(--font-body);
    text-transform: uppercase;
    letter-spacing: 0.1em;
    margin: 0;
    border-top: 1px solid var(--stroke);
    padding: 1.2rem 0 0.55rem;
  }
  article {
    padding-bottom: 1.25rem;
  }
  article + article {
    border-top: 1px solid var(--line);
    padding-top: 1.2rem;
  }
  h4 {
    font: 400 1.48rem/1.2 var(--font-display);
    letter-spacing: -0.03em;
    margin: 0;
  }
  p,
  ul,
  dl {
    margin: 0.5rem 0 0;
  }
  ul {
    padding-left: 1.1rem;
  }
  li::marker {
    color: var(--accent);
  }
  dl {
    display: grid;
    grid-template-columns: min(28%, 9rem) 1fr;
    gap: 0.22rem 0.75rem;
    font-size: 0.94rem;
  }
  dt {
    color: var(--ink-muted);
  }
  dd {
    margin: 0;
  }
  article dd,
  article p,
  article li {
    white-space: pre-wrap;
  }
  @media (max-height: 460px) {
    dialog[open] {
      display: block;
    }
  }
  @media (max-width: 520px) {
    h2 {
      font-size: 1.5rem;
    }
    .bar .primary {
      width: 100%;
    }
    .overview {
      gap: 0.25rem;
    }
    .overview select {
      width: 100%;
    }
  }
</style>
