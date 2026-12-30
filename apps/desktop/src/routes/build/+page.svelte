<script lang="ts">
  import { onMount, tick } from "svelte";
  import { beforeNavigate, goto } from "$app/navigation";
  import { api, resumeUrl, type SavedResume } from "$lib/api";
  import { getView } from "$lib/library.svelte";
  import { changes } from "$lib/changes.svelte";
  import { fold } from "$lib/text";
  import { Download } from "$lib/download.svelte";
  import BrowseToolbar from "$lib/components/BrowseToolbar.svelte";
  import ResumeMenu, {
    type ManagementAction,
  } from "$lib/components/ResumeMenu.svelte";
  import DownloadNotice from "$lib/components/DownloadNotice.svelte";

  const view = getView()().resumes;
  const download = new Download();
  const byName = new Intl.Collator(undefined, {
    numeric: true,
    sensitivity: "base",
  });
  const terms = $derived(fold(view.query).split(/\s+/).filter(Boolean));
  let resumes = $state<SavedResume[]>([]);
  let loaded = $state(false),
    error = $state(""),
    formError = $state("");
  let dialog: HTMLDialogElement;
  let search = $state<HTMLInputElement>();
  let selected = $state<SavedResume>();
  let action = $state<ManagementAction>("rename"),
    label = $state("");
  let announcement = $state("");
  const rows = $derived.by(() => {
    const matches = resumes.filter((d) => {
      const text = fold(d.label);
      return terms.every((term) => text.includes(term));
    });
    if (view.sort === "name")
      return matches.sort((a, b) => byName.compare(a.label, b.label));
    if (view.sort === "created")
      return matches.sort(
        (a, b) => Date.parse(b.created_at) - Date.parse(a.created_at),
      );
    // The dispatcher returns last edit first, including its stable tie order.
    return matches;
  });

  function dateLabel(value: string) {
    const day = new Date(value);
    if (Number.isNaN(day.valueOf())) return value;
    const now = new Date();
    if (now.toDateString() === day.toDateString()) return "Today";
    const yesterday = new Date(now);
    yesterday.setDate(now.getDate() - 1);
    if (yesterday.toDateString() === day.toDateString()) return "Yesterday";
    return day.toLocaleDateString(undefined, {
      month: "short",
      day: "numeric",
      year: day.getFullYear() === now.getFullYear() ? undefined : "numeric",
    });
  }
  function resetPosition() {
    announcement = "";
    view.selected = "";
    view.scroll = 0;
    window.scrollTo(0, 0);
  }
  function focusRow(id: string, restore = false) {
    const target = document.getElementById("draft-" + id);
    if (target) {
      target.focus({ preventScroll: true });
      if (!restore) target.scrollIntoView({ block: "nearest" });
    } else if (!restore) {
      (resumes.length
        ? search
        : document.getElementById("new-resume")
      )?.focus();
    }
  }
  async function load(restore = false) {
    error = "";
    try {
      resumes = (await api("resume.list")).resumes;
      loaded = true;
      if (!resumes.length) view.query = "";
      if (restore) {
        await tick();
        window.scrollTo(0, view.scroll);
        if (view.selected) focusRow(view.selected, true);
      }
    } catch (e) {
      error = String(e);
    }
  }
  onMount(() => {
    void load(true);
  });
  beforeNavigate(() => {
    view.scroll = window.scrollY;
  });

  async function manage(draft: SavedResume, next: ManagementAction) {
    if (changes.busy) return;
    view.selected = draft.resume_id;
    announcement = "";
    selected = draft;
    action = next;
    formError = "";
    label = action === "duplicate" ? "Copy of " + draft.label : draft.label;
    download.clear();
    await tick();
    dialog.showModal();
    dialog.querySelector("input")?.select();
  }
  function close() {
    changes.dirty = false;
    dialog.close();
    selected = undefined;
    if (formError) void load();
  }
  async function submit() {
    if (!selected || changes.busy) return;
    const { resume_id, revision } = selected;
    const currentIndex = rows.indexOf(selected);
    const next = rows[currentIndex + 1] ?? rows[currentIndex - 1];
    changes.busy = true;
    formError = "";
    try {
      const name = label.trim();
      if (action === "duplicate") {
        const copy = await api("resume.duplicate", { resume_id, label: name });
        close();
        changes.busy = false;
        try {
          await goto(resumeUrl(copy.resume_id));
        } catch (e) {
          await load();
          error = String(e);
        }
        return;
      }
      const expected = { resume_id, expected_revision: revision };
      if (action === "delete") {
        await api("resume.delete", expected);
        announcement = "Deleted " + selected.label;
      } else {
        await api("resume.edit", {
          ...expected,
          edits: [{ op: "rename", label: name }],
        });
        announcement = "Renamed to " + name;
      }
      close();
      await load();
      view.selected = action === "delete" ? (next?.resume_id ?? "") : resume_id;
      changes.busy = false;
      await tick();
      focusRow(view.selected);
    } catch (e) {
      formError = e instanceof Error ? e.message : String(e);
    } finally {
      changes.busy = false;
    }
  }
</script>

<BrowseToolbar
  title="Résumés"
  label="Search résumés"
  sortLabel="Sort résumés"
  bind:search
  bind:query={view.query}
  bind:sort={view.sort}
  change={resetPosition}
  empty={!resumes.length}
  options={[
    ["recent", "Last edited"],
    ["name", "Name A–Z"],
    ["created", "Date created"],
  ]}
>
  <a
    id="new-resume"
    class="primary new-link"
    class:disabled={changes.busy}
    aria-disabled={changes.busy}
    href="/build/new">New résumé</a
  >
</BrowseToolbar>

<div class="announcement" role="status" aria-atomic="true">
  {announcement ||
    (loaded && rows.length
      ? rows.length + (rows.length === 1 ? " résumé" : " résumés")
      : "")}
</div>

{#if error}
  <div class="row issue">
    <p class="err" role="alert">{error}</p>
    <button onclick={() => load()}>Retry</button>
  </div>
{:else if !loaded}
  <p class="muted issue" role="status">Loading résumés…</p>
{:else if !resumes.length}
  <p class="empty" role="status">No saved résumés yet.</p>
{:else if !rows.length}
  <div class="empty">
    <h2>No matching résumés</h2>
    <button
      class="text"
      onclick={() => {
        view.query = "";
        resetPosition();
        search?.focus();
      }}>Clear search</button
    >
  </div>
{:else}
  <ul aria-label="Saved résumés">
    {#each rows as draft (draft.resume_id)}
      {@const created = view.sort === "created"}
      {@const value = created ? draft.created_at : draft.updated_at}
      {@const stamp =
        (created ? "Created " : "Edited ") + new Date(value).toLocaleString()}
      <li>
        <a
          id={"draft-" + draft.resume_id}
          href={resumeUrl(draft.resume_id)}
          onfocus={() => (view.selected = draft.resume_id)}
          onclick={() => (view.selected = draft.resume_id)}
        >
          <span>{draft.label}</span>
          <time datetime={value} aria-label={stamp} title={stamp}
            >{dateLabel(value)}</time
          >
        </a>
        <ResumeMenu {draft} {download} manage={(a) => manage(draft, a)} />
      </li>
    {/each}
  </ul>
{/if}

<DownloadNotice {download} />

<dialog
  bind:this={dialog}
  aria-labelledby="manage-title"
  oncancel={(e) => {
    e.preventDefault();
    if (!changes.busy) close();
  }}
>
  {#if selected}
    <form
      onsubmit={(e) => {
        e.preventDefault();
        void submit();
      }}
    >
      <fieldset disabled={changes.busy} class="stack">
        <h2 id="manage-title">
          {action === "delete"
            ? "Delete résumé?"
            : action === "rename"
              ? "Rename résumé"
              : "Duplicate résumé"}
        </h2>
        {#if action === "delete"}
          <p>
            “{selected.label}”, its history and download receipts will be
            deleted. Library entries and exported files will stay intact.
          </p>
        {:else}
          <label
            >Résumé name<input
              required
              bind:value={label}
              aria-describedby={formError ? "manage-error" : undefined}
              oninput={() => (changes.dirty = true)}
            /></label
          >
        {/if}
        {#if formError}<p id="manage-error" class="err" role="alert">
            {formError}
          </p>{/if}
        <div class="row">
          <button type="button" onclick={close}>Cancel</button>
          {#if action === "delete"}
            <button class="danger">Delete résumé</button>
          {:else}
            <button
              class="primary"
              disabled={!label.trim() ||
                (action === "rename" && label.trim() === selected.label)}
              >{action === "rename" ? "Save name" : "Create copy"}</button
            >
          {/if}
        </div>
      </fieldset>
    </form>
  {/if}
</dialog>

<style>
  .announcement {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
  }
  ul {
    list-style: none;
    padding: 0;
    margin: 0;
  }
  li,
  li a {
    display: flex;
    align-items: center;
    gap: 1.45rem;
  }
  li {
    border-bottom: 1px solid var(--line);
  }
  li a {
    flex: 1;
    min-width: 0;
    justify-content: space-between;
    color: var(--ink);
    padding: 1.25rem 0;
    scroll-margin-block: 1rem;
  }
  li span {
    font: 400 clamp(1.26rem, 1.8vw, 1.55rem)/1.22 var(--font-display);
    letter-spacing: -0.024em;
    overflow-wrap: anywhere;
  }
  li time {
    color: var(--ink-muted);
    font-size: 0.92rem;
    font-variant-numeric: tabular-nums;
    flex-shrink: 0;
  }
  li a:hover,
  li a:focus-visible {
    color: var(--accent);
    text-decoration: none;
  }
  dialog {
    width: 28rem;
  }
  dialog .row {
    justify-content: flex-end;
    margin-top: 0.45rem;
  }
  .empty {
    padding: 4.5rem 0;
    text-align: center;
    color: var(--ink-muted);
  }
  .issue {
    margin-top: 1rem;
  }
  .new-link {
    display: inline-flex;
    align-items: center;
    padding: 0.55rem 1.05rem;
    border-radius: var(--radius);
    background: var(--fill);
    color: white;
    font-weight: 600;
    text-decoration: none;
    white-space: nowrap;
  }
  .new-link:hover {
    background: var(--fill-hover);
    text-decoration: none;
  }
  .new-link.disabled {
    opacity: 0.6;
    pointer-events: none;
  }
  @media (max-width: 560px) {
    li {
      gap: 0.8rem;
    }
    li a {
      flex-direction: column;
      gap: 0.28rem;
      align-items: start;
      padding: 0.95rem 0;
    }
    li span {
      max-width: 100%;
    }
  }
</style>
