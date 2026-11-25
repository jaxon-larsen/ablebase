<script lang="ts">
  import "../app.css";
  import { onMount } from "svelte";
  import { page } from "$app/stores";
  import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
  import { isTauri } from "@tauri-apps/api/core";
  import { libraryInfo, openDb, type LibraryInfo } from "$lib/api";

  let { children } = $props();

  let info = $state<LibraryInfo | null>(null);
  let error = $state("");
  let busy = $state(false);

  async function refreshInfo() {
    info = await libraryInfo();
  }

  onMount(async () => {
    try {
      await refreshInfo();
    } catch (e) {
      error = String(e);
    }
  });

  async function openLibrary() {
    if (!isTauri()) {
      error = "Open library only works in the Ablebase window.";
      return;
    }
    error = "";
    busy = true;
    try {
      const selected = await openDialog({
        multiple: false,
        filters: [{ name: "SQLite library", extensions: ["db"] }],
      });
      if (!selected || Array.isArray(selected)) return;
      await openDb(selected);
      await refreshInfo();
      // Force library route to remount against the new DB.
      window.location.hash = "";
      window.location.href = "/";
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  async function newLibrary() {
    if (!isTauri()) {
      error = "New library only works in the Ablebase window.";
      return;
    }
    error = "";
    busy = true;
    try {
      const selected = await saveDialog({
        filters: [{ name: "SQLite library", extensions: ["db"] }],
        defaultPath: "library.db",
      });
      if (!selected) return;
      if (!confirm(`Create a new empty library at:\n${selected}\n\nContinue?`)) return;
      await openDb(selected);
      await refreshInfo();
      window.location.hash = "";
      window.location.href = "/";
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }
</script>

<div class="shell">
  <header class="top">
    <div class="brand">
      <a href="/" class="name">Ablebase</a>
      <span class="tag muted">evidence → resume</span>
    </div>
    <nav aria-label="Primary">
      <a href="/" class:active={$page.url.pathname === "/"}>Library</a>
      <a href="/build" class:active={$page.url.pathname.startsWith("/build")}>Build resume</a>
      <a href="/settings" class:active={$page.url.pathname.startsWith("/settings")}>Settings</a>
    </nav>
    <div class="right">
      <button type="button" disabled={busy} onclick={openLibrary}>Open…</button>
      <button type="button" disabled={busy} onclick={newLibrary}>New…</button>
      {#if info}
        <p class="db muted" title={info.db_path}>DB · {info.db_path.split(/[/\\]/).pop()}</p>
      {/if}
    </div>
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

  .right {
    justify-self: end;
    display: flex;
    align-items: center;
    gap: 0.4rem;
    min-width: 0;
  }

  .db {
    margin: 0;
    font-size: 0.8rem;
    max-width: 14rem;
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
