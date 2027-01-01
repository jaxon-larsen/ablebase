<script lang="ts">
  import { onMount, tick } from "svelte";
  import { AssemblyDraft } from "$lib/assemblyDraft.svelte";
  import {
    api,
    type Params,
    type MatchReview,
    type Section,
    type Template,
  } from "$lib/api";
  import { ask, changes } from "$lib/changes.svelte";
  import TemplateGallery from "$lib/components/TemplateGallery.svelte";
  import SkillReview from "$lib/components/SkillReview.svelte";
  import OrderHandle from "$lib/components/OrderHandle.svelte";
  import SectionForm from "$lib/components/SectionForm.svelte";
  import Editor from "$lib/components/Editor.svelte";
  import PageTargetFields from "$lib/components/PageTargetFields.svelte";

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
    stale = $state(false);
  let draft = $state.raw<AssemblyDraft>();
  let sourceKey = $state("");
  let heading = $state<HTMLHeadingElement>();
  const design = $derived(templates.find((t) => t.template_id === selected));
  const target = $derived(pages);
  const tailored = $derived(!manual && !!posting.trim());
  const structure = $derived({
    mode: manual ? "manual" : "automatic",
    ...(custom ? { sections } : {}),
    ...(tailored ? { posting, confirmed_skills: confirmed } : {}),
  });
  const key = $derived(JSON.stringify(structure));
  const needsReview = $derived(tailored && !matches);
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
  function move(i: number, index: number) {
    const [s] = sections.splice(i, 1);
    sections.splice(index, 0, s);
    ruleChange();
  }
  function addSection() {
    sections.push({
      ...$state.snapshot(choices[choice]),
      id: crypto.randomUUID(),
    });
    ruleChange();
  }
  async function useTemplateSections() {
    if (!design) return;
    if (
      custom &&
      !(await ask("Replace your customized sections with the sections from " + design.name + "?"))
    ) return;
    sections = $state.snapshot(design.sections);
    ruleChange();
  }
  function useTemplateTarget() {
    if (!design) return;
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
  async function preview(fresh = false) {
    if (!design || needsReview) return;
    const reuse = !fresh && draft && sourceKey === key ? draft : undefined;
    if (
      !reuse && draft &&
      !(await ask("Replace the current selection with a new proposal?"))
    ) return;
    const origin = {
      ...(reuse?.origin ?? { ...$state.snapshot(structure), template_id: selected, page_target: target }),
      label: label.trim(),
      strict_fit: strict,
    };
    const next: Params[] = reuse?.edits ?? [];
    if (reuse) {
      const doc = reuse.proposal.document;
      if (JSON.stringify(doc.style) !== JSON.stringify(design.style))
        next.push({ op: "set_style", style: $state.snapshot(design.style) });
      if (doc.page_target !== target)
        next.push({ op: "set_page_target", page_target: target });
    }
    const result = await api("resume.assemble", {
      ...origin,
      ...(reuse ? { basis_id: reuse.proposal.basis_id, edits: next } : {}),
    });
    if (!("preview_id" in result)) throw Error("Could not preview this selection.");
    sourceKey = key;
    draft = new AssemblyDraft(origin, next, result);
    reviewing = true;
    stale = false;
    dirty();
    await tick();
    window.scrollTo(0, 0);
  }
  async function back() {
    reviewing = false;
    error = "";
    await tick();
    heading?.focus();
    window.scrollTo(0, 0);
  }
</script>

{#if error}<p role="alert" class="err">{error}</p>{/if}
{#if reviewing && draft}
  {#key draft}
    <Editor
      {draft}
      {choices}
      {back}
      refresh={() => run(() => preview(true))}
      warnings={draft.notes}
    />
  {/key}
{:else}
  <div class="setup">
    <div class="row title">
      <h1 tabindex="-1" bind:this={heading}>New résumé</h1>
    </div>
    {#if stale}
      <button disabled={changes.busy} onclick={() => run(() => preview(true))}
        >Review fresh proposal</button
      >
    {/if}
    {#if !ready}
      {#if changes.busy}<p role="status">Loading Library…</p>{:else}<button
          onclick={() => run(load)}>Retry</button
        >{/if}
    {:else}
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
                >Job posting (optional)<textarea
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
          <div class="setup-options">
            {#if design}
              <details name="setup-options">
                <summary>Start from a template</summary>
                <p>Use settings from <strong>{design.name}</strong>. Choosing a style alone only changes appearance.</p>
                <div class="setting">
                  <span>{design.sections.map((s) => s.title).join(" · ") || "No sections"}</span>
                  <button type="button" onclick={useTemplateSections}>Use this section order</button>
                </div>
                <div class="setting">
                  <span>{!design.page_target ? "Unlimited pages" : design.page_target === 1 ? "1 page" : design.page_target + " pages"}</span>
                  <button type="button" onclick={useTemplateTarget}>Use this page target</button>
                </div>
              </details>
            {/if}
            <details name="setup-options" class="customize">
              <summary>Customize sections</summary>
              {#if custom}
                <button type="button" class="text" onclick={() => { resetRules(); dirty(); }}>
                  {manual ? "Clear outline" : "Restore Library sections"}
                </button>
              {:else}
                <p class="muted">{manual ? "Sections appear as you add entries." : "Sections come from your Library."}</p>
              {/if}
              {#each sections as s, i (s.id)}
                <div class="rule" data-order="setup" data-index={i}>
                  {#if sections.length > 1}
                    <OrderHandle
                      label={s.title}
                      group="setup"
                      index={i}
                      positions={sections.map((_, index) => index)}
                      move={(index) => move(i, index)}
                    />
                  {/if}
                  <details name="section" oninput={ruleChange} onchange={ruleChange}>
                    <summary>{s.title}{s.hidden ? " (hidden)" : ""}</summary>
                    <SectionForm bind:section={sections[i]} {choices} />
                    <button
                      type="button"
                      class="text danger"
                      onclick={() => {
                        sections.splice(i, 1);
                        ruleChange();
                      }}>Remove section</button
                    >
                  </details>
                </div>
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
          </div>
          <div class="row end">
            {#if needsReview}<span class="muted">Review skills to continue.</span
              >{/if}
            <a href="/build" class="cancel-link">Cancel</a>
            <button
              class="primary"
              disabled={needsReview || !label.trim() || !selected}
              >{changes.busy ? "Preparing…" : "Start draft"}</button
            >
          </div>
        </fieldset>
      </form>
    {/if}
  </div>
{/if}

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
  .setup-options {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem 1.4rem;
    border-top: 1px solid var(--line);
    padding-top: 0.6rem;
  }
  .setup-options > details {
    border: 0;
    padding: 0;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .setup-options > details[open] {
    flex-basis: 100%;
  }
  .setting, .rule {
    display: flex;
    gap: 0.5rem;
    align-items: center;
    padding-block: 0.45rem;
    border-top: 1px solid var(--line);
  }
  .setting {
    justify-content: space-between;
    flex-wrap: wrap;
  }
  .rule details {
    flex: 1;
    min-width: 0;
    border: none;
    padding: 0.25rem 0;
  }
  .rules {
    margin: 0.85rem 0;
  }
  .end {
    justify-content: flex-end;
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
  @media (max-width: 780px) {
    .inputs {
      gap: 0.7rem;
    }
    .paths button {
      flex: 1;
      padding: 0.45rem;
    }
  }
</style>
