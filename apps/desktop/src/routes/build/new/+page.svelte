<script lang="ts">
  import { onMount, tick } from "svelte";
  import { goto } from "$app/navigation";
  import {
    api,
    resumeUrl,
    type Params,
    type Assembly,
    type MatchReview,
    type Section,
    type Template,
  } from "$lib/api";
  import { ask, changes } from "$lib/changes.svelte";
  import TemplateGallery from "$lib/components/TemplateGallery.svelte";
  import SkillReview from "$lib/components/SkillReview.svelte";
  import SectionForm from "$lib/components/SectionForm.svelte";
  import SelectionPicker from "$lib/components/SelectionPicker.svelte";
  import AssemblyOrder from "$lib/components/AssemblyOrder.svelte";
  import ProofPages from "$lib/components/ProofPages.svelte";
  import PageTargetFields from "$lib/components/PageTargetFields.svelte";
  import RemovalWarning from "$lib/components/RemovalWarning.svelte";
  import { warningLabel } from "$lib/text";

  let templates = $state<Template[]>([]),
    choices = $state<Section[]>([]),
    suggestions = $state<Section[]>([]);
  let label = $state("My résumé"),
    selected = $state(""),
    pages = $state(1),
    targetReset = $state(0),
    strict = $state(false);
  let manual = $state(false),
    posting = $state(""),
    matches = $state<MatchReview>(),
    confirmed = $state<string[]>([]);
  let sections = $state<Section[]>([]),
    custom = $state(false),
    choice = $state(0);
  let error = $state(""),
    ready = $state(false),
    reviewing = $state(false),
    stale = $state(false),
    order = $state(false);
  let proposal = $state<Assembly>(),
    base = $state<Params>({}),
    sourceKey = $state(""),
    edits = $state<Params[]>([]),
    pending = $state<Params[]>([]),
    removed = $state<string[]>([]),
    query = $state("");
  let heading: HTMLHeadingElement;
  const design = $derived(templates.find((t) => t.template_id === selected));
  const target = $derived(pages);
  const tailored = $derived(!manual && !!posting.trim());
  const structure = $derived({
    mode: manual ? "manual" : "automatic",
    ...(custom ? { sections } : {}),
    ...(tailored ? { posting, confirmed_skills: confirmed } : {}),
  });
  const key = $derived(JSON.stringify(structure));
  const calculated = $derived(proposal?.document.sections ?? []);
  const noContent = $derived(
    !calculated.some(
      (s) =>
        !s.hidden &&
        s.placements.some(
          (p) => !p.hidden && (p.kind !== "skill_group" || p.children.length),
        ),
    ),
  );
  const needsReview = $derived(tailored && !matches);
  const notes = $derived(
    proposal?.report.warnings.filter(
      (message) => !message.startsWith("PDF exceeds the "),
    ) ?? [],
  );
  const blocked = $derived(
    !!pending.length ||
      stale ||
      (!manual && noContent) ||
      !!(strict && proposal?.overflow_pages),
  );
  function dirty() {
    changes.dirty = true;
  }
  function resetRules() {
    custom = false;
    sections = manual ? [] : $state.snapshot(suggestions);
  }
  function path(value: boolean) {
    if (value === manual) return;
    manual = value;
    if (!custom) resetRules();
    dirty();
  }
  function ruleChange() {
    custom = true;
    dirty();
  }
  function move(i: number, delta: number) {
    const [s] = sections.splice(i, 1);
    sections.splice(i + delta, 0, s);
    ruleChange();
  }
  function addSection() {
    sections.push({
      ...$state.snapshot(choices[choice]),
      id: crypto.randomUUID(),
    });
    ruleChange();
  }
  function applySetup() {
    if (!design) return;
    sections = $state.snapshot(design.sections);
    custom = true;
    pages = design.page_target;
    targetReset++;
    if (!pages) strict = false;
    dirty();
  }
  async function run(fn: () => Promise<void>) {
    if (changes.busy) return;
    error = "";
    changes.busy = true;
    try {
      await fn();
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
      if (error.includes("conflict:")) stale = true;
    } finally {
      changes.busy = false;
    }
  }
  async function load() {
    const [list, settings, options, blank] = await Promise.all([
      api("template.list"),
      api("library.settings"),
      api("template.sections"),
      api("resume.assemble", {
        mode: "manual",
        label: "Preview",
        page_target: 0,
      }),
    ]);
    if (!("suggestions" in blank))
      throw Error("Could not read Library suggestions.");
    choices = options.sections;
    templates = list.templates;
    selected = settings.default_template_id;
    suggestions = blank.suggestions;
    resetRules();
    const preset = templates.find((t) => t.template_id === selected);
    if (!preset) throw Error("Default style unavailable.");
    pages = preset.page_target;
    ready = true;
  }
  onMount(() => {
    void run(load);
  });
  async function skills() {
    const data = await api("resume.match", { posting });
    matches = data;
    confirmed = data.matched.map((m) => m.skill_id);
    dirty();
  }
  function request(origin: Params, items: Params[], basis?: string) {
    return {
      ...origin,
      label: label.trim(),
      strict_fit: strict,
      ...(basis ? { basis_id: basis, edits: items } : {}),
    };
  }
  async function show(result: Assembly, next: Params[]) {
    proposal = result;
    edits = next;
    pending = [];
    removed = [];
    stale = false;
    dirty();
    if (!reviewing) {
      reviewing = true;
      order = false;
      await tick();
      heading?.focus();
      window.scrollTo(0, 0);
    }
  }
  async function preview(fresh = false) {
    if (!design || needsReview) return;
    const reuse = !fresh && proposal && sourceKey === key;
    if (
      !reuse &&
      proposal &&
      !(await ask("Replace the current selection with a new proposal?"))
    )
      return;
    const origin = reuse
      ? base
      : { ...structure, template_id: selected, page_target: target };
    const next = reuse ? [...edits] : [];
    if (reuse && proposal) {
      if (
        JSON.stringify(proposal.document.style) !== JSON.stringify(design.style)
      )
        next.push({ op: "set_style", style: design.style });
      if (proposal.document.page_target !== target)
        next.push({ op: "set_page_target", page_target: target });
    }
    const result = await api(
      "resume.assemble",
      request(origin, next, reuse ? proposal?.basis_id : undefined),
    );
    if (!("preview_id" in result))
      throw Error("Could not preview this selection.");
    if (!reuse) query = "";
    base = origin;
    sourceKey = key;
    await show(result, next);
  }
  async function update(items: Params[]) {
    if (!proposal) return;
    const next = [...edits, ...items];
    const result = await api(
      "resume.assemble",
      request(base, next, proposal.basis_id),
    );
    if (!("preview_id" in result))
      throw Error("Could not preview these changes.");
    await show(result, next);
  }
  async function back() {
    if (pending.length) {
      await run(() => update(pending));
      if (error || pending.length) return;
    }
    reviewing = false;
    error = "";
    await tick();
    heading.focus();
    window.scrollTo(0, 0);
  }
  async function save() {
    if (!proposal || blocked) return;
    const saved = await api("resume.assemble", {
      ...request(base, edits, proposal.basis_id),
      confirm: true,
      preview_id: proposal.preview_id,
    });
    if ("preview_id" in saved)
      throw Error("This proposal needs another review.");
    changes.dirty = false;
    changes.busy = false;
    await goto(resumeUrl(saved.resume_id), { state: { warnings: notes } });
  }
</script>

<div class:setup={!reviewing}>
  <div class="row title">
    <h1 tabindex="-1" bind:this={heading}>
      {reviewing ? label : "New résumé"}
    </h1>
    {#if reviewing}<button class="text" disabled={changes.busy} onclick={back}
        >Back to setup</button
      >
      <a href="/build">Cancel</a>{/if}
  </div>
  {#if error}<p role="alert" class="err">{error}</p>{/if}
  {#if stale}<button
      disabled={changes.busy}
      onclick={() => run(() => preview(true))}>Review fresh proposal</button
    >{/if}
  {#if !ready}
    {#if changes.busy}<p role="status">Loading Library…</p>{:else}<button
        onclick={() => run(load)}>Retry</button
      >{/if}
  {:else if !reviewing}
    <form
      oninput={dirty}
      onsubmit={(e) => {
        e.preventDefault();
        void run(() => preview());
      }}
    >
      <fieldset class="stack setup-fields" disabled={changes.busy}>
        <div class="paths">
          <button
            type="button"
            aria-pressed={!manual}
            onclick={() => path(false)}>Build for me</button
          >
          <button type="button" aria-pressed={manual} onclick={() => path(true)}
            >Choose entries myself</button
          >
        </div>
        <div class="inputs">
          <label>Résumé name<input required bind:value={label} /></label>
          {#key targetReset}
            <PageTargetFields bind:pages bind:strict onchange={dirty} />
          {/key}
        </div>
        {#if !manual}
          <div class="stack">
            <label
              >Posting (optional)<textarea
                rows="3"
                placeholder="Paste a job description"
                bind:value={posting}
                oninput={() => {
                  matches = undefined;
                  confirmed = [];
                }}
              ></textarea></label
            >
            {#if tailored}
              {#if matches}{#key matches}<SkillReview
                    review={matches}
                    bind:confirmed
                  />{/key}
              {:else}<div>
                  <button type="button" onclick={() => run(skills)}
                    >Review skills</button
                  >
                </div>{/if}
            {/if}
          </div>
        {/if}
        <div class="stack styles">
          <h2>Style</h2>
          <TemplateGallery
            {templates}
            {selected}
            choose={(id) => {
              selected = id;
              dirty();
            }}
          />
        </div>
        <details>
          <summary
            >{custom
              ? "Sections (" + sections.length + ")"
              : manual
                ? "Sections"
                : "Sections · Automatic"}</summary
          >
          <div class="row rules">
            {#if design}<button type="button" onclick={applySetup}
                >Use {design.name} sections and target</button
              >{/if}
            {#if custom}<button type="button" class="text" onclick={resetRules}
                >{manual ? "Clear outline" : "Use automatic sections"}</button
              >{/if}
          </div>
          {#each sections as s, i (s.id)}
            <details oninput={ruleChange} onchange={ruleChange}>
              <summary>{s.title}{s.hidden ? " (hidden)" : ""}</summary>
              <SectionForm bind:section={sections[i]} />
              <div class="row rules">
                <button type="button" disabled={!i} onclick={() => move(i, -1)}
                  >Move up</button
                >
                <button
                  type="button"
                  disabled={i === sections.length - 1}
                  onclick={() => move(i, 1)}>Move down</button
                >
                <button
                  type="button"
                  class="text danger"
                  onclick={() => {
                    sections.splice(i, 1);
                    ruleChange();
                  }}>Remove section</button
                >
              </div>
            </details>
          {/each}
          <div class="row rules">
            <select aria-label="Section type" bind:value={choice}
              >{#each choices as c, i}<option value={i}>{c.title}</option
                >{/each}</select
            >
            <button type="button" disabled={!choices[choice]} onclick={addSection}
              >Add section</button
            >
          </div>
        </details>
        <div class="row end">
          {#if needsReview}<span class="muted">Review skills to continue.</span
            >{/if}
          <a href="/build" class="cancel-link">Cancel</a>
          <button
            class="primary"
            disabled={needsReview || !label.trim() || !selected}
            >{changes.busy
              ? "Preparing…"
              : manual
                ? "Choose entries"
                : "Review selection"}</button
          >
        </div>
      </fieldset>
    </form>
  {:else if proposal}
    <fieldset class="review" disabled={changes.busy}>
      <div class="selection">
        <div class="row tabs">
          <button aria-pressed={!order} onclick={() => (order = false)}
            >Library</button
          >
          <button
            aria-pressed={order}
            disabled={!!pending.length}
            onclick={() => (order = true)}>Order</button
          >
        </div>
        {#if order}
          <AssemblyOrder
            sections={calculated}
            apply={(op) => run(() => update([op]))}
          />
        {:else}
          {#key proposal}
            <SelectionPicker
              sections={calculated}
              candidates={proposal.candidates}
              suggestions={proposal.suggestions}
              trimmed={proposal.report.trimmed}
              bind:query
              change={(items, labels) => {
                pending = items;
                removed = labels;
              }}
            />
          {/key}
        {/if}
      </div>
      <div class="proof stack" aria-busy={changes.busy}>
        <div class="row">
          <strong role="status"
            >{proposal.page_count}
            {proposal.page_count === 1 ? "page" : "pages"}{target &&
            target !== proposal.page_count
              ? " · Target " + target
              : ""}</strong
          >
          {#if pending.length}
            <button class="primary" onclick={() => run(() => update(pending))}
              >Update preview</button
            >
          {:else}
            <button class="primary" disabled={blocked} onclick={() => run(save)}
              >Create résumé</button
            >
          {/if}
        </div>
        <RemovalWarning items={removed} />
        {#if !manual && noContent && !pending.length}
          <div class="warn">
            No entries selected. <a href="/">Open Library</a>
            <button
              class="text"
              onclick={() => {
                path(true);
                reviewing = false;
              }}>Choose entries myself</button
            >
          </div>
        {/if}
        {#if proposal.overflow_pages}
          <p class="warn">
            {proposal.overflow_pages}
            {proposal.overflow_pages === 1 ? "page" : "pages"} over target.{strict
              ? " Remove content or change the page target to continue."
              : ""}
          </p>
        {/if}
        {#if proposal.report.low_fit_fallback}<div class="warn">
            Few matches. Ablebase used general priorities with your confirmed
            skills.
          </div>{/if}
        {#if notes.length || proposal.warnings.some((w) => w.code !== "page_overflow")}
          <details>
            <summary>Build notes</summary>
            {#each notes as w}<p>{w}</p>{/each}
            {#each proposal.warnings.filter((w) => w.code !== "page_overflow") as w}
              <p>
                {warningLabel(w.code)}{w.source_id
                  ? " · " +
                    (proposal.candidates.find(
                      (c) => c.source_id === w.source_id,
                    )?.title ?? w.field)
                  : ""}
              </p>
            {/each}
          </details>
        {/if}
        <section class="sheets stack" aria-label="PDF preview">
          <ProofPages preview={proposal} />
        </section>
      </div>
    </fieldset>
  {/if}
</div>

<style>
  .setup {
    max-width: 46rem;
    margin: 0 auto;
  }
  .title {
    border-bottom: 2px solid var(--ink);
    padding-bottom: 1rem;
    margin-bottom: 1.45rem;
    gap: 1rem;
  }
  .title h1:focus {
    outline: none;
  }
  .title h1 {
    min-width: 0;
  }
  fieldset {
    border: 0;
    margin: 0;
    padding: 0;
    min-width: 0;
  }
  .setup-fields {
    gap: 1.35rem;
  }
  .paths {
    display: flex;
    gap: 1.5rem;
    border-bottom: 1px solid var(--line);
  }
  .paths button {
    border: 0;
    border-radius: 0;
    background: transparent;
    color: var(--ink-muted);
    font-weight: 500;
    padding: 0.55rem 0;
    margin-bottom: -1px;
    border-bottom: 2px solid transparent;
  }
  .paths button:enabled:hover {
    color: var(--ink);
    background: transparent;
  }
  .paths button[aria-pressed="true"] {
    color: var(--accent);
    border-bottom-color: var(--accent);
    font-weight: 600;
  }
  .cancel-link {
    padding: 0.45rem 0.65rem;
    color: var(--ink-muted);
    text-decoration: none;
  }
  .cancel-link:hover {
    color: var(--ink);
  }
  .inputs {
    display: flex;
    flex-wrap: wrap;
    align-items: end;
    gap: 1rem;
  }
  .inputs :global(label:first-child) {
    flex: 1 1 16rem;
  }
  .inputs :global(label:nth-child(3):not(.strict)) {
    max-width: 6rem;
  }
  .styles {
    gap: 0.45rem;
  }
  .styles h2 {
    margin: 0;
  }
  .rules {
    margin: 0.85rem 0;
  }
  .end {
    justify-content: flex-end;
  }
  .review {
    display: grid;
    grid-template-columns: minmax(0, 0.85fr) minmax(0, 1.15fr);
    gap: clamp(1.5rem, 4vw, 4rem);
    align-items: start;
  }
  .proof {
    display: flex;
    flex-direction: column;
    position: sticky;
    top: 5.2rem;
    max-height: calc(100dvh - 6rem);
    overflow: auto;
    scrollbar-gutter: stable;
    padding-right: 0.3rem;
  }
  .sheets {
    min-height: 0;
    overflow: auto;
  }
  .proof > .row {
    flex: none;
  }
  .tabs {
    margin: 0 0 1.1rem;
  }
  .tabs button {
    border: none;
    border-radius: 0;
    background: transparent;
    color: var(--ink-muted);
    border-bottom: 2px solid transparent;
    padding: 0.3rem 0.65rem;
  }
  .tabs button[aria-pressed="true"] {
    border-color: var(--accent);
    color: var(--ink);
  }
  @media (min-width: 741px) and (max-height: 810px) {
    .setup .title {
      padding-bottom: 0.65rem;
      margin-bottom: 0.85rem;
    }
    .setup-fields {
      gap: 0.8rem;
    }
    .setup textarea:placeholder-shown {
      height: 3.9rem;
    }
  }
  @media (max-width: 740px) {
    .review {
      grid-template-columns: minmax(0, 1fr);
    }
    .selection {
      max-height: 52dvh;
      overflow: auto;
      padding: 0.2rem;
    }
    .proof {
      position: static;
      max-height: none;
      overflow: visible;
      padding: 0;
      scrollbar-gutter: auto;
    }
    .sheets {
      overflow: visible;
    }
    .inputs {
      gap: 0.7rem;
    }
    .paths button {
      flex: 1;
      padding: 0.45rem;
    }
  }
</style>
