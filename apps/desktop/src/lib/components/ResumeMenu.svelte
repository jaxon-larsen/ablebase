<script module lang="ts">
  export type ManagementAction = "rename" | "duplicate" | "delete";
</script>

<script lang="ts">
  import { goto } from "$app/navigation";
  import { resumeUrl } from "$lib/api";
  import { tick } from "svelte";
  import { changes } from "$lib/changes.svelte";
  import type { Summary, Receipt } from "$lib/api";
  import type { Download, Format } from "$lib/download.svelte";
  let {
    draft,
    download,
    manage,
    saved,
    layout,
  }: {
    layout?: () => void;
    draft: Summary;
    download: Download;
    manage?: (action: ManagementAction) => void;
    saved?: (receipt: Receipt) => void;
  } = $props();
  const id = $props.id();
  let trigger: HTMLButtonElement;
  let panel: HTMLDivElement;
  let open = $state(false);

  function position() {
    const anchor = trigger.getBoundingClientRect();
    const below = innerHeight - anchor.bottom - 12;
    const above = anchor.top - 12;
    const flip = below < panel.scrollHeight && above > below;
    panel.style.maxHeight = Math.max(60, flip ? above : below) + "px";
    panel.style.left = Math.max(8, anchor.right - panel.offsetWidth) + "px";
    panel.style.top =
      (flip ? anchor.top - panel.offsetHeight - 4 : anchor.bottom + 4) + "px";
  }
  function close() {
    if (panel?.matches(":popover-open")) panel.hidePopover();
    trigger.focus({ preventScroll: true });
  }
  function move(e: KeyboardEvent) {
    if (e.key === "Escape") {
      e.preventDefault();
      close();
      return;
    }
    if (!["ArrowDown", "ArrowUp", "Home", "End"].includes(e.key)) return;
    e.preventDefault();
    const items = Array.from(panel.querySelectorAll("button"));
    const current = items.findIndex((el) => el === document.activeElement);
    const index =
      e.key === "Home"
        ? 0
        : e.key === "End"
          ? items.length - 1
          : (current + (e.key === "ArrowDown" ? 1 : -1) + items.length) %
            items.length;
    items[index]?.focus();
  }
  $effect(() => {
    if (!open) return;
    const hide = () => {
      if (panel?.matches(":popover-open")) panel.hidePopover();
    };
    function outside(e: FocusEvent) {
      if (
        e.target instanceof Node &&
        e.target !== trigger &&
        !panel.contains(e.target)
      )
        hide();
    }
    window.addEventListener("focusin", outside);
    window.addEventListener("resize", hide);
    window.addEventListener("scroll", hide);
    window.addEventListener("keydown", move);
    return () => {
      window.removeEventListener("focusin", outside);
      window.removeEventListener("resize", hide);
      window.removeEventListener("scroll", hide);
      window.removeEventListener("keydown", move);
    };
  });
  async function choose(format: Format) {
    close();
    const receipt = await download.save(draft, format);
    if (receipt === "overflow") {
      if (layout) layout();
      else await goto(resumeUrl(draft.resume_id), { state: { layout: true } });
      return;
    }
    if (receipt) saved?.(receipt);
    await tick();
    trigger?.focus({ preventScroll: true });
  }
  function action(which: ManagementAction) {
    close();
    manage?.(which);
  }
</script>

<button
  type="button"
  bind:this={trigger}
  class:more={!!manage}
  class:primary={!manage}
  popovertarget={id}
  aria-expanded={open}
  disabled={changes.busy || (!manage && changes.dirty)}
  aria-label={manage ? "Options for " + draft.label : "Download"}
  >{manage ? "•••" : "Download"}</button
>
<div
  {id}
  bind:this={panel}
  popover="auto"
  role="group"
  aria-label={manage ? "Résumé actions" : "Download format"}
  ontoggle={(e) => {
    open = e.currentTarget.matches(":popover-open");
    if (open) {
      position();
      panel.querySelector("button")?.focus({ preventScroll: true });
    }
  }}
>
  {#if manage}
    <button onclick={() => action("rename")}>Rename</button>
    <button onclick={() => action("duplicate")}>Duplicate</button>
    <button class="danger" onclick={() => action("delete")}>Delete</button>
    <div class="label">Download</div>
  {/if}
  <button onclick={() => choose("pdf")}>PDF</button>
  <button onclick={() => choose("docx")}>Word</button>
</div>

<style>
  .more {
    border-color: transparent;
    background: transparent;
    color: var(--ink-muted);
    letter-spacing: 0.11em;
    font-size: 0.88rem;
    padding: 0.35rem 0.6rem;
  }
  .more[aria-expanded="true"],
  .more:enabled:hover {
    background: var(--paper-2);
    color: var(--ink);
  }
  [popover] {
    position: fixed;
    inset: auto;
    margin: 0;
    width: min(11rem, 90vw);
    padding: 0.34rem;
    border-radius: 6px;
    box-shadow: var(--shadow);
    border: 1px solid var(--line);
    background: var(--panel);
    color: var(--ink);
  }
  [popover]:popover-open {
    display: grid;
  }
  [popover] button {
    font-weight: 400;
    min-height: 2.35rem;
    border: 0;
    text-align: left;
    padding: 0.42rem 0.72rem;
  }
  .label {
    color: var(--ink-muted);
    font-size: 0.83rem;
    border-top: 1px solid var(--line);
    margin-top: 0.35rem;
    padding: 0.55rem 0.72rem 0.15rem;
  }
</style>
