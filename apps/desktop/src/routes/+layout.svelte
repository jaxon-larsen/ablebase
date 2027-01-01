<script lang="ts">
  import "../app.css";
  import { onMount } from "svelte";
  import AppHeader from "$lib/components/AppHeader.svelte";
  import { LibraryView, provideView, provideInitialLibrary } from "$lib/library.svelte";
  import { page } from "$app/state";
  import {
    open as openDialog,
    save as saveDialog,
  } from "@tauri-apps/plugin-dialog";
  import { isTauri } from "@tauri-apps/api/core";
  import Upgrade from "$lib/Upgrade.svelte";
  import { atPath, openDb, type Info, type Library } from "$lib/api";
  import { guard, changes, canLeave, decide } from "$lib/changes.svelte";
  import { goto } from "$app/navigation";
  import {
    dismissUpdateBanner,
    initUpdateCheck,
    installAndRestart,
    updaterState,
  } from "$lib/updater.svelte";

  let { children } = $props();

  let info = $state.raw<Info & { library?: Library }>();
  // Consume the validated snapshot once. Later visits read fresh CLI and shared edits.
  provideInitialLibrary(() => {
    const library = info?.library;
    if (info) delete info.library;
    return library;
  });
  const views = new Map<string, LibraryView>();
  provideView(() => {
    const path = info?.db_path ?? "";
    const view = views.get(path) ?? new LibraryView();
    views.set(path, view);
    return view;
  });
  let error = $state("");
  let notice = $state("");
  let pending = $state<Info & { converted_to?: string }>();
  async function finish(path: string, message: string) {
    try {
      const opened = await openDb(path);
      changes.dirty = false;
      info = undefined;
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
  async function handleUpdate() {
    if (busy || changes.busy) return;
    if (!(await canLeave())) return;
    changes.busy = true;
    try {
      await installAndRestart();
    } finally {
      if (updaterState.status !== "installing") changes.busy = false;
    }
  }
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
      const opened = await openDb(path, create, select || page.url.pathname === "/");
      pending = undefined;
      changes.dirty = false;
      if (select) {
        // Avoid mounting the destination with the previous library's view.
        info = undefined;
        await goto("/");
      }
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
      <button
        class={changes.confirmLabel ? "primary" : "danger"}
        onclick={() => decide(true)}>{changes.confirmLabel || "Continue"}</button
      >
    </div>
  </div>
</dialog>
<div class="shell">
  <div inert={busy} class="header-wrap">
    <AppHeader path={info?.db_path} disabled={busy || changes.busy} {connect} />
  </div>

  {#if error}
    <p class="err banner" role="alert">{error}</p>
  {:else if notice}
    <p role="status" class="banner-info">{notice}</p>
  {:else if !info && !pending}
    <p role="status" class="muted banner-info">Connecting to library…</p>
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
            updaterState.status === "installing" ||
            busy ||
            changes.busy}
          onclick={() => void handleUpdate()}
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
      {#key info}<div
          hidden={!!pending}
          inert={busy || !!pending || updaterState.status === "installing"}
        >
          {@render children()}
        </div>{/key}
    {:else if !busy && !pending}
      <div class="start">
        <h1>Start your library</h1>
        <p>Choose a local file or create an empty library.</p>
        <div class="row">
          <button class="primary" onclick={() => connect(true, true)}
            >Create library</button
          >
          <button onclick={() => connect(true)}>Open library</button>
        </div>
      </div>
    {/if}
  </main>
</div>

<style>
  .header-wrap {
    display: contents;
  }
  .start {
    margin-top: 10vh;
  }
  .start p {
    margin-bottom: 1.2rem;
  }
  .banner {
    margin: 0;
    padding: 0.65rem 1.25rem;
    background: var(--error-surface);
    border-bottom: 1px solid var(--line);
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
    padding-block: 1.5rem 4rem;
    width: var(--frame);
    margin: 0 auto;
  }
</style>
