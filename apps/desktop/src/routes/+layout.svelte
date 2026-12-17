<script lang="ts">
  import "../app.css";
  import { onMount } from "svelte";
  import { page } from "$app/stores";
  import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
  import { isTauri } from "@tauri-apps/api/core";
  import { libraryInfo, openDb, repairLibrary, type LibraryInfo } from "$lib/api";
  import {
    dismissUpdateBanner,
    initUpdateCheck,
    installAndRestart,
    updaterState,
  } from "$lib/updater.svelte";

  let { children } = $props();

  let info = $state<LibraryInfo | null>(null);
  let error = $state("");
  let busy = $state(false);
  let repairStatus = $state("");

  async function refreshInfo() {
    info = await libraryInfo();
  }

  async function repair() {
    error = "";
    repairStatus = "";
    busy = true;
    try {
      const report = await repairLibrary();
      await refreshInfo();
      const renamed = report.renames.length;
      repairStatus = renamed
        ? `Renamed ${renamed} skill ${renamed === 1 ? "id" : "ids"}${report.backup_path ? ` (backup: ${report.backup_path})` : ""}.`
        : report.warnings.length
          ? "Nothing could be repaired yet. Fix the items below, then check again."
          : "Library is up to date.";
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  onMount(async () => {
    try {
      await refreshInfo();
    } catch (e) {
      error = String(e);
    }
    void initUpdateCheck();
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
      <a href="/build" class:active={$page.url.pathname.startsWith("/build")}>Résumés</a>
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
  {#if info?.migration_warnings?.length}
    <div class="banner-warn" role="alert">
      <strong>This library needs attention</strong>
      <p>
        Some data could not be migrated or is being read with substitutes. Fix each item (for example,
        rename or delete one of two colliding skills, or save Settings), then check again.
      </p>
      <ul>
        {#each info.migration_warnings as warning (warning)}<li>{warning}</li>{/each}
      </ul>
      <button type="button" disabled={busy} onclick={repair}>Check again and repair</button>
      {#if repairStatus}<span class="muted" role="status">{repairStatus}</span>{/if}
    </div>
  {:else if repairStatus}
    <p class="muted banner-info" role="status">{repairStatus}</p>
  {/if}

  {#if !updaterState.dismissed && updaterState.availableVersion}
    <div class="banner-info row-banner" role="status">
      <span>
        <strong>Ablebase v{updaterState.availableVersion}</strong> is available.
        {#if updaterState.status === "downloading"}
          Downloading ({(updaterState.downloadedBytes / 1_000_000).toFixed(1)}{updaterState.contentLength ? ` / ${(updaterState.contentLength / 1_000_000).toFixed(1)}` : ""} MB)…
        {:else if updaterState.status === "installing"}
          Installing update…
        {/if}
      </span>
      <span class="banner-actions">
        <button
          type="button"
          class="primary"
          disabled={updaterState.status === "downloading" || updaterState.status === "installing"}
          onclick={() => void installAndRestart()}
        >
          Update &amp; restart
        </button>
        {#if updaterState.status !== "downloading" && updaterState.status !== "installing"}
          <button type="button" onclick={dismissUpdateBanner}>Dismiss</button>
        {/if}
      </span>
    </div>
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

  @media (min-width: 741px) and (min-height: 491px) {
    .shell:has(:global(.library)):not(:has(.banner-warn)) { height:100dvh }
    .main:has(:global(.library)) { min-height:0 }
  }
  @media (max-width: 940px) { .brand .tag, .right .db { display:none } }
  @media (max-width: 660px) {
    .shell .top { grid-template-columns:1fr auto; gap:.4rem; padding:.5rem }
    nav { grid-row:2; grid-column:1/-1 }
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

  .banner-warn {
    padding: 0.75rem 1.25rem;
    background: #fbf3dc;
    border-bottom: 1px solid #e8d29a;
  }

  .banner-warn p,
  .banner-warn ul {
    margin: 0.35rem 0;
  }

  .banner-warn ul {
    padding-left: 1.2rem;
  }

  .banner-warn span {
    margin-left: 0.75rem;
  }

  .row-banner {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.65rem;
  }

  .banner-actions {
    display: flex;
    gap: 0.5rem;
  }

  .main {
    flex: 1;
    padding: 1.25rem;
    max-width: 1200px;
    width: 100%;
    margin: 0 auto;
  }
</style>
