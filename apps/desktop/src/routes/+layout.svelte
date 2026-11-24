<script lang="ts">
  import "../app.css";
  import { onMount } from "svelte";
  import { page } from "$app/stores";
  import { libraryInfo, type LibraryInfo } from "$lib/api";

  let { children } = $props();

  let info = $state<LibraryInfo | null>(null);
  let error = $state("");

  onMount(async () => {
    try {
      info = await libraryInfo();
    } catch (e) {
      error = String(e);
    }
  });
</script>

<div class="shell">
  <header class="top">
    <div class="brand">
      <a href="/" class="name">Skillsbase</a>
      <span class="tag muted">evidence → resume</span>
    </div>
    <nav>
      <a href="/" class:active={$page.url.pathname === "/"}>Library</a>
      <a href="/build" class:active={$page.url.pathname.startsWith("/build")}>Build resume</a>
    </nav>
    {#if info}
      <p class="db muted" title={info.db_path}>DB · {info.db_path.split(/[/\\]/).pop()}</p>
    {/if}
  </header>

  {#if error}
    <p class="err banner">{error}</p>
  {:else if !info}
    <p class="muted banner-info">Connecting to library…</p>
  {/if}

  <main class="main">
    {@render children()}
  </main>
</div>

<style>
  .shell {
    min-height: 100vh;
    display: flex;
    flex-direction: column;
  }

  .top {
    display: grid;
    grid-template-columns: 1fr auto 1fr;
    align-items: center;
    gap: 1rem;
    padding: 0.85rem 1.25rem;
    border-bottom: 1px solid var(--line);
    background: color-mix(in srgb, var(--panel) 88%, transparent);
    backdrop-filter: blur(8px);
    position: sticky;
    top: 0;
    z-index: 5;
  }

  .brand {
    display: flex;
    align-items: baseline;
    gap: 0.65rem;
  }

  .name {
    font-family: var(--font-display);
    font-size: 1.35rem;
    font-weight: 700;
    color: var(--ink);
    text-decoration: none;
  }

  .name:hover {
    color: var(--accent);
    text-decoration: none;
  }

  .tag {
    font-size: 0.85rem;
  }

  nav {
    display: flex;
    gap: 0.35rem;
  }

  nav a {
    padding: 0.35rem 0.75rem;
    border-radius: 6px;
    color: var(--ink-muted);
    text-decoration: none;
    font-weight: 600;
  }

  nav a:hover,
  nav a.active {
    color: var(--ink);
    background: var(--paper-2);
    text-decoration: none;
  }

  .db {
    margin: 0;
    justify-self: end;
    font-size: 0.8rem;
    max-width: 22rem;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .banner {
    margin: 0;
    padding: 0.65rem 1.25rem;
    background: #f8e8e4;
    border-bottom: 1px solid #e5c4bc;
  }

  .banner-info {
    margin: 0;
    padding: 0.65rem 1.25rem;
    border-bottom: 1px solid var(--line);
  }

  .main {
    flex: 1;
    padding: 1.25rem;
    max-width: 1200px;
    width: 100%;
    margin: 0 auto;
  }
</style>
