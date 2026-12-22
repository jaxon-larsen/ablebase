<script lang="ts">
  import { onMount } from "svelte";
  import { goto } from "$app/navigation";
  import { save } from "@tauri-apps/plugin-dialog";
  import {
    api,
    resumeUrl,
    type Preview,
    type Section,
    type Params,
    type Placement,
    type Receipt,
    type Candidate,
    type Style,
  } from "$lib/api";
  import { changes, ask } from "$lib/changes.svelte";
  import ItemForm from "./ItemForm.svelte";
  import SectionForm from "./SectionForm.svelte";
  import Share from "./Share.svelte";
  import Review from "./Review.svelte";

  let { id, warnings }: { id: string; warnings: string[] } = $props();
  let view = $state<Preview>(),
    preview = $state<Preview>(),
    receipts = $state<Receipt[]>([]),
    choices = $state<Section[]>([]),
    choice = $state(0);
  let error = $state(""),
    notice = $state(""),
    name = $state(""),
    label = $state(""),
    pages = $state(1),
    style = $state<Style>({});
  let section = $state<Section>(),
    item = $state<Placement>(),
    kind = $state(""),
    parent = $state<string>(),
    share = $state<Placement>();
  let mode = $state(""),
    candidates = $state<Candidate[]>([]),
    sourceIds = $state<string[]>([]),
    query = $state("");
  let revision = $derived({ resume_id: id, expected_revision: view?.revision });
  let doc = $derived(view?.document);
  let target = $derived(preview ?? view);
  function close() {
    mode = "";
    item = undefined;
    share = undefined;
    parent = undefined;
    section = undefined;
    preview = undefined;
    notice = "";
    changes.dirty = false;
    error = "";
  }
  async function run(action: () => Promise<void>) {
    if (changes.busy) return;
    changes.busy = true;
    error = "";
    notice = "";
    try {
      await action();
    } catch (e) {
      error = String(e);
    } finally {
      changes.busy = false;
    }
  }
  async function reload() {
    close();
    const params = { resume_id: id };
    const [draft, history] = await Promise.all([
      api("resume.preview", params),
      api("resume.exports", params),
    ]);
    view = draft;
    receipts = history.exports;
  }
  onMount(() => {
    void run(async () => {
      choices = (await api("template.sections")).sections;
      await reload();
    });
  });
  function edit(edit: Params, dry = false) {
    return run(async () => {
      const result = await api("resume.edit", {
        ...revision,
        edits: [edit],
        dry_run: dry,
      });
      if (dry) {
        preview = result as Preview;
        notice = "Preview only. Save changes to keep this version.";
      } else await reload();
    });
  }
  function mutate(
    command: "resume.undo" | "resume.redo" | "resume.acknowledge",
    extra: Params = {},
  ) {
    return run(async () => {
      await api(command, { ...revision, ...extra });
      await reload();
    });
  }
  function author(type: string, s?: Section, p?: Placement, parentId?: string) {
    section = s;
    kind = type;
    item = p;
    parent = parentId;
    mode = "item";
  }
  function saveSection() {
    if (!section) return;
    const {
      id: section_id,
      title,
      hidden,
      sources,
      tags,
      exclude_tags,
      order,
      max_entries,
      max_bullets,
      per_entry,
      max_skills_per_heading,
      skill_target,
      min_course_number,
    } = section;
    return edit({
      op: "update_section",
      section_id,
      title,
      hidden,
      sources,
      tags,
      exclude_tags,
      order,
      max_entries,
      max_bullets,
      per_entry,
      max_skills_per_heading,
      skill_target,
      min_course_number,
    });
  }
  async function removeSection(s: Section) {
    const action = { op: "remove_section", section_id: s.id };
    if (!s.placements.length) return edit(action);
    await run(async () => {
      preview = (await api("resume.edit", {
        ...revision,
        dry_run: true,
        edits: [action],
      })) as Preview;
      mode = "remove";
      section = s;
    });
  }
  function pick(s: Section, p?: Placement) {
    return run(async () => {
      const result = await api("resume.evidence", {
        resume_id: id,
        section_id: s.id,
      });
      candidates = result.candidates;
      sourceIds = result.selected_ids;
      query = "";
      section = s;
      item = p;
      mode = p ? "variant" : "picker";
    });
  }
  async function fit(command: "resume.refit" | "resume.refill") {
    await run(async () => {
      const result = await api(command, revision);
      preview = result;
      notice =
        "Proposed changes · " +
        result.added.length +
        " added, " +
        result.removed.length +
        " removed. " +
        result.fit_warnings.join(" ");
      mode = command;
    });
  }
  function exportFile(format: "pdf" | "docx") {
    return run(async () => {
      const path = await save({
        defaultPath: "resume." + format,
        filters: [
          { name: format === "pdf" ? "PDF" : "Word", extensions: [format] },
        ],
      });
      if (!path) return;
      const receipt = await api("resume.export", {
        resume_id: id,
        path,
        format,
      });
      await reload();
      notice = "Saved revision " + receipt.revision + " to " + receipt.path;
    });
  }
  function settings() {
    label = view!.label;
    pages = doc!.page_target;
    style = $state.snapshot(doc!.style);
    mode = "settings";
  }
  function saveSettings() {
    return run(async () => {
      await api("resume.edit", {
        ...revision,
        edits: [
          { op: "rename", label },
          { op: "set_page_target", page_target: pages },
          { op: "set_style", style },
        ],
      });
      await reload();
    });
  }
  function changeRoute(url: string) {
    changes.busy = false;
    return goto(url);
  }
</script>

{#snippet placement(p: Placement, s: Section, index: number, n: number)}
  <div class="stack sub" class:muted={p.hidden}>
    <button class="wording" onclick={() => author(p.kind, s, p)}>
      {p.hidden ? "Hidden · " : ""}{p.fields.title ??
        p.fields.text ??
        p.fields.name}
    </button>
    <details>
      <summary>{p.kind.replace("_", " ")} options</summary>
      <div class="row">
        <button
          disabled={!index}
          onclick={() =>
            edit({
              op: "move_placement",
              placement_id: p.id,
              index: index - 1,
            })}
        >
          Up
        </button>
        <button
          disabled={index === n - 1}
          onclick={() =>
            edit({
              op: "move_placement",
              placement_id: p.id,
              index: index + 1,
            })}
        >
          Down
        </button>
        <button
          onclick={() =>
            edit({
              op: "update_placement",
              placement_id: p.id,
              hidden: !p.hidden,
            })}
        >
          {p.hidden ? "Show" : "Hide"}
        </button>
        <button
          onclick={() =>
            edit({ op: "duplicate_placement", placement_id: p.id })}
        >
          Duplicate
        </button>
        <button
          onclick={() => edit({ op: "remove_placement", placement_id: p.id })}
        >
          Remove
        </button>
        {#if ["role", "entry", "bullet", "skill"].includes(p.kind)}
          <button
            onclick={() => {
              share = p;
              mode = "shared";
            }}
          >
            Save to library
          </button>
        {/if}
        {#if p.kind === "bullet" && p.source_id}<button
            onclick={() => pick(s, p)}
          >
            Choose wording
          </button>{/if}
      </div>
      {#if p.source_id}<small>Source · {p.source_id}</small>{/if}
    </details>
    {#each p.children as child, i (child.id)}{@render placement(
        child,
        s,
        i,
        p.children.length,
      )}{/each}
    {#if p.kind === "entry" || p.kind === "role"}<button
        onclick={() => author("bullet", s, undefined, p.id)}
      >
        Add bullet
      </button>{/if}
    {#if p.kind === "skill_group"}<button
        onclick={() => author("skill", s, undefined, p.id)}
      >
        Add skill
      </button>{/if}
  </div>
{/snippet}
{#if error}<p class="err" role="alert">{error}</p>
  <button
    onclick={async () => {
      if (!changes.dirty || (await ask("Discard unsaved changes and reload?")))
        void run(reload);
    }}
  >
    Reload saved version
  </button>{/if}
{#if !view && !error}<p>Opening résumé…</p>{/if}
{#if view && doc}
  <div class="row toolbar">
    <h1>{view.label}</h1>
    <small>Revision {view.revision}</small>
    {#if !mode}
      <button disabled={changes.busy} onclick={() => mutate("resume.undo")}>
        Undo
      </button><button
        disabled={changes.busy}
        onclick={() => mutate("resume.redo")}
      >
        Redo
      </button>
      <button disabled={changes.busy} onclick={() => exportFile("docx")}>
        Export Word
      </button><button
        disabled={changes.busy}
        class="primary"
        onclick={() => exportFile("pdf")}
      >
        Export PDF
      </button>
    {/if}
  </div>
  {#if notice}<p role="status">{notice}</p>{/if}
  <div class="workspace editor">
    <fieldset disabled={changes.busy} class="panel stack">
      {#if mode === "item"}
        <ItemForm
          invalidate={() => {
            preview = undefined;
            notice = "";
          }}
          {kind}
          {item}
          {parent}
          section={section?.id ?? ""}
          save={edit}
          cancel={close}
        />
      {:else if share}
        <Share item={share} draft={view} done={reload} cancel={close} />
      {:else if mode === "section" && section}
        <form
          class="stack"
          oninput={() => (changes.dirty = true)}
          onsubmit={(e) => {
            e.preventDefault();
            void saveSection();
          }}
        >
          <SectionForm bind:section /><button class="primary">
            Save section
          </button>
        </form>
      {:else if mode === "remove" && section}
        <p>
          Remove {section.title} and its {section.placements.length} placements from
          this résumé?
        </p>
        <button
          class="danger"
          onclick={() =>
            edit({
              op: "remove_section",
              section_id: section!.id,
              remove_placements: true,
            })}
        >
          Remove with content
        </button>
      {:else if mode === "picker" && section}
        <h3>{section.title} evidence</h3>
        <input
          type="search"
          placeholder="Search"
          aria-label="Search evidence"
          bind:value={query}
        />
        <div class="list">
          {#each candidates.filter((c) => (c.title ?? c.text ?? "")
              .toLowerCase()
              .includes(query.toLowerCase())) as c}
            <label>
              <input
                type="checkbox"
                value={c.source_id}
                bind:group={sourceIds}
                onchange={() => (changes.dirty = true)}
              />{c.title ?? c.text}
              {c.reason ? " · " + c.reason.replaceAll("_", " ") : ""}
            </label>
          {/each}
        </div>
        <button
          class="primary"
          onclick={() =>
            edit({
              op: "set_selection",
              section_id: section!.id,
              source_ids: sourceIds,
            })}
        >
          Apply selection
        </button>
      {:else if mode === "variant" && item}
        {@const c = candidates.find((c) => c.source_id === item?.source_id)}
        <button
          onclick={() =>
            edit({
              op: "select_variant",
              placement_id: item!.id,
              variant_id: null,
            })}
        >
          {c?.text ?? "Primary"}
        </button>
        {#each Object.entries(c?.variants ?? {}) as [variant_id, text]}<button
            onclick={() =>
              edit({
                op: "select_variant",
                placement_id: item!.id,
                variant_id,
              })}
          >
            {text}
          </button>{/each}
      {:else if mode === "settings"}
        <form
          class="stack"
          oninput={() => (changes.dirty = true)}
          onsubmit={(e) => {
            e.preventDefault();
            void saveSettings();
          }}
        >
          <label>Résumé name<input required bind:value={label} /></label>
          <label>
            Pages (0 for unlimited)<input
              required
              min="0"
              step="1"
              type="number"
              bind:value={pages}
            />
          </label>
          <div class="fields">
            {#each Object.entries(style) as [key, value]}
              {#if typeof value === "boolean"}<label>
                  <input
                    type="checkbox"
                    checked={value}
                    onchange={(e) => (style[key] = e.currentTarget.checked)}
                  />{key}
                </label>
              {:else if typeof value === "number"}<label>
                  {key.replace("_", " ")}<input
                    type="number"
                    required
                    step="any"
                    {value}
                    oninput={(e) =>
                      (style[key] = e.currentTarget.valueAsNumber)}
                  />
                </label>
              {:else if key === "marker"}<label>
                  Bullet marker<select bind:value={style[key]}>
                    {#each ["•", "–", "▪", "·"] as m}<option>{m}</option>{/each}
                  </select>
                </label>
              {:else if key === "color"}<label>
                  Color<input
                    type="color"
                    {value}
                    oninput={(e) => (style[key] = e.currentTarget.value)}
                  />
                </label>{/if}
            {/each}
          </div>
          <button class="primary">Save design</button>
        </form>
      {:else if mode === "resume.refill" || mode === "resume.refit"}
        <button
          class="primary"
          onclick={() =>
            run(async () => {
              await api(mode as "resume.refill" | "resume.refit", {
                ...revision,
                apply: true,
              });
              await reload();
            })}
        >
          Apply proposed changes
        </button>
      {:else}
        <button
          onclick={() =>
            author("profile", undefined, {
              id: "profile",
              kind: "profile",
              fields: doc!.profile,
              links: doc!.profile_links,
              children: [],
              source_id: null,
              hidden: false,
            })}
        >
          Contact details
        </button>
        <button onclick={settings}>Design and page target</button>
        <Review
          {view}
          ack={(issue_ids) => mutate("resume.acknowledge", { issue_ids })}
          {edit}
        />
        {#each doc.sections as s, i (s.id)}
          <details class="section">
            <summary>
              {s.title} · {s.hidden ? "Hidden" : s.placements.length}
            </summary>
            <div class="stack">
              <div class="row">
                <button
                  onclick={() => {
                    section = $state.snapshot(s);
                    mode = "section";
                  }}
                >
                  Edit section
                </button>
                <button
                  disabled={!i}
                  onclick={() =>
                    edit({
                      op: "move_section",
                      section_id: s.id,
                      index: i - 1,
                    })}
                >
                  Up
                </button>
                <button
                  disabled={i === doc!.sections.length - 1}
                  onclick={() =>
                    edit({
                      op: "move_section",
                      section_id: s.id,
                      index: i + 1,
                    })}
                >
                  Down
                </button>
                <button onclick={() => removeSection(s)}>Remove section</button>
              </div>
              {#each s.placements as p, j (p.id)}{@render placement(
                  p,
                  s,
                  j,
                  s.placements.length,
                )}{/each}
              <div class="row">
                {#each ["role", "entry", "bullet", "paragraph", "skill", "skill_group"] as type}
                  <button onclick={() => author(type, s)}>
                    Add {type.replace("_", " ")}
                  </button>
                {/each}
              </div>
              <button onclick={() => pick(s)}>Choose evidence</button>
            </div>
          </details>
        {/each}
        <div class="row">
          <select aria-label="Section type" bind:value={choice}>
            {#each choices as c, i}<option value={i}>{c.title}</option>{/each}
          </select>
          <button
            onclick={() =>
              edit({
                op: "add_section",
                ...choices[choice],
                id: crypto.randomUUID(),
              })}
          >
            Add section
          </button>
        </div>
        <div class="row">
          <button onclick={() => fit("resume.refill")}>Refill</button><button
            onclick={() => fit("resume.refit")}
          >
            Refit
          </button>
          <button
            onclick={() =>
              run(async () => {
                const r = await api("resume.review", {
                  resume_id: id,
                  check_links: true,
                });
                if (r.revision !== view?.revision)
                  throw Error("Draft changed. Reload to check links.");
                Object.assign(view, r);
              })}
          >
            Check links
          </button>
        </div>
        <details>
          <summary>Save a copy or template</summary>
          <div class="stack">
            <label>
              Name<input
                bind:value={name}
                oninput={() => (changes.dirty = !!name)}
              />
            </label>
            <button
              disabled={!name.trim()}
              onclick={() =>
                run(async () => {
                  await api("template.save", { resume_id: id, name });
                  notice = "Template saved";
                  changes.dirty = false;
                  name = "";
                })}
            >
              Save as template
            </button>
            <button
              disabled={!name.trim()}
              onclick={() =>
                run(async () => {
                  const copy = await api("resume.duplicate", {
                    resume_id: id,
                    label: name,
                  });
                  changes.dirty = false;
                  await changeRoute(resumeUrl(copy.resume_id));
                })}
            >
              Duplicate résumé
            </button>
            <button
              class="danger"
              onclick={async () => {
                if (await ask("Delete this draft, its history and receipts?"))
                  void run(async () => {
                    await api("resume.delete", revision);
                    await changeRoute("/build");
                  });
              }}
            >
              Delete résumé
            </button>
          </div>
        </details>
        {#if doc.posting}<details>
            <summary>Saved posting</summary>
            <pre>{doc.posting}</pre>
          </details>{/if}
        {#if warnings.length}<details open>
            <summary>Build notes</summary>{#each warnings as w}<p>{w}</p>{/each}
          </details>{/if}
        <details>
          <summary>
            Export receipts ({receipts.length})
          </summary>{#each receipts as r}<p>{r.path} · revision {r.revision}</p>
            <code>{r.sha256}</code>{/each}
        </details>
      {/if}
      {#if mode && !["item", "shared"].includes(mode)}<button onclick={close}>
          Cancel
        </button>{/if}
    </fieldset>
    <section class="stack proof">
      <div class="row">
        <h2>{preview ? "Unsaved preview" : "PDF preview"}</h2>
        <span>
          {target?.page_count}
          {target?.page_count === 1 ? "page" : "pages"} · {target?.warnings
            .length}
          {target?.warnings.length === 1 ? "warning" : "warnings"}
        </span>
      </div>
      {#each target?.svg?.split("<!-- PAGE_BREAK -->") ?? [] as svg, i}<img
          alt={"Résumé page " + (i + 1)}
          src={"data:image/svg+xml;charset=utf-8," +
            encodeURIComponent(svg.trim())}
        />{/each}
    </section>
  </div>
{/if}

<style>
  .toolbar {
    margin-bottom: 1rem;
  }
  .editor {
    grid-template-columns: minmax(335px, 2fr) minmax(0, 3fr);
  }
  .wording {
    text-align: left;
    overflow-wrap: anywhere;
  }
  .proof {
    position: sticky;
    top: 5rem;
    max-height: calc(100vh - 6rem);
    overflow: auto;
  }
  img {
    width: 100%;
    background: white;
    border: 1px solid var(--line);
  }
  @media (max-width: 780px) {
    .editor {
      grid-template-columns: 1fr;
    }
    .proof {
      position: static;
      max-height: none;
    }
  }
</style>
