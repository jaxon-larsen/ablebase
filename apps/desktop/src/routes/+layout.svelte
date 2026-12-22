<script lang="ts">
  import "../app.css";
  import { onMount } from "svelte";
  import { page } from "$app/stores";
  import {
    open as openDialog,
    save as saveDialog,
  } from "@tauri-apps/plugin-dialog";
  import { isTauri } from "@tauri-apps/api/core";
  import Upgrade from "$lib/Upgrade.svelte";
  import { atPath, openDb, type Info } from "$lib/api";
  import { guard, changes, canLeave, decide } from "$lib/changes.svelte";
  import { goto } from "$app/navigation";
  import {
    dismissUpdateBanner,
    initUpdateCheck,
    installAndRestart,
    updaterState,
  } from "$lib/updater.svelte";

  let { children } = $props();

  let info = $state<Info>();
  let error = $state("");
  let notice = $state("");
  let pending = $state<Info & { converted_to?: string }>();
  async function finish(path: string, message: string) {
    try {
      const opened = await openDb(path);
      changes.dirty = false;
      await goto("/");
      info = opened;
      pending = undefined;
      notice = message;
      error = "";
    } catch (e) {
      error = String(e);
    }
  }
  let busy = $state(false);
  guard();
  let dialog: HTMLDialogElement;
  $effect(() => {
    if (changes.prompt) dialog.showModal();
    else dialog.close();
  });
  onMount(() => {
    void connect();
    void initUpdateCheck();
  });

  async function connect(select = false, create = false) {
    if (!isTauri()) {
      error = "Open Ablebase Desktop to use a local library.";
      return;
    }
    if (busy) return;
    busy = true;
    error = "";
    try {
      if (!(await canLeave())) return;
      let path: string | undefined;
      if (select) {
        const filters = [{ name: "SQLite library", extensions: ["db"] }];
        const target = create
          ? await saveDialog({ filters, defaultPath: "library.db" })
          : await openDialog({ multiple: false, filters });
        if (!target || Array.isArray(target)) return;
        path = target;
      }
      notice = "";
      if (!create) {
        const inspected = await atPath(path, "library.info");
        if (inspected.requires_upgrade) {
          pending = inspected;
          return;
        }
      }
      const opened = await openDb(path, create);
      pending = undefined;
      changes.dirty = false;
      if (select) await goto("/");
      info = opened;
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }
</script>

<dialog
  bind:this={dialog}
  aria-labelledby="question"
  oncancel={() => decide(false)}
>
  <div class="stack">
    <h2 id="question">{changes.prompt}</h2>
    <div class="row">
      <button onclick={() => decide(false)}>Cancel</button>
      <button class="danger" onclick={() => decide(true)}>Continue</button>
    </div>
  </div>
</dialog>
<div class="shell">
  <header class="top">
    <div class="brand" inert={busy}>
      <a href="/" class="name">Ablebase</a>
      <span class="tag muted">evidence → resume</span>
    </div>
    <nav aria-label="Primary" inert={busy}>
      <a href="/" class:active={$page.url.pathname === "/"}>Library</a>
      <a href="/build" class:active={$page.url.pathname.startsWith("/build")}>
        Résumés
      </a>
      <a
        href="/settings"
        class:active={$page.url.pathname.startsWith("/settings")}
      >
        Settings
      </a>
    </nav>
    <div class="right">
      <button
        type="button"
        disabled={busy || changes.busy}
        onclick={() => connect(true)}
      >
        Open…
      </button>
      <button
        type="button"
        disabled={busy || changes.busy}
        onclick={() => connect(true, true)}
      >
        New…
      </button>
      {#if info}
        <p class="db muted" title={info.db_path}>
          DB · {info.db_path.split(/[/\\]/).pop()}
        </p>
      {/if}
    </div>
  </header>

  {#if error}
    <p class="err banner">{error}</p>
  {:else if notice}
    <p role="status" class="banner-info">{notice}</p>
  {:else if !info && !pending}
    <p class="muted banner-info">Connecting to library…</p>
  {/if}
  {#if !updaterState.dismissed && updaterState.availableVersion}
    <div class="banner-info row-banner" role="status">
      <span>
        <strong>Ablebase v{updaterState.availableVersion}</strong> is available.
        {#if updaterState.status === "downloading"}
          Downloading ({(updaterState.downloadedBytes / 1_000_000).toFixed(
            1,
          )}{updaterState.contentLength
            ? ` / ${(updaterState.contentLength / 1_000_000).toFixed(1)}`
            : ""} MB)…
        {:else if updaterState.status === "installing"}
          Installing update…
        {/if}
      </span>
      <span class="banner-actions">
        <button
          type="button"
          class="primary"
          disabled={updaterState.status === "downloading" ||
            updaterState.status === "installing"}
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
    {#if pending}
      {#key pending}<Upgrade
          source={pending}
          {finish}
          cancel={() => {
            pending = undefined;
            error = "";
          }}
        />{/key}
    {/if}
    {#if info}
      {#key info}<div hidden={!!pending} inert={busy || !!pending}>
          {@render children()}
        </div>{/key}
    {:else if !busy && !pending}
      <h1>Start your library</h1>
      <p>
        Create an empty library to start a résumé, or open an existing library.
      </p>
      <button class="primary" onclick={() => connect(true, true)}>
        Create library
      </button>
    {/if}
  </main>
</div>

<style>
  dialog {
    max-width: min(90vw, 28rem);
    border: 1px solid var(--line);
    border-radius: 12px;
    padding: 1.5rem;
    background: var(--panel);
    color: inherit;
  }
  dialog::backdrop {
    background: rgb(22 29 24 / 40%);
  }
  .shell {
    min-height: 100vh;
    display: flex;
    flex-direction: column;
  }

  @media (min-width: 741px) and (min-height: 491px) {
    .shell:has(:global(.library)):not(:has(.banner-warn)) {
      height: 100dvh;
    }
    .main:has(:global(.library)) {
      min-height: 0;
    }
  }
  @media (max-width: 940px) {
    .brand .tag,
    .right .db {
      display: none;
    }
  }
  @media (max-width: 660px) {
    .shell .top {
      grid-template-columns: 1fr auto;
      gap: 0.4rem;
      padding: 0.5rem;
    }
    nav {
      grid-row: 2;
      grid-column: 1/-1;
    }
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
