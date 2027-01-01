<script lang="ts">
  let {
    label,
    group,
    index,
    positions,
    move,
  }: {
    label: string;
    group: string;
    index: number;
    positions: number[];
    move: (index: number) => void;
  } = $props();
  let start = 0,
    indicator: HTMLElement | undefined;
  const position = $derived(positions.indexOf(index));
  function clear() {
    indicator?.removeAttribute("data-drop");
    indicator = undefined;
  }
  function drag(e: PointerEvent) {
    if (!(e.currentTarget as HTMLElement).hasPointerCapture(e.pointerId))
      return;
    clear();
    if (Math.abs(e.clientY - start) < 5) return;
    const panel = (e.currentTarget as HTMLElement).closest<HTMLElement>("[data-order-scroll]");
    if (panel && panel.scrollHeight > panel.clientHeight) {
      const box = panel.getBoundingClientRect();
      if (e.clientY < box.top + 36) panel.scrollBy(0, -18);
      else if (e.clientY > box.bottom - 36) panel.scrollBy(0, 18);
    } else if (e.clientY > window.innerHeight - 44 || e.clientY < 98) {
      window.scrollBy(0, e.clientY < 98 ? -18 : 18);
    }
    const list = document.elementsFromPoint(e.clientX, e.clientY);
    const target = list.find(
      (el): el is HTMLElement =>
        el instanceof HTMLElement && el.dataset.order === group,
    );
    if (!target) return;
    const dest = Number(target.dataset.index);
    if (dest !== index && positions.includes(dest)) {
      indicator = target;
      indicator.dataset.drop = dest < index ? "above" : "below";
    }
  }
  function drop() {
    const el = indicator;
    clear();
    if (el) move(Number(el.dataset.index));
  }
</script>

<button
  type="button"
  class="grip"
  aria-label={"Reorder " + label}
  title="Drag, or use the up and down arrow keys"
  aria-keyshortcuts="ArrowUp ArrowDown"
  onpointerdown={(e) => {
    start = e.clientY;
    e.currentTarget.setPointerCapture(e.pointerId);
  }}
  onpointermove={drag}
  onpointerup={drop}
  onpointercancel={clear}
  onlostpointercapture={clear}
  onkeydown={(e) => {
    if (e.key !== "ArrowUp" && e.key !== "ArrowDown") return;
    e.preventDefault();
    const to = positions[position + (e.key === "ArrowDown" ? 1 : -1)];
    if (to != null) move(to);
  }}
>
  <svg viewBox="0 0 14 18" width="14" height="18" aria-hidden="true">
    {#each [4, 9, 14] as y}<circle cx="5" cy={y} r="1.15" /><circle
        cx="10"
        cy={y}
        r="1.15"
      />{/each}
  </svg>
</button>

<style>
  .grip {
    cursor: grab;
    touch-action: none;
    padding: 0.2rem;
    width: 1.7rem;
    min-height: 2rem;
    color: var(--ink-muted);
    background: transparent;
    border: none;
    align-self: start;
    display: grid;
    place-items: center;
  }
  .grip:active {
    cursor: grabbing;
  }
  .grip:hover,
  .grip:focus-visible {
    background: var(--paper-2);
    color: var(--ink);
  }
  svg {
    fill: currentColor;
  }
  :global([data-drop="above"]) {
    box-shadow: inset 0 2px var(--accent);
  }
  :global([data-drop="below"]) {
    box-shadow: inset 0 -2px var(--accent);
  }
</style>
