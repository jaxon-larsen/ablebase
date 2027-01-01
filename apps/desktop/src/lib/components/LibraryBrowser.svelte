<script lang="ts">
  import PortfolioPreview from "./PortfolioPreview.svelte";
  import BrowseToolbar from "./BrowseToolbar.svelte";
  import { onMount, tick } from "svelte";
  import { beforeNavigate } from "$app/navigation";
  import { primary, type Entry, type Bullet } from "$lib/api";
  import { batchSize, type indexLibrary, browseLibrary, getView } from "$lib/library.svelte";
  import { changes } from "$lib/changes.svelte";

  let {
    index,
    edit,
  }: {
    index: ReturnType<typeof indexLibrary>;
    edit: (entry?: Entry, bullet?: Bullet | "new") => void;
  } = $props();
  const view = getView()();
  const result = $derived(browseLibrary(index, view));
  // Search and counts use the complete index. Mount only the rows approached
  // so far, retaining the same extent when returning to a saved scroll position.
  const groups = $derived.by(() => {
    let remaining = view.limit;
    const visible = [];
    for (const group of result.groups) {
      if (view.folded.includes(group.key)) {
        visible.push({ ...group, rows: [] });
        continue;
      }
      if (remaining === 0) return { visible, more: true };
      visible.push({ ...group, rows: group.rows.slice(0, remaining) });
      remaining -= group.rows.length;
      if (remaining < 0) break;
    }
    return { visible, more: remaining < 0 };
  });
  function loadMore() {
    view.limit += batchSize;
  }
  function observeEnd(node: HTMLElement) {
    const observer = new IntersectionObserver(([entry]) => {
      if (entry.isIntersecting) loadMore();
    }, { rootMargin: "800px" });
    observer.observe(node);
    return { destroy: () => observer.disconnect() };
  }
  function reveal(id: string) {
    let offset = 0;
    for (const group of result.groups) {
      if (view.folded.includes(group.key)) continue;
      const position = group.rows.findIndex((row) => row.entry.id === id);
      if (position !== -1) {
        if (view.limit <= offset + position) view.limit = offset + position + batchSize;
        return true;
      }
      offset += group.rows.length;
    }
    return false;
  }
  let openLinks = $state<Record<string, boolean>>({});
  const filtered = $derived(
    view.query.trim() || view.type || view.tag || view.scope,
  );
  let search = $state<HTMLInputElement>();
  let trail = $state<
    {
      id: string;
      type: string;
      tag: string;
      scope: string;
      query: string;
      folded: string[];
    }[]
  >([]);
  const highlight = $derived(
    result.terms.length
      ? new RegExp(
          "(" +
            [...result.terms]
              .sort((a, b) => b.length - a.length)
              .map((t) => t.replace(/[.*+?^$()|[\]{}\\]/g, "\\$&"))
              .join("|") +
            ")",
          "ig",
        )
      : null,
  );

  beforeNavigate(() => {
    view.scroll = window.scrollY;
  });
  onMount(() => {
    if (view.type && !index.kinds.some(([key]) => key === view.type))
      view.type = "";
    if (view.tag && !index.tags.includes(view.tag)) view.tag = "";
    if (view.selected) reveal(view.selected.slice("record-".length));
    const frame = requestAnimationFrame(() => {
      if (view.scroll) window.scrollTo(0, view.scroll);
      if (view.selected)
        document.getElementById(view.selected)?.focus({ preventScroll: true });
    });
    return () => cancelAnimationFrame(frame);
  });

  function top() {
    view.limit = batchSize;
    view.folded = [];
    view.selected = "";
    trail = [];
    window.scrollTo(0, 0);
  }
  function toggle(key: string) {
    view.folded = view.folded.includes(key)
      ? view.folded.filter((k) => k !== key)
      : [...view.folded, key];
  }
  async function jump(id: string, source?: string) {
    if (source) {
      const { type, tag, scope, query, folded } = view;
      trail.push({ id: source, type, tag, scope, query, folded });
    } else {
      const prior = trail.pop();
      if (prior) {
        view.type = prior.type;
        view.tag = prior.tag;
        view.scope = prior.scope;
        view.query = prior.query;
        view.folded = prior.folded;
        await tick();
      }
    }
    const key = "record-" + id;
    if (!reveal(id)) {
      view.clear();
      reveal(id);
    }
    await tick();
    const target = document.getElementById(key);
    target?.focus({ preventScroll: true });
    target?.scrollIntoView({ block: "center" });
  }
</script>

{#snippet marked(value: string)}
  {#if highlight}
    {#each value.split(highlight) as part, i}
      {#if i % 2}<mark>{part}</mark>{:else}{part}{/if}
    {/each}
  {:else}{value}{/if}
{/snippet}

<BrowseToolbar
  title="Library"
  label="Search library"
  sortLabel="Sort entries"
  bind:search
  bind:query={view.query}
  bind:sort={view.sort}
  change={top}
  options={[
    ["type", "Sort by type"],
    ["name", "Name A–Z"],
    ["date", "Newest dates"],
    ["preference", "Résumé preference"],
  ]}
>
  <button class="primary" disabled={changes.busy} onclick={() => edit()}
    >New entry</button
  >
  <a href="/build/new" class="new-resume">New résumé</a>
</BrowseToolbar>

<div class="reading">
  <aside>
    <nav aria-label="Filter by type">
      {#each [{ key: "", label: "All entries", count: result.total }, ...result.kinds] as kind}
        <button
          aria-pressed={view.type === kind.key}
          onclick={() => {
            view.type = kind.key;
            top();
          }}
        >
          {kind.label}<span>{kind.count}</span>
        </button>
      {/each}
    </nav>
    <select
      class="types"
      aria-label="Filter by type"
      bind:value={view.type}
      onchange={top}
    >
      <option value="">All entries ({result.total})</option>
      {#each result.kinds as kind}
        <option value={kind.key}>{kind.label} ({kind.count})</option>
      {/each}
    </select>
    <details open={!!view.tag || !!view.scope}>
      <summary>More filters</summary>
      {#if index.tags.length}
        <label
          >Tag<select bind:value={view.tag} onchange={top}>
            <option value="">Any tag</option>
            {#each index.tags as tag}<option value={tag}>{tag}</option>{/each}
          </select></label
        >
      {/if}
      <label
        >Show<select bind:value={view.scope} onchange={top}>
          <option value="">All entries</option>
          <option value="generation">Excluded from drafts</option>
          <option value="portfolio">Excluded from portfolio</option>
          <option value="unlinked">No linked entries</option>
        </select></label
      >
    </details>
    <div class="utilities">
      <a href="/history">Change history</a>
      <PortfolioPreview compact />
    </div>
  </aside>
  <div class="feed">
    {#if trail.length}
      {@const previous = index.rows.find(
        (row) => row.entry.id === trail.at(-1)?.id,
      )}
      {#if previous}<button class="text" onclick={() => jump(previous.entry.id)}
          >Back to {previous.title}</button
        >{/if}
    {/if}
    {#if filtered}
      <div class="row results">
        <span role="status"
          >{result.count} {result.count === 1 ? "entry" : "entries"}</span
        >
        <button
          class="text"
          onclick={() => {
            view.clear();
            top();
            search?.focus();
          }}>Clear filters</button
        >
      </div>
    {/if}
    {#if !index.rows.length}
      <h2>Your library is empty</h2>
      <p>Use New entry to add your first role, project or skill.</p>
      <a href="/settings#restore">Restore from ZIP</a>
    {:else if !result.count}
      <h2>No matching entries</h2>
    {/if}
    {#each groups.visible as group (group.key)}
      <section>
        {#if group.key}
          <h2>
            <button
              class="chapter"
              aria-expanded={!view.folded.includes(group.key)}
              onclick={() => toggle(group.key)}
            >
              {group.label}
            </button>
          </h2>
        {/if}
        {#if !view.folded.includes(group.key)}
          {#each group.rows as row (row.entry.id)}
            {@const entry = row.entry}
            {@const skill = entry.preset === "skill"}
            {@const connections = row.linked}
            {@const extraMatches = row.terms.filter((word) =>
              result.terms.some(
                (t) =>
                  word.toLowerCase().includes(t) && !row.visible.includes(t),
              ),
            )}
            <article
              id={"record-" + entry.id}
              tabindex="-1"
              class:skill
              onfocusin={(event) => (view.selected = event.currentTarget.id)}
            >
              <div class="heading">
                <h3>
                  <button class="title" onclick={() => edit(entry)}>
                    <span>{@render marked(row.title)}</span>
                    <span class="edit">Edit</span>
                  </button>
                </h3>
                {#if row.period}<span class="period"
                    >{@render marked(row.period)}</span
                  >{/if}
                {#if row.subtitle || !group.key}
                  <p class="muted">
                    {@render marked(
                      [!group.key ? row.label : "", row.subtitle]
                        .filter(Boolean)
                        .join(" · "),
                    )}
                  </p>
                {/if}
              </div>
              {#if row.summary}<p class="summary">
                  {@render marked(row.summary)}
                </p>{/if}
              {#if entry.bullets.length}
                <ul>
                  {#each entry.bullets as bullet (bullet.id)}
                    <li>
                      <button
                        class="wording"
                        onclick={() => edit(entry, bullet)}
                        >{@render marked(bullet.text)}</button
                      >
                    </li>
                  {/each}
                </ul>
              {/if}
              {#if row.canAdd}
                <button class="text add" onclick={() => edit(entry, "new")}
                  >Add bullet</button
                >
              {/if}
              {#if connections.length}
                {#snippet links()}
                  {#each connections as other, i}
                    {#if i}<span class="separator" aria-hidden="true">·</span
                      >{/if}<button
                      class="related"
                      onclick={() => jump(other.id, entry.id)}
                      >{@render marked(primary(other))}</button
                    >
                  {/each}
                {/snippet}
                {#if skill}
                  <details
                    class="links"
                    ontoggle={(event) => (openLinks[entry.id] = event.currentTarget.open)}
                    open={result.terms.some((t) =>
                      connections.some((e) =>
                        primary(e).toLowerCase().includes(t),
                      ),
                    )}
                  >
                    <summary
                      >{connections.length} linked {connections.length === 1
                        ? "entry"
                        : "entries"}</summary
                    >
                    {#if openLinks[entry.id]}{@render links()}{/if}
                  </details>
                {:else}
                  <div class="skills">{@render links()}</div>
                {/if}
              {/if}
              {#if row.tags.length}
                <div class="tags">
                  {#each row.tags as tag}<button
                      onclick={() => {
                        view.tag = tag;
                        top();
                      }}>{@render marked(tag)}</button
                    >{/each}
                </div>
              {/if}
              {#if extraMatches.length}
                <small class="muted"
                  >{@render marked(extraMatches.join(" · "))}</small
                >
              {/if}
              {#if entry.data.exclude || entry.data.exclude_from_portfolio || (view.scope && view.scope !== "unlinked")}
                <small class="muted"
                  >{[
                    entry.data.exclude ? "Excluded from automatic drafts" : "",
                    (entry.data.exclude_from_portfolio ?? entry.data.exclude)
                      ? "Off portfolio"
                      : "",
                    view.scope === "generation" && !entry.data.exclude
                      ? "Excluded bullet"
                      : "",
                    view.scope === "portfolio" &&
                    !(entry.data.exclude_from_portfolio ?? entry.data.exclude)
                      ? "Excluded bullet"
                      : "",
                  ]
                    .filter(Boolean)
                    .join(" · ")}</small
                >
              {/if}
            </article>
          {/each}
        {/if}
      </section>
    {/each}
    {#if groups.more}
      <button class="text" use:observeEnd onclick={loadMore}>Show more entries</button>
    {/if}
  </div>
</div>

<style>
  .reading {
    display: grid;
    grid-template-columns: clamp(185px, 18vw, 232px) minmax(0, 1fr);
    gap: clamp(2.4rem, 5.2vw, 5.5rem);
    align-items: start;
    padding-top: 1.55rem;
  }
  aside {
    position: sticky;
    top: 5.3rem;
    max-height: calc(100dvh - 6rem);
    overflow: auto;
    scrollbar-width: thin;
    padding: 4px;
  }
  nav {
    display: grid;
    gap: 2px;
  }
  .types {
    display: none;
  }
  nav button {
    display: flex;
    align-items: center;
    justify-content: space-between;
    text-align: left;
    gap: 0.5rem;
    width: 100%;
    font-weight: 400;
    padding: 0.42rem 0.68rem;
    background: transparent;
    border-color: transparent;
  }
  nav button span {
    font-size: 0.85rem;
    font-variant-numeric: tabular-nums;
    color: var(--ink-muted);
  }
  nav button:hover {
    background: var(--paper-2);
  }
  nav button[aria-pressed="true"] {
    background: var(--selected);
    color: var(--accent);
    font-weight: 600;
  }
  nav button[aria-pressed="true"] span {
    color: inherit;
  }
  aside details,
  .utilities {
    border-top: 1px solid var(--line);
    padding: 0.65rem;
    margin-top: 0.75rem;
  }
  aside details {
    padding-bottom: 0;
  }
  aside label {
    margin-top: 0.85rem;
  }
  summary,
  .utilities a {
    font-size: 0.94rem;
    color: var(--ink-muted);
    font-weight: 400;
    padding: 0.4rem 0;
  }
  .utilities {
    display: grid;
  }
  .new-resume {
    display: flex;
    align-items: center;
    justify-content: center;
    height: 2.7rem;
    border-radius: var(--radius);
    padding-inline: 0.85rem;
    border: 1px solid var(--stroke);
    font-weight: 500;
    color: var(--ink);
    white-space: nowrap;
  }
  .new-resume:hover {
    background: var(--paper-2);
    text-decoration: none;
  }
  @media (max-width: 560px) {
    .new-resume {
      padding-inline: 0.45rem;
    }
  }
  .feed {
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .results {
    display: flex;
    align-items: center;
    gap: 0.85rem;
    justify-content: space-between;
    border-bottom: 1px solid var(--line);
    padding: 0 0 0.4rem;
    margin-bottom: 1rem;
    color: var(--ink-muted);
  }
  section + section {
    margin-top: 1.55rem;
  }
  h2,
  h3 {
    margin: 0;
  }
  h2 {
    display: flex;
  }
  .chapter,
  .title,
  .wording,
  .related,
  .tags button {
    border: none;
    background: none;
    padding: 0;
    min-height: 0;
    text-align: left;
    border-radius: 2px;
  }
  .chapter {
    display: flex;
    gap: 0.7rem;
    align-items: center;
    min-height: 1.85rem;
    font: 600 0.8rem/1.35 var(--font-body);
    letter-spacing: 0.135em;
    text-transform: uppercase;
    color: var(--accent);
  }
  .chapter::after {
    content: "";
    height: 0.37rem;
    width: 0.37rem;
    border: solid currentColor;
    border-width: 0 1px 1px 0;
    transform: rotate(45deg) translateY(-2px);
  }
  .chapter[aria-expanded="false"]::after {
    transform: rotate(-45deg);
  }
  article {
    border-bottom: 1px solid var(--line);
    padding: 1.3rem 0;
  }
  article:first-of-type {
    padding-top: 0.75rem;
  }
  .heading {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    position: relative;
    align-items: baseline;
    gap: 0.2rem 1rem;
    padding-right: 4rem;
  }
  h3 {
    font-size: clamp(1.5rem, 2.05vw, 1.87rem);
  }
  .title {
    font: inherit;
    letter-spacing: inherit;
  }
  .edit {
    position: absolute;
    top: 0;
    right: 0;
    color: var(--accent);
    font: 500 0.93rem/1.45 var(--font-body);
    padding: 0.35rem 0.45rem;
    letter-spacing: 0;
  }
  .title:hover,
  .chapter:hover,
  .related:hover,
  .tags button:hover {
    color: var(--accent);
    text-decoration: underline;
    text-underline-offset: 0.2em;
  }
  .title:focus-visible .edit,
  .title:hover .edit {
    background: var(--selected);
    border-radius: var(--radius);
  }
  .heading p {
    grid-column: 1/-1;
  }
  .period {
    font-size: 0.93rem;
    color: var(--ink-muted);
    font-variant-numeric: tabular-nums;
  }
  .wording,
  .summary {
    font: 400 1.11rem/1.55 var(--font-display);
    white-space: pre-line;
  }
  .summary {
    margin-top: 0.7rem;
  }
  ul {
    list-style: none;
    padding: 0;
    margin: 0.6rem 0 0.15rem;
  }
  li {
    position: relative;
    padding-left: 1.35rem;
  }
  li::before {
    content: "–";
    position: absolute;
    left: 0;
    top: 0.21rem;
    font: 400 1.11rem/1.55 var(--font-display);
    color: var(--accent);
  }
  .wording {
    padding: 0.21rem 0.4rem;
    margin-left: -0.4rem;
    cursor: text;
  }
  .wording:hover {
    background: var(--paper-2);
  }
  .add {
    margin-left: 0.9rem;
    font-size: 0.92rem;
    min-height: 2rem;
  }
  .skills,
  .tags {
    margin-top: 0.2rem;
    color: var(--ink-muted);
  }
  .separator {
    margin-inline: 0.45rem;
  }
  .related,
  .tags button {
    font-size: 0.94rem;
    color: inherit;
    font-weight: 400;
    min-height: 1.95rem;
  }
  .tags button {
    margin-right: 1rem;
    font-style: italic;
  }
  small {
    display: block;
    margin-top: 0.25rem;
    font-size: 0.87rem;
  }
  .skill {
    padding: 0.68rem 0;
  }
  .skill .heading {
    align-items: center;
  }
  .skill h3 {
    font: 500 1.03rem/1.5 var(--font-body);
    letter-spacing: 0;
  }
  .skill .title {
    min-height: 2rem;
  }
  .skill .heading p {
    grid-column: 2;
    font-size: 0.94rem;
  }
  .links {
    padding: 0;
    border: none;
    color: var(--ink-muted);
  }
  .links summary {
    width: fit-content;
    padding: 0.15rem 0;
  }
  mark {
    background: var(--selected);
    color: var(--accent);
    text-decoration: underline;
    text-underline-offset: 0.18em;
  }
  @media (max-width: 960px) {
    .reading {
      gap: 1.8rem;
    }
    .heading {
      gap: 0.2rem 0.6rem;
    }
  }
  @media (max-width: 800px), (max-height: 500px) {
    .reading {
      display: block;
      padding-top: 0.6rem;
    }
    aside {
      position: static;
      max-height: none;
      margin-bottom: 1.2rem;
    }
    nav {
      display: flex;
      flex-wrap: wrap;
    }
    nav button {
      width: auto;
      padding: 0.24rem 0.45rem;
      min-height: 2.15rem;
    }
    .utilities {
      display: flex;
      flex-wrap: wrap;
      gap: .1rem .85rem;
      border: 0;
      padding: 0;
    }
    aside details,
    .utilities {
      padding: 0.2rem 0;
      margin: 0.25rem 0 0;
    }
    aside details[open] {
      padding-bottom: 0.65rem;
    }
  }
  @media (max-width: 560px) {
    nav {
      display: none;
    }
    .types {
      display: block;
    }
    .heading,
    .skill .heading {
      display: block;
    }
    .period {
      display: block;
      margin-top: 0.3rem;
    }
  }
</style>
