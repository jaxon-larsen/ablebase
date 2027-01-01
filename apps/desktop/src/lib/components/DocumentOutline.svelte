<script lang="ts">
  import { tick } from "svelte";
  import {
    type Section,
    type Placement,
    type Preview,
    type Params,
  } from "$lib/api";
  import OrderHandle from "./OrderHandle.svelte";
  import { placementTitle } from "$lib/text";
  import { ask } from "$lib/changes.svelte";
  let {
    doc,
    unsaved = false,
    expanded = $bindable([]),
    choices,
    edit,
    author,
    pick,
    share,
    removeSection,
    editSection,
    jump,
    sectionOnly,
    parentOnly,
  }: {
    sectionOnly?: Section;
    parentOnly?: Placement;
    doc: Preview["document"];
    unsaved?: boolean;
    expanded?: string[];
    choices: Section[];
    edit: (edit: Params) => Promise<void>;
    author: (kind: string, s: Section, p?: Placement, parent?: string) => void;
    pick: (section?: Section, within?: Placement) => void;
    share: (p: Placement) => void;
    removeSection: (s: Section) => void;
    editSection: (s: Section) => void;
    jump: (id: string) => void;
  } = $props();
  let choice = $state(0);
  const title = placementTitle;
  const visible = (items: { hidden: boolean }[]) =>
    items.flatMap((p, i) => (p.hidden ? [] : [i]));
  const hidden = $derived(
    doc.sections.flatMap((s) =>
      s.hidden
        ? [{ id: s.id, label: s.title, section: true }]
        : s.placements.flatMap((p) =>
            (p.hidden ? [p] : p.children.filter((c) => c.hidden)).map(
              (row) => ({ id: row.id, label: title(row), section: false }),
            ),
          ),
    ),
  );
  function destinations(p: Placement, s: Section) {
    const source = s.sources;
    return doc.sections.filter(
      (t) =>
        !t.hidden &&
        t.id !== s.id &&
        (!p.source_id ||
          !t.sources.length ||
          t.manual_only ||
          t.sources.some(
            (k) =>
              source.includes(k) ||
              (k === "skill" &&
                (p.kind === "skill" || p.kind === "skill_group")) ||
              (k === "experience" && p.kind === "role") ||
              (k === "bullet" && p.kind === "bullet") ||
              (k === "other" && p.source_id?.startsWith("custom/")),
          )),
    );
  }
  function move(p: Placement, index: number) {
    edit({ op: "move_placement", placement_id: p.id, index });
  }
  let announcement = $state("");
  async function moveSection(s: Section, index: number) {
    await edit({ op: "move_section", section_id: s.id, index });
    await tick();
    if (doc.sections[index]?.id !== s.id) return;
    const positions = visible(doc.sections);
    announcement = s.title + " moved to position " +
      (positions.indexOf(index) + 1) + " of " + positions.length;
    document.querySelector<HTMLButtonElement>(
      '[data-order="sections"][data-index="' + index + '"] > button',
    )?.focus();
  }
  async function remove(p: Placement) {
    const text = p.children
      .map((c) => title(c) + (c.hidden ? " (hidden)" : ""))
      .join("\n");
    if (
      text &&
      !(await ask(
        "Remove " + title(p) + " and these items from this résumé?\n" + text,
      ))
    )
      return;
    edit({ op: "remove_placement", placement_id: p.id });
  }
</script>

{#snippet row(
  p: Placement,
  s: Section,
  i: number,
  siblings: Placement[],
  parent?: Placement,
)}
  {@const positions = visible(siblings)}
  {@const group = parent?.id ?? s.id}
  {@const at = positions.indexOf(i)}
  <div
    class="item"
    class:child={!!parent}
    data-order={"items-" + group}
    data-index={i}
  >
    <div class="line">
      {#if positions.length > 1}<OrderHandle
          label={title(p)}
          group={"items-" + group}
          index={i}
          {positions}
          move={(index) => move(p, index)}
        />{/if}
      <button
        class="wording"
        aria-label={title(p)}
        onclick={() => author(p.kind, s, p, parent?.id)}
        >{title(p)}{#if p.fields.organization}<small
            >{p.fields.organization}</small
          >{/if}</button
      >
      <details class="actions">
        <summary
          aria-label={p.kind.replace("_", " ") + " options for " + title(p)}
          ><span aria-hidden="true">•••</span></summary
        >
        <div class="row tools">
          {#if at > 0}<button onclick={() => move(p, positions[at - 1])}
              >Move up</button
            >{/if}
          {#if at + 1 < positions.length}<button
              onclick={() => move(p, positions[at + 1])}>Move down</button
            >{/if}
          {#if !parent && destinations(p, s).length}
            <label
              >Move to<select
                value=""
                onchange={(e) => {
                  const id = e.currentTarget.value;
                  e.currentTarget.value = "";
                  const dest = doc.sections.find((t) => t.id === id);
                  if (dest)
                    edit({
                      op: "move_placement",
                      placement_id: p.id,
                      section_id: dest.id,
                      index: dest.placements.length,
                    });
                }}
                ><option value="">Choose a section</option
                >{#each destinations(p, s) as t}<option value={t.id}
                    >{t.title} · {doc.sections.indexOf(t) + 1}</option
                  >{/each}</select
              ></label
            >
          {/if}
          {#if parent}
            {@const others = doc.sections
              .filter((t) => !t.hidden)
              .flatMap((t) =>
                t.placements.filter(
                  (u) =>
                    !u.hidden &&
                    u.id !== parent.id &&
                    (p.kind === "skill"
                      ? u.kind === "skill_group"
                      : ["entry", "role"].includes(u.kind) &&
                        (!p.source_id || parent.source_id === u.source_id)),
                ),
              )}
            {#if others.length}
              <label
                >Move to<select
                  value=""
                  onchange={(e) => {
                    const id = e.currentTarget.value;
                    e.currentTarget.value = "";
                    const dest = others.find((t) => t.id === id);
                    if (dest)
                      edit({
                        op: "move_placement",
                        placement_id: p.id,
                        parent_id: dest.id,
                        index: dest.children.length,
                      });
                  }}
                  ><option value="">Choose a parent</option
                  >{#each others as t}<option value={t.id}>{title(t)}</option
                    >{/each}</select
                ></label
              >
            {/if}
          {/if}
          {#if !unsaved}
            <button
              onclick={() =>
                edit({ op: "duplicate_placement", placement_id: p.id })}
              >Duplicate</button
            >
            <button
              onclick={() =>
                edit({
                  op: "update_placement",
                  placement_id: p.id,
                  hidden: true,
                })}>Hide</button
            >
            {#if p.kind !== "skill_group"}<button onclick={() => share(p)}
                >Save to library</button
              >{/if}
          {/if}
          <button class="danger" onclick={() => remove(p)}>Remove</button>
          {#if p.source_id}<details>
              <summary>Source</summary><small>{p.source_id}</small>
            </details>{/if}
        </div>
      </details>
    </div>
    {@render contents(p, s)}
  </div>
{/snippet}
{#snippet contents(p: Placement, s: Section)}
  {#each p.children as c, j (c.id)}{#if !c.hidden}{@render row(
        c,
        s,
        j,
        p.children,
        p,
      )}{/if}{/each}
  {#if ["role", "entry", "skill_group"].includes(p.kind)}
    {@const member = p.kind === "skill_group" ? "skill" : "bullet"}
    <details class="add">
      <summary>Add {member}</summary>
      <div class="row">
        {#if member === "skill" || p.source_id}<button
            onclick={() => pick(s, p)}>Choose from Library</button
          >{/if}
        <button onclick={() => author(member, s, undefined, p.id)}
          >Create here</button
        >
      </div>
    </details>
  {/if}
{/snippet}

{#snippet included(s: Section)}
  {#each s.placements as p, j (p.id)}{#if !p.hidden}{@render row(
        p,
        s,
        j,
        s.placements,
      )}{/if}{/each}
  <div class="row create">
    <button onclick={() => pick(s)}>Choose from Library</button>
    <details class="create-here">
      <summary>Create here</summary>
      <div class="row tools">
        {#each ["role", "entry", "bullet", "paragraph", "skill", "skill_group"] as k}
          <button onclick={() => author(k, s)}>Add {k.replace("_", " ")}</button
          >
        {/each}
      </div>
    </details>
  </div>
{/snippet}
<div class="outline">
  {#if sectionOnly}
    {#if parentOnly}{@render contents(
        parentOnly,
        sectionOnly,
      )}{:else}{@render included(sectionOnly)}{/if}
  {:else}
    <div class="announcement" role="status">{announcement}</div>
    {#each doc.sections as s, i (s.id)}
      {#if !s.hidden}
        {@const positions = visible(doc.sections)}
        {@const at = positions.indexOf(i)}
        <div data-order="sections" data-index={i} class="group">
          {#if positions.length > 1}<OrderHandle
              label={s.title}
              group="sections"
              index={i}
              {positions}
              move={(index) => moveSection(s, index)}
            />{/if}
          <details
            class="section"
            open={expanded.includes(s.id)}
            ontoggle={(e) => {
              const open = e.currentTarget.open;
              if (open === expanded.includes(s.id)) return;
              expanded = open ? [...expanded, s.id] : expanded.filter((id) => id !== s.id);
              if (open) jump(s.id);
            }}
          >
            <summary>{s.title}</summary>
            <div class="body">
              <div class="row">
                <button class="text" onclick={() => editSection(s)}
                  >Edit section</button
                >
                <details class="section-actions">
                  <summary>More</summary>
                  <div class="row tools">
                    {#if at > 0}<button
                        onclick={() => moveSection(s, positions[at - 1])}
                        >Move up</button
                      >{/if}
                    {#if at + 1 < positions.length}<button
                        onclick={() => moveSection(s, positions[at + 1])}
                        >Move down</button
                      >{/if}
                    <button class="danger" onclick={() => removeSection(s)}
                      >Remove section</button
                    >
                  </div>
                </details>
              </div>
              {@render included(s)}
            </div>
          </details>
        </div>
      {/if}
    {/each}
    <div class="row new-section">
      <select aria-label="Section type" bind:value={choice}
        >{#each choices as c, i}<option value={i}>{c.title}</option
          >{/each}</select
      >
      <button
        disabled={!choices[choice]}
        onclick={() =>
          edit({
            op: "add_section",
            ...choices[choice],
            id: crypto.randomUUID(),
          })}>Add section</button
      >
    </div>
    {#if hidden.length}
      <details>
        <summary>Hidden items ({hidden.length})</summary>
        {#each hidden as h}<div class="row">
            <span>{h.label}</span>
            <button
              onclick={() =>
                edit(
                  h.section
                    ? { op: "update_section", section_id: h.id, hidden: false }
                    : {
                        op: "update_placement",
                        placement_id: h.id,
                        hidden: false,
                      },
                )}>Restore</button
            >
          </div>{/each}
      </details>
    {/if}
  {/if}
</div>

<style>
  .outline {
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .announcement {
    position: absolute;
    clip-path: inset(50%);
    width: 1px;
    height: 1px;
    overflow: hidden;
  }
  .new-section {
    margin-top: 0.35rem;
    padding: 0.55rem;
  }
  .group {
    display: flex;
    gap: 0.15rem;
    padding: 0;
    align-items: start;
  }
  .section {
    flex: 1;
    min-width: 0;
    padding: 0;
    border: none;
  }
  .section > summary {
    font: 400 0.95rem/1.5 var(--font-body);
    padding: 0.48rem 0.55rem;
    border-radius: var(--radius);
    color: var(--ink);
    list-style: none;
    cursor: pointer;
  }
  .section > summary:hover {
    background: var(--paper-2);
  }
  .section > summary::after {
    content: "+";
    float: right;
    color: var(--ink-muted);
  }
  .section[open] > summary::after {
    content: "−";
  }
  .section[open] > summary {
    margin: 0;
    color: var(--accent);
  }
  .body {
    margin-left: 0;
    padding: 0.2rem 0.35rem 0.6rem;
    border-bottom: 1px solid var(--line);
  }
  .line {
    display: flex;
    align-items: flex-start;
    gap: 0.1rem;
    flex-wrap: wrap;
  }
  .item {
    padding: 0.22rem 0;
  }
  .child {
    margin-left: 1rem;
  }
  .wording {
    font-weight: 600;
    flex: 1;
    min-width: 0;
    border: none;
    background: none;
    text-align: left;
    padding: 0.27rem 0.3rem;
    min-height: 2rem;
  }
  .wording:hover {
    background: var(--selected);
  }
  .wording small {
    display: block;
    font-weight: 400;
    color: var(--ink-muted);
  }
  .child .wording {
    font-size: 0.92rem;
    font-weight: 400;
  }
  .actions,
  .add,
  .section-actions,
  .create-here {
    border: none;
    padding: 0;
  }
  .actions summary {
    list-style: none;
    letter-spacing: 0.1em;
    color: var(--ink-muted);
    padding: 0.3rem 0.4rem;
  }
  .actions[open],
  .section-actions[open],
  .create-here[open] {
    flex-basis: 100%;
  }
  .actions[open] > summary {
    text-align: right;
    margin: 0;
  }
  .add {
    margin-left: 1.5rem;
    padding: 0.2rem 0;
    font-size: 0.88rem;
  }
  .add summary,
  .create-here summary,
  .section-actions summary {
    list-style: none;
    padding: 0.25rem 0.35rem;
    font-weight: 500;
  }
  .create {
    margin-top: 0.45rem;
    padding-bottom: 0.4rem;
  }
  .row button,
  summary {
    font-size: 0.92rem;
  }
  .tools {
    padding: 0.6rem;
    background: var(--paper-2);
  }
  .tools button {
    min-height: 2.1rem;
    padding: 0.25rem 0.55rem;
  }
  .row > span {
    flex: 1;
    min-width: 0;
  }
</style>
