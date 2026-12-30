<script lang="ts">
  import { page } from "$app/state";
  import { onMount } from "svelte";

  let {
    path,
    disabled,
    connect,
  }: {
    path?: string;
    disabled: boolean;
    connect: (select: boolean, create?: boolean) => Promise<void>;
  } = $props();

  let menu: HTMLDetailsElement;
  let trigger: HTMLElement;
  let dark = $state(false);
  let themeWarning = $state("");
  const key = "ablebase.theme";
  const route = $derived(page.url.pathname);

  function showTheme(value: boolean) {
    dark = value;
    document.documentElement.dataset.theme = dark ? "dark" : "light";
  }
  onMount(() => {
    const system = window.matchMedia("(prefers-color-scheme: dark)");
    let saved: string | null = null;
    try {
      saved = localStorage.getItem(key);
    } catch {
      // The system theme still works with browser storage disabled.
    }
    if (saved === "light" || saved === "dark")
      return showTheme(saved === "dark");
    showTheme(system.matches);
    const follow = () => {
      if (!chosen) showTheme(system.matches);
    };
    system.addEventListener("change", follow);
    return () => system.removeEventListener("change", follow);
  });
  let chosen = false;
  function toggleTheme() {
    chosen = true;
    showTheme(!dark);
    try {
      localStorage.setItem(key, dark ? "dark" : "light");
      themeWarning = "";
    } catch {
      themeWarning = "Theme changed for this session only.";
    }
  }

  function closeMenu() {
    menu.open = false;
    trigger.focus();
  }
  function outside(event: Event) {
    if (menu.open && !event.composedPath().includes(menu)) menu.open = false;
  }
  function switchLibrary(create: boolean) {
    closeMenu();
    void connect(true, create);
  }
</script>

<svelte:window
  onpointerdown={outside}
  onfocusin={outside}
  onkeydown={(event) => {
    if (event.key === "Escape" && menu.open) {
      event.preventDefault();
      closeMenu();
    }
  }}
/>
<header>
  <div class="mast">
    <a href="/" class="brand">
      <img
        src={dark ? "/ablebase-dark.svg" : "/ablebase-light.svg"}
        alt=""
        width="26"
        height="31"
      />
      Ablebase
    </a>
    <details bind:this={menu} class="switcher">
      <summary
        bind:this={trigger}
        aria-label={path
          ? "Library menu, " + path.split(/[/\\]/).pop()
          : "Library menu"}
      >
        <span class="db" title={path}
          >{path?.split(/[/\\]/).pop() ?? "Libraries"}</span
        >
      </summary>
      <div class="options">
        <button {disabled} onclick={() => switchLibrary(false)}
          >Open library…</button
        >
        <button {disabled} onclick={() => switchLibrary(true)}
          >New library…</button
        >
        {#if path}
          <div class="group">
            <a href="/settings#backup" onclick={closeMenu}>Back up library</a>
            <a href="/settings#restore" onclick={closeMenu}>Restore from ZIP</a>
            <a href="/settings#history" onclick={closeMenu}>Change history</a>
          </div>
          <div class="group">
            <a
              href="/settings"
              aria-current={route === "/settings" ? "page" : undefined}
              onclick={closeMenu}>Settings</a
            >
          </div>
        {/if}
      </div>
    </details>
    {#if path}
      <nav aria-label="Primary">
        <a href="/" aria-current={route === "/" ? "page" : undefined}>Library</a
        >
        <a
          href="/build"
          aria-current={route === "/build" ||
          route.startsWith("/build/") ||
          route.startsWith("/resume/")
            ? "page"
            : undefined}>Résumés</a
        >
      </nav>
    {/if}
    <button
      class="theme"
      aria-label={dark ? "Use light theme" : "Use dark theme"}
      title={dark ? "Use light theme" : "Use dark theme"}
      onclick={toggleTheme}
    >
      <svg
        aria-hidden="true"
        width="19"
        height="19"
        viewBox="0 0 24 24"
        fill="none"
        stroke="currentColor"
        stroke-width="1.65"
        stroke-linecap="round"
        stroke-linejoin="round"
      >
        {#if dark}
          <circle cx="12" cy="12" r="4.5" />
          <path
            d="M12 1v3m0 16v3M1 12h3m16 0h3M4.2 4.2l2.1 2.1m11.4 11.4 2.1 2.1m0-15.6-2.1 2.1M6.3 17.7l-2.1 2.1"
          />
        {:else}
          <path d="M20.8 14.4A9.2 9.2 0 0 1 9.6 3.2a9.2 9.2 0 1 0 11.2 11.2Z" />
        {/if}
      </svg>
    </button>
  </div>
  {#if themeWarning}<p role="status">{themeWarning}</p>{/if}
</header>

<style>
  header {
    position: sticky;
    top: 0;
    z-index: 10;
    background: var(--paper);
    border-bottom: 1px solid var(--line);
  }
  .mast,
  header p {
    width: var(--frame);
    margin-inline: auto;
    display: flex;
    align-items: center;
    gap: 1.25rem;
    min-height: 4rem;
  }
  .brand {
    display: inline-flex;
    align-items: center;
    gap: 0.42rem;
    font: 700 1.55rem/1 var(--font-display);
    letter-spacing: -0.055em;
  }
  a,
  summary {
    text-decoration: none;
    color: var(--ink);
  }
  .switcher {
    position: relative;
    border: none;
    margin-right: auto;
    min-width: 0;
    padding: 0;
  }
  .switcher summary {
    display: flex;
    align-items: center;
    min-height: 2.5rem;
    gap: 0.55rem;
    margin: 0;
    color: var(--ink-muted);
    font-size: 0.93rem;
    font-weight: 400;
    list-style: none;
  }
  summary::after {
    content: "";
    height: 0.38rem;
    width: 0.38rem;
    margin-right: 0.35rem;
    border: solid currentColor;
    border-width: 0 1.5px 1.5px 0;
    transform: translateY(-0.1rem) rotate(45deg);
    flex: none;
  }
  .db {
    max-width: 32ch;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .options {
    position: absolute;
    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: 6px;
    box-shadow: var(--shadow);
    width: min(16rem, 92vw);
    top: calc(100% + 0.35rem);
    left: -0.65rem;
    padding: 0.35rem;
    max-height: calc(100dvh - 5rem);
    overflow: auto;
  }
  .group {
    border-top: 1px solid var(--line);
    margin-top: 0.3rem;
    padding-top: 0.3rem;
  }
  .options a,
  .options button {
    background: transparent;
    color: var(--ink);
    border: 0;
    display: block;
    width: 100%;
    text-align: left;
    font-weight: 400;
    padding: 0.55rem 0.7rem;
    border-radius: var(--radius);
  }
  .options a:hover,
  .options button:enabled:hover,
  .theme:hover {
    background: var(--paper-2);
  }
  nav {
    display: flex;
    gap: 1.7rem;
  }
  nav a {
    font-weight: 500;
    padding: 0.65rem 0;
    text-underline-offset: 0.55rem;
  }
  nav a:hover,
  summary:hover,
  a[aria-current] {
    color: var(--accent);
  }
  nav a[aria-current] {
    text-decoration: underline;
  }
  .theme {
    background: transparent;
    border: none;
    color: var(--ink-muted);
    display: grid;
    place-items: center;
    padding: 0;
    width: 2.5rem;
    flex: none;
  }
  @media (max-width: 640px) {
    .mast {
      gap: 0.7rem;
      flex-wrap: wrap;
      padding-top: 0.35rem;
      row-gap: 0;
    }
    .switcher {
      flex: 1;
      position: static;
    }
    .options {
      left: auto;
      right: 1rem;
      top: 3.2rem;
    }
    .db {
      max-width: 100%;
    }
    nav {
      order: 1;
      width: 100%;
    }
    nav a {
      padding: 0.3rem 0 0.65rem;
      text-underline-offset: 0.38rem;
    }
  }
  @media (max-height: 500px) {
    header {
      position: relative;
    }
  }
</style>
