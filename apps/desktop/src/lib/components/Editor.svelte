<script lang="ts">
  import { onMount, tick } from "svelte";
  import { goto, replaceState } from "$app/navigation";
  import { page } from "$app/state";
  import {
    api,
    resumeUrl,
    type Placement,
    type Section,
  } from "$lib/api";
  import { changes, ask } from "$lib/changes.svelte";
  import { EditorSession } from "$lib/editorSession.svelte";
  import type { AssemblyDraft } from "$lib/assemblyDraft.svelte";
  import { placementTitle, warningLabel } from "$lib/text";
  import ResumeMenu from "./ResumeMenu.svelte";
  import DownloadNotice from "./DownloadNotice.svelte";
  import DocumentOutline from "./DocumentOutline.svelte";
  import SelectionPicker from "./SelectionPicker.svelte";
  import RemovalWarning from "./RemovalWarning.svelte";
  import ProofPages from "./ProofPages.svelte";
  import PageScale from "./PageScale.svelte";
  import LayoutTools from "./LayoutTools.svelte";
  import ItemForm from "./ItemForm.svelte";
  import SectionForm from "./SectionForm.svelte";
  import Share from "./Share.svelte";
  import Review from "./Review.svelte";

  let {
    id = "",
    draft,
    choices = [],
    back,
    refresh,
    warnings,
  }: {
    id?: string;
    draft?: AssemblyDraft;
    choices?: Section[];
    back?: () => void;
    refresh?: () => void;
    warnings: string[];
  } = $props();
  type Intent =
    | { editId: string }
    | { sectionId: string; kind: string; parentId?: string };
  let proof = $state<HTMLElement>();
  let sheets = $state<HTMLElement>();
  let heading = $state<HTMLHeadingElement>();
  let saveWarning = $state<HTMLDivElement>();
  const initial = page.state as {
    workspace?: {
      fitPage: boolean;
      intent?: Intent;
      expanded: string[];
      panelScroll: number;
      sheet: number;
      offset: number;
      mobileView: "outline" | "preview";
    };
    layout?: boolean;
  };
  let fitPage = $state(initial.workspace?.fitPage ?? true);
  let expanded = $state<string[]>(initial.workspace?.expanded ?? []);
  let editor = $state<HTMLFieldSetElement>();

  function jump(targetId: string) {
    const region = Array.from(
      proof?.querySelectorAll<HTMLElement>("[data-placement]") ?? [],
    ).find((el) => el.dataset.placement === targetId);
    if (!region || !proof || window.innerWidth <= 780) return;
    const box = region.getBoundingClientRect();
    const bounds = sheets?.getBoundingClientRect();
    if (box.top < (bounds?.top ?? 100) || box.bottom > (bounds?.bottom ?? window.innerHeight))
      region.scrollIntoView({ block: "center" });
  }
  async function focusForm(targetId?: string) {
    await tick();
    if (targetId) jump(targetId);
    const input =
      proof?.querySelector<HTMLTextAreaElement>("textarea") ??
      editor?.querySelector<HTMLElement>("input:not([type=hidden]), textarea");
    input?.focus({ preventScroll: true });
    if (
      editor &&
      (window.innerWidth <= 780 || editor.getBoundingClientRect().top < 65)
    )
      editor.scrollIntoView({ block: "start" });
  }
  function scrollPanelTop() {
    if (editor) {
      editor.scrollTop = 0;
      if (window.innerWidth <= 780) editor.scrollIntoView({ block: "start" });
    }
  }

  // EditorSession reads the initial id prop once; [resumeId]/+page.svelte keys on id.
  // svelte-ignore state_referenced_locally
  const session = new EditorSession(id, { jump, focusForm, scrollPanelTop }, draft);
  const download = session.download;
  const view = $derived(session.view);
  const doc = $derived(session.doc);
  const target = $derived(session.target);
  const canUndo = $derived(draft?.canUndo ?? view?.can_undo);
  const canRedo = $derived(draft?.canRedo ?? view?.can_redo);
  const blocked = $derived(draft?.blocked || session.stale);

  onMount(() => {
    if (draft) {
      session.choices = choices;
      heading?.focus({ preventScroll: true });
    } else void openDraft();
  });

  async function openDraft() {
    const { workspace, ...rest } = initial;
    if (workspace) replaceState("", rest);
    await session.run(async () => {
      session.choices = (await api("template.sections")).sections;
      await session.reload();
      if (session.view && initial.layout) session.mode = "layout";
    });
    if (!session.view || session.mode || !workspace) return;
    session.mobileView = workspace.mobileView;
    await tick();
    if (editor) editor.scrollTop = workspace.panelScroll;
    const sheet = sheets?.querySelectorAll<HTMLElement>(".sheet")[workspace.sheet];
    if (sheets && sheet) {
      sheets.scrollTop = sheet.getBoundingClientRect().top -
        sheets.getBoundingClientRect().top + sheet.offsetHeight * workspace.offset;
    }
    const intent = workspace.intent;
    if (!intent) heading?.focus({ preventScroll: true });
    else if ("editId" in intent) await editBlock(intent.editId);
    else {
      const section = doc?.sections.find((s) => s.id === intent.sectionId);
      if (section) session.author(intent.kind, section, undefined, intent.parentId);
    }
  }

  async function saveDraft(intent?: Intent) {
    if (!draft || changes.busy) return;
    if (blocked) {
      saveWarning?.focus();
      return;
    }
    if (intent && !(await ask("Save this draft to start editing?", "Save draft and edit"))) return;
    const container = sheets!;
    const top = container.getBoundingClientRect().top;
    const pages = Array.from(container.querySelectorAll<HTMLElement>(".sheet"));
    const sheet = Math.max(0, pages.findIndex((el) => el.getBoundingClientRect().bottom > top));
    const current = pages[sheet];
    const offset = current?.offsetHeight
      ? (top - current.getBoundingClientRect().top) / current.offsetHeight
      : 0;
    const workspace = {
      fitPage, intent, sheet, offset, expanded: $state.snapshot(expanded),
      panelScroll: editor?.scrollTop ?? 0,
      mobileView: session.mobileView,
    };
    const creation = draft;
    await session.run(async () => {
      const savedId = await creation.save();
      changes.dirty = changes.busy = false;
      await goto(resumeUrl(savedId), {
        replaceState: true,
        state: { warnings: $state.snapshot(warnings), workspace },
      });
    });
  }

  async function editBlock(blockId: string) {
    if (session.mode || changes.busy || !doc) return;
    if (draft && !doc.sections.some((s) => s.id === blockId))
      return saveDraft({ editId: blockId });
    if (blockId === "profile" || blockId === "profile/contact")
      session.editProfile();
    else
      for (const s of doc.sections) {
        if (s.id === blockId) {
          session.editSection(s);
          break;
        }
        const p = s.placements
          .flatMap((row) => [row, ...row.children])
          .find((row) => row.id === blockId);
        if (p) {
          if (
            ["bullet", "paragraph"].includes(p.kind) &&
            window.innerWidth > 780 &&
            view?.edit_regions.filter((pg) => pg.some((r) => r.id === p.id))
              .length === 1
          )
            session.inline = { text: p.fields.text };
          session.author(p.kind, s, p);
          break;
        }
      }
  }
  async function blockedPdf() {
    await session.run(() => session.reload());
    if (session.view) session.tool("layout");
  }
  function onKeydown(e: KeyboardEvent) {
    if (document.querySelector("dialog[open], :popover-open")) return;
    if (e.key === "Escape" && session.mode && !changes.busy && !e.defaultPrevented) {
      e.preventDefault();
      void session.cancel(true);
      return;
    }
    if (
      session.mode ||
      changes.busy ||
      e.defaultPrevented ||
      !(e.ctrlKey || e.metaKey) ||
      e.altKey ||
      e.target instanceof HTMLInputElement ||
      e.target instanceof HTMLTextAreaElement ||
      e.target instanceof HTMLSelectElement ||
      (e.target instanceof HTMLElement && e.target.isContentEditable)
    )
      return;
    const key = e.key.toLowerCase();
    if (key !== "z" && key !== "y") return;
    const redo = key === "y" || e.shiftKey;
    if (redo ? !canRedo : !canUndo) return;
    e.preventDefault();
    void session.mutate(redo ? "resume.redo" : "resume.undo");
  }
  function changeRoute(url: string) {
    changes.busy = false;
    return goto(url);
  }
  function formatWarning(w: { code: string; source_id: string | null; field: string }) {
    const label = warningLabel(w.code);
    if (w.code === "omitted_required_skill" && w.source_id) {
      const name =
        session.candidates.find((c) => c.source_id === w.source_id)?.title ??
        w.source_id;
      return `${label} · ${name}`;
    }
    return label;
  }
</script>

<svelte:window onkeydown={onKeydown} />
{#snippet outline(sectionOnly?: Section, parentOnly?: Placement)}
  {#if doc}
    <DocumentOutline
      {doc}
      unsaved={!!draft}
      bind:expanded
      choices={session.choices}
      {sectionOnly}
      {parentOnly}
      {jump}
      editSection={(s) => session.editSection(s)}
      removeSection={(s) => session.removeSection(s)}
      edit={(e) => session.leaveForm(() => session.edit(e))}
      author={(kind, s, p, parentId) =>
        session.leaveForm(() => {
          if (p) return editBlock(p.id);
          if (draft) return saveDraft({ kind, sectionId: s.id, parentId });
          session.author(kind, s, undefined, parentId);
        })}
      pick={(s, p) => session.leaveForm(() => session.pick(s, p))}
      share={(p) => session.leaveForm(() => session.showShare(p))}
    />
  {/if}
{/snippet}
{#if session.error}<p class="err" role="alert">{session.error}</p>{/if}
{#if session.stale}
  <button disabled={changes.busy} onclick={refresh}>Review fresh proposal</button>
{:else if session.error && !draft}
  <button
    onclick={async () => {
      if (!changes.dirty || (await ask("Discard unsaved changes and reload?")))
        void session.run(() => session.reload());
    }}
  >
    Reload saved version
  </button>{/if}
{#if !view && !session.error}<p>Opening résumé…</p>{/if}
{#if view && doc}
  <div class="row toolbar">
    <h1 tabindex="-1" bind:this={heading}>{view.label}</h1>
    <small>{draft ? "Unsaved draft" : "Revision " + view.revision}</small>
    {#if !session.mode}
      <span class="count">{view.page_count} {view.page_count === 1 ? "page" : "pages"}</span>
    {/if}
    <div class:mobile-hidden={session.mobileView === "outline"}>
      <PageScale bind:fitPage />
    </div>
    {#if !session.mode}
      <div class="undo-redo">
        <button
          aria-keyshortcuts="Control+Z Meta+Z"
          disabled={changes.busy || !canUndo}
          onclick={() => session.mutate("resume.undo")}
        >
          Undo
        </button>
        <button
          aria-keyshortcuts="Control+Shift+Z Control+Y Meta+Shift+Z Meta+Y"
          disabled={changes.busy || !canRedo}
          onclick={() => session.mutate("resume.redo")}
        >
          Redo
        </button>
      </div>
      {#if draft}
        <button class="primary" disabled={changes.busy || blocked}
          onclick={() => saveDraft()}>Save draft</button
        >
      {:else}
        <ResumeMenu
          draft={view}
          layout={blockedPdf}
          {download}
          saved={(receipt) => {
            session.receipts.unshift(receipt);
            session.notice = "";
          }}
        />
        <button
          disabled={changes.busy}
          aria-label="Résumé actions"
          onclick={() => session.tool("actions")}>•••</button
        >
      {/if}
    {/if}
  </div>
  {#if session.notice}<p role="status">{session.notice}</p>{/if}
  <DownloadNotice {download} />
  <div class="mobile-switch" role="group" aria-label="Editor view">
    <button
      type="button"
      aria-pressed={session.mobileView === "outline"}
      onclick={() => (session.mobileView = "outline")}
    >
      {session.mode === "layout" ? "Layout" : session.mode ? "Editor" : "Outline"}
    </button>
    <button
      type="button"
      aria-pressed={session.mobileView === "preview"}
      onclick={() => (session.mobileView = "preview")}
    >
      Page preview
    </button>
  </div>
  {#if !session.mode && draft?.blocked}
    <div class="row warn overflow" tabindex="-1" bind:this={saveWarning}>
      {#if draft.empty && draft.origin.mode === "automatic"}
        <span>Add a Library entry or change setup before saving this résumé.</span>
      {:else}
        <span>{view.page_count} pages · target {doc.page_target} · Remove content or change the target to save.</span>
        <button class="text" onclick={back}>Change target</button>
      {/if}
    </div>
  {/if}
  <div class="workspace editor" class:tools={!!session.mode}>
    <fieldset
      bind:this={editor}
      data-order-scroll
      disabled={changes.busy}
      class="stack"
      class:panel={!!session.mode}
      class:index={!session.mode}
      class:mobile-hidden={session.mobileView === "preview"}
    >
      {#if session.mode === "item"}
        <ItemForm
          invalidate={() => {
            session.preview = undefined;
            download.clear();
            session.notice = "";
          }}
          draft={view}
          done={() => session.reload()}
          kind={session.kind}
          bind:inline={session.inline}
          item={session.item}
          parent={session.parent}
          section={session.section?.id ?? ""}
          save={async (e, dry) => {
            await session.edit(e, dry);
            return !session.error;
          }}
          cancel={() => session.close(true)}
          >{#snippet included()}{@render outline(
              session.section,
              session.item,
            )}{/snippet}</ItemForm
        >
      {:else if session.share}
        <Share
          item={session.share}
          draft={view}
          done={() => session.reload()}
          cancel={() => void session.cancel(true)}
        />
      {:else if session.mode === "section" && session.section}
        <form
          class="stack"
          oninput={() => (session.sectionDirty = changes.dirty = true)}
          onsubmit={(e) => {
            e.preventDefault();
            void session.saveSection();
          }}
        >
          <SectionForm bind:section={session.section} choices={session.choices} /><button class="primary">
            Save section
          </button>
        </form>
        <h3>Included</h3>
        {@render outline(session.section)}
      {:else if session.mode === "remove" && session.section}
        <p>
          Remove {session.section.title} and its contents from this résumé?
        </p>
        <ul>
          {#each session.section.placements as p}<li>
              {placementTitle(p)}{#if p.children.length}<ul>
                  {#each p.children as c}<li>
                      {placementTitle(c)}
                    </li>{/each}
                </ul>{/if}
            </li>{/each}
        </ul>
        <button
          class="danger"
          onclick={() =>
            session.edit({
              op: "remove_section",
              section_id: session.section!.id,
              remove_placements: true,
            })}
        >
          Remove with content
        </button>
      {:else if session.mode === "picker"}
        <div class="picker-panel">
          <h2>
            {session.item ? "Choose for " + placementTitle(session.item)
              : session.section ? "Choose for " + session.section.title
              : "Add from Library"}
          </h2>
          <div class="picker-list">
            <SelectionPicker
              scoped={!!session.section}
              sections={session.section ? [session.section] : doc.sections}
              within={session.item}
              suggestions={session.suggestions}
              candidates={session.candidates}
              trimmed={draft?.proposal.report.trimmed}
              change={(edits, removed) => {
                session.selection = edits;
                session.removals = removed;
                session.preview = undefined;
                changes.dirty = !!draft || !!edits.length;
              }}
            />
            <RemovalWarning items={session.removals} />
          </div>
          <div class="row picker-actions">
            {#if session.selection.length}
              <small role="status">{session.selection.filter((e) => e.op === "add_evidence").length} added · {session.removals.length} removed</small>
              <button onclick={() => void session.cancel(true)}>Cancel</button>
            {/if}
            <button class="primary" onclick={() => void session.applySelection()}
              >{!session.selection.length
                ? "Done"
                : session.preview
                  ? "Apply selection"
                  : "Preview changes"}</button
            >
          </div>
        </div>
      {:else if session.mode === "layout" || session.mode === "style"}
        <LayoutTools
          {view}
          gallery={session.mode === "style"}
          bind:preview={session.preview}
          run={(fn) => session.run(fn)}
          done={() => session.reload()}
          cuts={() => session.leaveForm(() => session.fit("resume.refit"))}
          cancel={() => void session.cancel(true)}
        />
      {:else if session.mode === "resume.refill" || session.mode === "resume.refit"}
        <h2>
          {session.mode === "resume.refit"
            ? "Suggested cuts"
            : "Suggested additions"}
        </h2>
        {#if !session.preview}
          {@const command = session.mode}
          <button class="primary" onclick={() => session.fit(command)}>Refresh suggestions</button>
        {:else}
        <p>
          Before · {view.page_count}
          {view.page_count === 1 ? "page" : "pages"}<br />After · {session
            .preview?.page_count}
          {session.preview?.page_count === 1 ? "page" : "pages"}
        </p>
        {#if session.proposal.length}<ul>
            {#each session.proposal as text}<li>{text}</li>{/each}
          </ul>{:else}<p>No changes suggested.</p>{/if}
        <button
          disabled={!session.proposal.length}
          class="primary"
          onclick={() => void session.applyProposal()}
        >
          Apply proposed changes
        </button>
        {/if}
      {:else if session.mode === "actions"}
        <h2>Résumé actions</h2>
        <form
          class="stack"
          onsubmit={(e) => {
            e.preventDefault();
            if (
              session.label.trim() &&
              session.label !== view?.label &&
              !session.name
            )
              void session.edit({ op: "rename", label: session.label.trim() });
          }}
        >
          <label
            >Résumé name<input
              required
              disabled={!!session.name}
              bind:value={session.label}
              oninput={(e) =>
                (changes.dirty = e.currentTarget.value !== view?.label)}
            /></label
          >
          {#if session.label !== view.label}<button
              disabled={!session.label.trim()}>Save name</button
            >{/if}
        </form>
        <details>
          <summary>Save a copy or template</summary>
          <div class="stack">
            <label>
              Name<input
                bind:value={session.name}
                disabled={session.label !== view.label}
                oninput={(e) => (changes.dirty = !!e.currentTarget.value)}
              />
            </label>
            <button
              disabled={!session.name.trim()}
              onclick={() =>
                session.run(async () => {
                  await api("template.save", {
                    resume_id: id,
                    name: session.name.trim(),
                  });
                  session.notice = "Template saved";
                  changes.dirty = false;
                  session.name = "";
                })}
            >
              Save as template
            </button>
            <button
              disabled={!session.name.trim()}
              onclick={() =>
                session.run(async () => {
                  const copy = await api("resume.duplicate", {
                    resume_id: id,
                    label: session.name.trim(),
                  });
                  changes.dirty = false;
                  await changeRoute(resumeUrl(copy.resume_id));
                })}
            >
              Duplicate résumé
            </button>
          </div>
        </details>
        <button
          class="danger"
          disabled={changes.dirty}
          onclick={async () => {
            if (
              await ask(
                "Delete this résumé, its history and download receipts? Library entries and exported files will stay intact.",
              )
            )
              void session.run(async () => {
                await api("resume.delete", session.revision);
                await changeRoute("/build");
              });
          }}
        >
          Delete résumé
        </button>
        <details>
          <summary>Build details</summary>
          <p>
            {doc.style.name} · {doc.page_target
              ? "Page target " + doc.page_target
              : "Unlimited pages"}
          </p>
          {#if doc.confirmed_skills}<p>
              {doc.confirmed_skills.length} confirmed {doc.confirmed_skills
                .length === 1
                ? "skill"
                : "skills"}
            </p>{/if}
        </details>
      {:else if session.mode === "review"}
        <h2>Compare with Library</h2>
        <Review
          {view}
          open={(blockId) => {
            session.close();
            void editBlock(blockId);
          }}
          ack={(issue_ids) => session.mutate("resume.acknowledge", { issue_ids })}
          edit={(op) => session.edit(op)}
        />
        <button onclick={() => session.compare(true)}>Check links</button>
      {:else}
        <div class="index-head">
          <strong>Sections</strong>
          {#if draft}
            <button class="text" onclick={back}>Back to setup</button>
          {/if}
        </div>
        {#if draft?.empty && !draft.blocked}
          <p class="muted">
            Choose entries from your Library or add a section to start writing.
          </p>
        {/if}
        {#if !doc.sections.some((s) => !s.hidden)}
          <button class="primary" onclick={() => session.pick()}>Add from Library</button>
        {/if}
        {@render outline()}
        {#if doc.sections.some((s) => !s.hidden)}
          <button class="text add-library" onclick={() => session.pick()}
            >Add from Library</button
          >
        {/if}
        <button class="tool" onclick={() => editBlock("profile")}
          >Contact details</button
        >
        {#if draft}
          <div class="tool-group">
            <a href="/build">Cancel</a>
          </div>
          {#if draft.proposal.report.low_fit_fallback}
            <p class="warn">Few matches. Ablebase used general priorities{doc.confirmed_skills?.length ? " with your confirmed skills" : ""}.</p>
          {/if}
          {#each view.warnings.filter((w) => w.code !== "page_overflow") as w}
            <p class="warn">{warningLabel(w.code)} {draft.proposal.candidates.find((c) => c.source_id === w.source_id)?.title ?? w.field}</p>
          {/each}
        {:else}
          <div class="tool-group">
            <button
              class="tool"
              aria-label="Style"
              onclick={() => session.tool("style")}
              >Style <span>{doc.style.name}</span></button
            >
            <button
              class="tool"
              aria-label="Layout"
              onclick={() => session.tool("layout")}
              >Layout <span
                >{view.page_count}
                {view.page_count === 1 ? "page" : "pages"}</span
              ></button
            >
          </div>
          <button id="compare-library" class="tool" onclick={() => session.compare()}
            >Compare with Library{#if view.warnings.length}<span
                >{view.warnings.length} to review</span
              >{:else if view.differences.length}<span
                >{view.differences.length}</span
              >{/if}</button
          >
          <details class="suggest">
            <summary>Content suggestions</summary>
            <button class="tool" onclick={() => session.fit("resume.refill")}
              >Suggest additions</button
            >
            <button class="tool" onclick={() => session.fit("resume.refit")}
              >Suggest cuts</button
            >
          </details>
        {/if}
        {#if doc.posting}<details>
            <summary>Saved posting</summary>
            <pre>{doc.posting}</pre>
          </details>{/if}
        {#if warnings.length}<details open>
            <summary>Build notes</summary>{#each warnings as w}<p>{w}</p>{/each}
          </details>{/if}
        {#if session.receipts.length}<details>
            <summary>
              Export receipts ({session.receipts.length})
            </summary>{#each session.receipts as r}<p>
                {r.path} · revision {r.revision}
              </p>
              <code>{r.sha256}</code>{/each}
          </details>{/if}
      {/if}
      {#if session.mode && !["item", "shared", "style", "layout", "picker"].includes(session.mode)}<button
          onclick={() => void session.cancel(true)}
        >
          {["actions", "review"].includes(session.mode) ? "Done" : "Cancel"}
        </button>{/if}
    </fieldset>
    <section
      class="stack proof"
      class:mobile-hidden={session.mobileView === "outline"}
      bind:this={proof}
    >
      {#if !session.mode && !draft?.blocked && doc.page_target && view.page_count > doc.page_target}
        <div class="row warn overflow">
          <span
            >{view.page_count} pages · target {doc.page_target}{doc.strict_fit
              ? " · PDF download paused"
              : ""}</span
          >
          <button class="text" onclick={draft ? back : () => session.tool("layout")}
            >{draft ? "Change target" : "Adjust layout"}</button
          >
        </div>
      {:else if session.mode}
        <div class="row">
          <h2>
            {session.inline
              ? "Editing on page"
              : session.preview
                ? "Unsaved preview"
                : "PDF preview"}
          </h2>
          <span>
            {target?.page_count}
            {target?.page_count === 1
              ? "page"
              : "pages"}{#if target?.warnings.length}
              · {target.warnings.length}
              {target.warnings.length === 1 ? "warning" : "warnings"}{/if}
          </span>
        </div>
      {/if}
      {#if session.preview?.warnings.some((w) => session.mode !== "layout" || w.code !== "page_overflow")}<div
          class="warn"
        >
          {#each session.preview.warnings.filter((w) => session.mode !== "layout" || w.code !== "page_overflow") as w}<p
            >
              {formatWarning(w)}
            </p>{/each}
        </div>{/if}{#if session.preview && !session.preview.fit && view.page_count !== session.preview.page_count}<small
        >{draft ? "Before changes" : "Saved version"} · {view.page_count}
          {view.page_count === 1 ? "page" : "pages"}</small
        >{/if}
      {#if target}
        <div class="sheets" bind:this={sheets}>
          <ProofPages
            {fitPage}
            preview={target}
            inline={session.inline}
            typeText={(text) => {
              if (session.inline) session.inline.text = text;
              changes.dirty = true;
            }}
            active={session.item?.id ?? session.section?.id}
            edit={session.mode || changes.busy ? undefined : editBlock}
          />
        </div>
      {/if}
    </section>
  </div>
{/if}

<style>
  .toolbar {
    margin-bottom: 1.5rem;
    padding-bottom: 1.2rem;
    border-bottom: 2px solid var(--ink);
  }
  .toolbar h1 {
    font: 2.24rem/1.15 var(--font-display);
    letter-spacing: -0.045em;
    overflow-wrap: anywhere;
    min-width: 0;
  }
  .toolbar h1:focus {
    outline: none;
  }
  .toolbar small, .count {
    color: var(--ink-muted);
    margin-right: 0.3rem;
    font-size: 0.9rem;
  }
  .undo-redo {
    display: flex;
    gap: inherit;
  }
  .toolbar button:not(.primary) {
    background: none;
    border-color: transparent;
  }
  .toolbar button:not(.primary):enabled:hover {
    background: var(--paper-2);
  }
  .mobile-switch {
    display: none;
    gap: 0.45rem;
    margin-bottom: 0.85rem;
  }
  .editor {
    grid-template-columns: minmax(19rem, 30%) minmax(0, 1fr);
    gap: clamp(1.5rem, 4vw, 4rem);
  }
  .editor.tools {
    grid-template-columns: minmax(338px, 32%) minmax(0, 1fr);
    gap: 2rem;
  }
  .picker-panel {
    height: max(17rem, calc(100dvh - 15rem));
    display: grid;
    grid-template-rows: auto minmax(0, 1fr) auto;
    grid-template-columns: minmax(0, 1fr);
    gap: 0.7rem;
  }
  .picker-list {
    overflow: auto;
    padding: 0.3rem;
  }
  .picker-actions {
    padding-top: 0.75rem;
    border-top: 1px solid var(--line);
    justify-content: flex-end;
  }
  .picker-actions small {
    width: 100%;
    color: var(--ink-muted);
  }
  fieldset {
    position: sticky;
    top: 5rem;
    max-height: max(20rem, calc(100dvh - 12rem));
    overflow: auto;
    scroll-margin-top: 5rem;
    grid-template-columns: minmax(0, 1fr);
    overscroll-behavior: auto;
  }
  .index {
    gap: 0.05rem;
    padding: 0.15rem 0.25rem;
  }
  .index-head,
  .tool,
  .overflow {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.45rem;
  }
  .index-head {
    min-height: 2.6rem;
    padding-inline: 0.55rem;
  }
  .overflow[tabindex] {
    margin-bottom: 0.75rem;
    scroll-margin-top: 6rem;
  }
  .index-head strong {
    font-size: 0.78rem;
    letter-spacing: 0.07em;
    text-transform: uppercase;
    color: var(--ink-muted);
  }
  .index button {
    font-size: 0.94rem;
    text-align: left;
    padding: 0.5rem 0.55rem;
  }
  .add-library {
    margin-top: 0.45rem;
    font-weight: 600;
  }
  .tool {
    background: none;
    border-color: transparent;
    width: 100%;
    font-weight: 400;
  }
  .tool:hover {
    background: var(--paper-2);
  }
  .tool span {
    color: var(--ink-muted);
    text-align: right;
    overflow-wrap: anywhere;
    min-width: 0;
    max-width: 50%;
  }
  .tool-group {
    margin: 0.75rem 0;
    padding: 0.75rem 0;
    border-block: 1px solid var(--line);
  }
  .tool-group a {
    display: inline-block;
    padding: 0.5rem 0.55rem;
  }
  .index details {
    border: none;
    padding: 0.35rem 0.6rem;
    font-size: 0.93rem;
  }
  .index summary {
    font-weight: 400;
    color: var(--ink);
  }
  .proof {
    align-content: start;
    gap: 1rem;
    grid-template-columns: minmax(0, 1fr);
  }
  .sheets {
    container-type: size;
    --page-height: 100cqh;
    height: max(20rem, calc(100dvh - 12rem));
    overflow: auto;
    display: grid;
    grid-auto-rows: max-content;
    grid-template-columns: minmax(0, 1fr);
    gap: 1rem;
    align-content: start;
    background: var(--paper-2);
    padding: 0.5rem;
  }
  .proof:has(> .row) .sheets {
    height: max(20rem, calc(100dvh - 16rem));
  }
  .proof h2 {
    font-size: 1.36rem;
  }
  .proof :global([data-placement]) {
    scroll-margin-top: 6rem;
  }
  @media (max-width: 780px) {
    .proof .sheets, .proof:has(> .row) .sheets {
      height: max(20rem, calc(100dvh - 21rem));
    }
    .toolbar {
      gap: 0.35rem;
      margin-bottom: 0.8rem;
      padding-bottom: 0.65rem;
    }
    .toolbar button {
      padding-inline: 0.45rem;
    }
    .toolbar h1 {
      font-size: 1.9rem;
    }
    .mobile-switch {
      display: flex;
    }
    .mobile-hidden {
      display: none;
    }
    .editor,
    .editor.tools {
      grid-template-columns: minmax(0, 1fr);
      gap: 1.1rem;
    }
    fieldset {
      position: static;
      max-height: none;
      overflow: visible;
      scroll-margin-top: 6rem;
    }
    .picker-panel {
      height: max(19rem, calc(100dvh - 22rem));
    }
    .index {
      padding: 0;
    }
  }
</style>
