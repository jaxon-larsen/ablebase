<script lang="ts">
  import { onMount, untrack } from "svelte";
  import {
    api,
    type Template,
    type Params,
    type Preview,
    type Style,
  } from "$lib/api";
  import { changes } from "$lib/changes.svelte";
  import DesignFields from "./DesignFields.svelte";
  import PageTargetFields from "./PageTargetFields.svelte";
  import TemplateGallery from "./TemplateGallery.svelte";
  let {
    view,
    gallery,
    preview = $bindable(),
    run,
    done,
    cuts,
    cancel,
  }: {
    view: Preview;
    gallery: boolean;
    preview?: Preview;
    run: (fn: () => Promise<void>) => Promise<void>;
    done: () => Promise<void>;
    cuts: () => void;
    cancel: () => void;
  } = $props();
  const saved = untrack(() => view.document);
  const revision = untrack(() => ({
    resume_id: view.resume_id,
    expected_revision: view.revision,
  }));
  let style = $state<Style>($state.snapshot(saved.style)),
    pages = $state(saved.page_target),
    strict = $state(!!saved.strict_fit);
  let templates = $state<Template[]>(),
    selected = $state(""),
    problem = $state("");
  let adjustments = $state<string[]>([]);
  const measured = $derived(preview ?? view);
  const over = $derived(
    measured.document.page_target > 0 &&
      measured.page_count > measured.document.page_target,
  );
  const labels = {
    margin: "Margins",
    gap: "Heading gap",
    leading: "Line spacing",
    size: "Body text",
  };
  function changed() {
    changes.dirty = true;
    preview = undefined;
    adjustments = [];
  }
  function appearance(t: Template) {
    const { paper_size, show_gpa, show_project_type } = saved.style;
    return { ...t.style, paper_size, show_gpa, show_project_type };
  }
  async function load() {
    try {
      const list = (await api("template.list")).templates;
      const seen = new Set<string>();
      templates = list.filter((t) => {
        if (!t.built_in) return true;
        const key = JSON.stringify(appearance(t));
        if (seen.has(key)) return false;
        seen.add(key);
        return true;
      });
      selected =
        templates.find(
          (t) => JSON.stringify(appearance(t)) === JSON.stringify(saved.style),
        )?.template_id ?? "";
    } catch (e) {
      problem = e instanceof Error ? e.message : String(e);
    }
  }
  onMount(() => {
    if (gallery) void load();
  });
  async function render(edits: Params[]) {
    return (await api("resume.edit", {
      ...revision,
      edits,
      dry_run: true,
    })) as Preview;
  }
  async function sampleFor(t: Template) {
    if (!view.document_map.length)
      return (await api("template.preview", { template_id: t.template_id }))
        .svg;
    const result = await render([{ op: "set_style", style: appearance(t) }]);
    return result.svg?.split("<!-- PAGE_BREAK -->")[0] ?? null;
  }
  function choose(id: string) {
    const t = templates?.find((t) => t.template_id === id);
    if (!t) return;
    changed();
    selected = id;
    style = appearance(t);
    void submit("preview");
  }
  function submit(action: string) {
    return run(async () => {
      const edits: Params[] = [{ op: "set_style", style }];
      if (!gallery)
        edits.push({
          op: "set_page_target",
          page_target: pages,
          strict_fit: strict,
        });
      if (action === "save") {
        await api("resume.edit", { ...revision, edits });
        await done();
        return;
      }
      if (action === "fit") edits.push({ op: "fit_to_target" });
      const result = await render(edits);
      if (result.fit?.status === "fitted") {
        const next = result.document.style;
        adjustments = (Object.keys(labels) as (keyof typeof labels)[])
          .filter((k) => style[k] !== next[k])
          .map(
            (k) => labels[k] + " from " + style[k] + " to " + next[k] + " pt",
          );
        style = $state.snapshot(next);
        changes.dirty = true;
      }
      preview = result;
    });
  }
</script>

{#if gallery}
  <h2>Style</h2>
  {#if problem}<p role="alert" class="err">{problem}</p>{:else if templates}
    <TemplateGallery {templates} {selected} {choose} {sampleFor} />
  {:else}<p>Loading styles…</p>{/if}
  <div class="row">
    <button class="primary" disabled={!preview} onclick={() => submit("save")}
      >Apply style</button
    >
    <button class="text" onclick={cancel}>Cancel</button>
  </div>
{:else}
  <form
    class="stack"
    oninput={changed}
    onsubmit={(e) => {
      e.preventDefault();
      void submit(e.submitter?.getAttribute("value") ?? "preview");
    }}
  >
    <h2>Layout</h2>
    <PageTargetFields bind:pages bind:strict onchange={changed} />
    {#if pages && !preview?.fit}<button
        type="button"
        onclick={(e) => {
          if (e.currentTarget.form?.reportValidity()) void submit("fit");
        }}>Fit to target</button
      >{/if}
    {#if preview?.fit?.status === "fitted"}
      <div class="result" role="status">
        <strong
          >{preview.fit.before} pages reduced to {preview.page_count}</strong
        >
        {#each adjustments as change}<div>{change}</div>{/each}
      </div>
    {:else if preview?.fit?.status === "already_fits"}<p role="status">
        Already within the page target.
      </p>
    {:else if preview?.fit?.status === "overflow"}<div
        role="status"
        class="warn"
      >
        This draft needs a larger target or fewer items. <button
          type="button"
          class="text"
          onclick={cuts}>Suggest cuts</button
        >
      </div>
    {:else if over && pages === measured.document.page_target}<p class="warn">
        {measured.page_count} pages · target {pages}{#if strict}. Fit the draft,
          increase the target or turn off the requirement to download a PDF.{/if}
      </p>{/if}
    <details>
      <summary>Paper, type and spacing</summary><DesignFields bind:style />
    </details>
    <div class="row">
      <button class="primary" value="save" disabled={!changes.dirty}
        >{preview?.fit?.status === "fitted"
          ? "Apply fit"
          : "Save layout"}</button
      >
      {#if !preview}<button value="preview">Preview changes</button>{/if}
      <button class="text" type="button" onclick={cancel}>Cancel</button>
    </div>
  </form>
{/if}

<style>
  .result {
    background: var(--paper-2);
    padding: 0.8rem;
    font-size: 0.93rem;
  }
  .row {
    gap: 0.45rem;
  }
  details[open] > summary {
    margin-bottom: 1rem;
  }
</style>
