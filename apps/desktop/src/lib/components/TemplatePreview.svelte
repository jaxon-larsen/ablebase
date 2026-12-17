<script lang="ts">
  import type { Starter } from "$lib/templates";
  let { item }: { item: Starter } = $props();
  const style = $derived(item.outline.style);
  const sections = $derived(item.outline.sections.filter(section => !section.hidden));
</script>

<span class="paper" aria-hidden="true" style:color={style.color} class:serif={style.serif}
  class:caps={style.uppercase} class:rule={style.rule}>
  <b class:center={style.centered}>Your name</b>
  {#each sections.slice(0, 3) as section}
    <span>{section.title}</span>
    <i></i>
  {/each}
</span>
<span class="caption">
  <strong>{item.name}</strong>
  <small>{sections.length ? style.name : "Start from scratch"}</small>
  <small>{item.pages ? item.pages + (item.pages === 1 ? " page" : " pages") : "Any length"}</small>
</span>

<style>
  .paper {
    flex: none;
    background: white;
    border: 1px solid #d8dcd9;
    box-shadow: 0 2px 4px #1222;
    width: 5rem;
    height: 6.35rem;
    padding: .38rem;
    font: 600 .42rem/1.25 Arial, sans-serif;
  }
  .serif { font-family: Georgia, serif }
  b { display:block; font-size: .62rem }
  .center { text-align: center }
  .paper span {
    display: block;
    margin: .32rem 0 .14rem;
    white-space: nowrap;
    text-overflow: ellipsis;
    overflow: hidden;
  }
  .caps span { text-transform: uppercase }
  .rule span { border-bottom: 1px solid }
  i { display:block; height:2px; width:90%; background:#afb6bc; box-shadow:0 3px #d5d9db; margin-bottom:.42rem }
  .caption { color: var(--ink); overflow-wrap: anywhere; min-width:0 }
  small { display:block; color:var(--ink-muted); margin-top:.15rem; font-size:.8rem }
</style>
