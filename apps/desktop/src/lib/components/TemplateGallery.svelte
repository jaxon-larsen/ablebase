<script lang="ts">
  import { api, type Template } from "$lib/api";
  let {
    templates,
    selected,
    choose,
  }: { templates: Template[]; selected: string; choose: (id: string) => void } =
    $props();
  let gallery: HTMLDivElement;
  let width = $state(0);
  let samples = $state<Record<string, string | null>>({});
  let errors = $state<Record<string, string>>({});
  function loadWhenVisible(node: HTMLButtonElement, design: Template) {
    if (!design.sections.length) return;
    let active = true;
    const observer = new IntersectionObserver(
      async ([entry]) => {
        if (!entry.isIntersecting) return;
        observer.disconnect();
        const id = design.template_id;
        try {
          const { svg } = await api("template.preview", { template_id: id });
          if (active) samples[id] = svg;
        } catch (e) {
          if (active) errors[id] = String(e);
        }
      },
      { root: gallery },
    );
    observer.observe(node);
    return {
      destroy() {
        active = false;
        observer.disconnect();
      },
    };
  }
  $effect(() => {
    if (!width) return;
    const index = templates.findIndex((t) => t.template_id === selected);
    const card = gallery?.children[index] as HTMLElement | undefined;
    if (
      card &&
      (card.offsetLeft < gallery.scrollLeft ||
        card.offsetLeft + card.offsetWidth > gallery.scrollLeft + width)
    ) {
      gallery.scrollLeft = card.offsetLeft;
    }
  });
</script>

<div
  class="gallery"
  aria-label="Template samples"
  role="group"
  bind:this={gallery}
  bind:clientWidth={width}
>
  {#each templates as design (design.template_id)}
    {@const id = design.template_id}
    {@const sample = samples[id]}
    <button
      type="button"
      class="layout"
      aria-label={"Use " + design.name + " template"}
      aria-pressed={id === selected}
      use:loadWhenVisible={design}
      onclick={() => choose(id)}
    >
      <span class="sheet">
        {#if !design.sections.length}<span>Start from scratch</span>
        {:else if errors[id]}<span title={errors[id]}>Sample unavailable</span>
        {:else if sample}<img
            alt=""
            src={"data:image/svg+xml;charset=utf-8," +
              encodeURIComponent(sample)}
          />
        {:else}<span>Preparing sample…</span>{/if}
      </span>
      <strong>{design.name}</strong>
      <small>
        {design.sections.length
          ? design.style.name +
            " · " +
            (design.page_target ? design.page_target + " pg" : "Unlimited")
          : "No sections"}
      </small>
    </button>
  {/each}
</div>

<style>
  .gallery {
    position: relative;
    display: flex;
    gap: 0.75rem;
    overflow-x: auto;
    min-width: 0;
    scroll-snap-type: x proximity;
    padding: 4px 4px 0.55rem;
  }
  .layout {
    flex: 0 0 max(180px, calc((100% - 1.5rem) / 3));
    scroll-snap-align: start;
    display: flex;
    flex-direction: column;
    align-items: stretch;
    gap: 0.18rem;
    text-align: left;
    padding: 0.42rem 0.42rem 0.6rem;
    min-width: 0;
  }
  .layout[aria-pressed="true"] {
    box-shadow: inset 0 0 0 1px var(--accent);
  }
  .layout:hover .sheet {
    border-color: var(--accent);
  }
  strong,
  small {
    padding-inline: 0.25rem;
    overflow-wrap: anywhere;
  }
  small {
    color: var(--ink-muted);
  }
  .sheet {
    background: #fff;
    border: 1px solid var(--line);
    border-radius: 3px;
    display: grid;
    overflow: hidden;
    height: 110px;
    margin-bottom: 0.3rem;
  }
  .sheet span {
    place-self: center;
    color: #5a6762;
    font-size: 0.85rem;
  }
  img {
    display: block;
    width: 100%;
    min-width: 0;
  }
</style>
