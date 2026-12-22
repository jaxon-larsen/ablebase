<script lang="ts">
  import { onMount } from "svelte";
  import {
    api,
    primary,
    split,
    type Entry,
    type Library,
    type Params,
    type Bullet,
    type Link,
  } from "$lib/api";
  import { changes, canLeave, ask } from "$lib/changes.svelte";
  let library = $state<Library>({ entries: [], kinds: [], links: [] });
  let selected = $state<Entry>(),
    kind = $state("experience"),
    query = $state(""),
    filter = $state("");
  let fields = $state<Record<string, string>>({}),
    skills = $state<string[]>([]),
    skill = $state(""),
    custom = $state(""),
    description = $state("");
  let extra = $state<Entry["fields"]>([]),
    error = $state(""),
    note = $state(""),
    bullet = $state(""),
    editing = $state<Bullet>(),
    link = $state("");
  let descriptor = $derived(library.kinds.find((d) => d.kind === kind));
  let linked = $derived(
    library.links.filter(
      (l) => l.from_id === selected?.id || l.to_id === selected?.id,
    ),
  );
  let matches = $derived(
    library.entries.filter(
      (e) =>
        (!filter || e.preset === filter) &&
        [
          primary(e),
          e.data.organization,
          e.data.aliases,
          e.data.keywords,
          ...e.bullets.map((b) => b.text),
        ]
          .join(" ")
          .toLowerCase()
          .includes(query.toLowerCase()),
    ),
  );
  const profileLinks = ["github", "linkedin", "website"];
  const lists = ["keywords", "tags", "aliases", "needs_context", "coauthors"];
  function reset(entry?: Entry, next = "experience") {
    changes.dirty = false;
    error = "";
    selected = entry;
    kind = entry?.preset ?? next;
    fields = {};
    skills = [];
    skill = "";
    bullet = "";
    editing = undefined;
    link = "";
    custom = entry?.preset ?? "";
    description = entry?.description ?? "";
    extra = $state.snapshot(entry?.fields ?? []);
    for (const [key, val] of Object.entries(entry?.data ?? {})) {
      if (key === "links" && typeof val === "object" && val)
        Object.assign(fields, val);
      else
        fields[key] = Array.isArray(val) ? val.join(", ") : String(val ?? "");
    }
  }
  async function choose(entry?: Entry, next?: string) {
    if (await canLeave()) {
      note = "";
      reset(entry, next);
    }
  }
  async function run(action: () => Promise<string | undefined>, message = "") {
    if (changes.busy) return;
    changes.busy = true;
    error = "";
    note = "";
    try {
      const id = await action();
      library = await api("entry.list");
      reset(library.entries.find((e) => e.id === id));
      note = message;
    } catch (e) {
      error = String(e);
    } finally {
      changes.busy = false;
    }
  }
  onMount(() => {
    void run(async () => undefined);
  });
  function save() {
    const data: Params = { kind: descriptor ? kind : custom, fields: extra };
    const links = { ...(selected?.data.links as Record<string, string>) };
    for (const { name } of descriptor?.fields ?? [{ name: "title" }]) {
      if (!(name in fields)) continue;
      const value = fields[name].trim();
      if (kind === "profile" && profileLinks.includes(name)) {
        if (value) links[name] = value;
        else delete links[name];
      } else if (lists.includes(name)) data[name] = split(value);
      else if (name === "years") data[name] = value ? Number(value) : null;
      else if (value || selected) data[name] = value;
    }
    if (kind === "profile") data.links = links;
    else {
      for (const name of ["tags", "keywords"])
        data[name] = split(fields[name] ?? "");
      data.exclude = fields.exclude === "true";
      data.exclude_from_portfolio = fields.exclude_from_portfolio === "true";
      data.sort_hint = Number(fields.sort_hint || 0);
      data.description = description;
      if (kind === "skill")
        data.case_sensitive = fields.case_sensitive === "true";
      else
        data.skills = [...skills, skill.trim()]
          .filter(Boolean)
          .map((name) => ({ name }));
    }
    if (selected) data.entry_id = selected.id;
    return run(
      async () =>
        (await api(selected ? "entry.update" : "entry.create", data)).entry_id,
      "Entry saved",
    );
  }
  async function remove(id: string, parent?: string) {
    if (
      (await canLeave()) &&
      (await ask(
        "Delete this evidence from the library? Saved résumés keep their wording.",
      ))
    )
      void run(async () => {
        await api("entry.delete", { entry_id: id });
        return parent;
      }, "Deleted");
  }
  function saveBullet() {
    const values = {
      text: bullet,
      exclude: !!editing?.exclude,
      exclude_from_portfolio: !!editing?.exclude_from_portfolio,
    };
    return run(async () => {
      if (editing)
        await api("entry.update", { entry_id: editing.id, ...values });
      else
        await api("entry.create", {
          kind: "bullet",
          parent_id: selected?.id,
          ...values,
        });
      return selected?.id;
    }, "Bullet saved");
  }
  async function connect(l: Link, remove = false) {
    if (await canLeave())
      void run(async () => {
        await api(remove ? "entry.unlink" : "entry.link", l);
        return selected?.id;
      });
  }
</script>

<div class="workspace library">
  <aside class="panel stack">
    <div class="row">
      <h1>Library</h1>
      <button onclick={() => choose()}>New entry</button>
    </div>
    <a href="/build">Create or generate a résumé →</a>
    <input
      type="search"
      aria-label="Search library"
      placeholder="Search evidence"
      bind:value={query}
    />
    <select aria-label="Filter by type" bind:value={filter}>
      <option value="">All entries</option>{#each library.kinds as k}<option
          value={k.kind}
        >
          {k.label}
        </option>{/each}
    </select>
    <div class="list">
      {#each matches as entry (entry.id)}
        <button
          aria-pressed={selected?.id === entry.id}
          onclick={() => choose(entry)}
        >
          {primary(entry)}
          <small class="muted">{entry.data.organization ?? entry.preset}</small>
        </button>
      {:else}<p class="muted" role="status">
          {library.entries.length
            ? "No matching evidence"
            : "Start with a role, project or skill."}
        </p>{/each}
    </div>
  </aside>
  <div class="stack">
    {#if error}<p class="err" role="alert">{error}</p>{/if}
    {#if note}<p role="status">{note}</p>{/if}
    <fieldset class="panel stack" disabled={changes.busy}>
      <form
        class="stack"
        oninput={() => (changes.dirty = true)}
        onsubmit={(e) => {
          e.preventDefault();
          void save();
        }}
      >
        <fieldset class="stack" disabled={!!bullet || !!editing}>
          <div class="row">
            <h2>{selected ? primary(selected) : "Add evidence"}</h2>
            {#if selected}<button
                type="button"
                class="danger"
                onclick={() => remove(selected!.id)}
              >
                Delete entry
              </button>{/if}
          </div>
          {#if !selected}
            <label>
              Entry type<select
                value={kind}
                onchange={(e) => {
                  const next = e.currentTarget.value;
                  e.currentTarget.value = kind;
                  void choose(undefined, next);
                }}
                oninput={(e) => e.stopPropagation()}
              >
                {#each library.kinds as k}<option value={k.kind}>
                    {k.label}
                  </option>{/each}<option value="custom">Custom</option>
              </select>
            </label>
          {/if}
          {#if !descriptor}<label>
              Custom type<input
                required
                disabled={!!selected}
                bind:value={custom}
              />
            </label>{/if}
          <div class="fields">
            {#each descriptor?.fields ?? [{ label: "Title", name: "title", multiline: false }] as f}
              <label>
                {f.label}{#if f.multiline}<textarea bind:value={fields[f.name]}
                  ></textarea>{:else}<input bind:value={fields[f.name]} />{/if}
              </label>
            {/each}
          </div>
          {#if kind !== "profile"}
            {#if kind === "skill"}<label>
                <input
                  type="checkbox"
                  checked={fields.case_sensitive === "true"}
                  onchange={(e) =>
                    (fields.case_sensitive = String(e.currentTarget.checked))}
                />Match exact case
              </label>
              <p class="muted">{linked.length} evidence links</p>
            {:else}
              <div class="row">
                <input
                  aria-label="Skill"
                  list="skills"
                  placeholder="Find or create a skill"
                  bind:value={skill}
                />
                <button
                  type="button"
                  disabled={!skill.trim()}
                  onclick={() => {
                    skills.push(skill.trim());
                    skill = "";
                  }}
                >
                  Add skill
                </button>
              </div>
              <datalist id="skills">
                {#each library.entries.filter((e) => e.preset === "skill") as s}<option
                    value={primary(s)}
                  >
                    {String(s.data.aliases ?? "")}
                  </option>{/each}
              </datalist>
              <div class="row">
                {#each skills as name, i}<button
                    type="button"
                    onclick={() => skills.splice(i, 1)}
                  >
                    {name} ×
                  </button>{/each}
              </div>
            {/if}
            <details>
              <summary>Visibility and additional fields</summary>
              <div class="stack">
                <div class="fields">
                  <label>
                    Keywords<input bind:value={fields.keywords} />
                  </label><label>
                    Tags<input bind:value={fields.tags} />
                  </label><label>
                    Sort order<input
                      inputmode="numeric"
                      bind:value={fields.sort_hint}
                    />
                  </label>
                </div>
                <label>
                  Public description<textarea bind:value={description}
                  ></textarea>
                </label>
                {#each extra as f, i}<div class="row">
                    <input
                      placeholder="Field"
                      aria-label="Field name"
                      bind:value={f.label}
                    /><input
                      aria-label="Field value"
                      bind:value={f.value}
                    /><button
                      type="button"
                      onclick={() => {
                        extra.splice(i, 1);
                        changes.dirty = true;
                      }}
                    >
                      Remove
                    </button>
                  </div>{/each}
                <button
                  type="button"
                  onclick={() => {
                    extra.push({ label: "", value: "" });
                    changes.dirty = true;
                  }}
                >
                  Add field
                </button>
                {#each ["exclude", "exclude_from_portfolio"] as key}<label>
                    <input
                      type="checkbox"
                      checked={fields[key] === "true"}
                      onchange={(e) =>
                        (fields[key] = String(e.currentTarget.checked))}
                    />{key === "exclude"
                      ? "Exclude from generation"
                      : "Exclude from portfolio"}
                  </label>{/each}
              </div>
            </details>
          {/if}
          <div class="row">
            <button class="primary" disabled={!!bullet || !!editing}>
              Save entry
            </button><button
              type="button"
              onclick={() => choose(selected, kind)}
            >
              Reset
            </button>
          </div>
        </fieldset>
      </form>
      {#if selected}
        {#if descriptor?.has_bullets ?? true}
          <h3>Bullets</h3>
          {#each selected.bullets as b}
            <div class="row">
              <p>{b.text}</p>
              <button
                onclick={async () => {
                  if (await canLeave()) {
                    reset(selected);
                    editing = { ...b };
                    bullet = b.text;
                  }
                }}
              >
                Edit bullet
              </button><button onclick={() => remove(b.id, selected?.id)}>
                Delete bullet
              </button>
            </div>
          {/each}
          <label>
            {editing ? "Edit wording" : "New bullet"}<textarea
              disabled={changes.dirty && !bullet && !editing}
              bind:value={bullet}
              oninput={(e) =>
                (changes.dirty = !!editing || !!e.currentTarget.value)}
            ></textarea>
          </label>
          {#if editing}<label>
              <input
                type="checkbox"
                bind:checked={editing.exclude}
                onchange={() => (changes.dirty = true)}
              />Exclude from generation
            </label><label>
              <input
                type="checkbox"
                bind:checked={editing.exclude_from_portfolio}
                onchange={() => (changes.dirty = true)}
              />Exclude from portfolio
            </label>{/if}
          <div class="row">
            <button disabled={!bullet.trim()} onclick={saveBullet}>
              Save bullet
            </button><button onclick={() => choose(selected)}>Cancel</button>
          </div>
        {/if}
        <details>
          <summary>Linked evidence ({linked.length})</summary>
          {#each linked as l}
            {@const other = library.entries.find(
              (e) =>
                e.id === (l.from_id === selected?.id ? l.to_id : l.from_id),
            )}
            <div class="row">
              <strong>{other ? primary(other) : l.to_id}</strong><button
                onclick={() => connect(l, true)}
              >
                Unlink
              </button>
            </div>
          {/each}
          <div class="row">
            <select aria-label="Link evidence" bind:value={link}>
              <option value="">
                Choose entry
              </option>{#each library.entries.filter((e) => e.id !== selected?.id) as e}<option
                  value={e.id}
                >
                  {primary(e)}
                </option>{/each}
            </select>
            <button
              disabled={!link}
              onclick={() =>
                connect({ from_id: selected!.id, to_id: link, rel: "related" })}
            >
              Link
            </button>
          </div>
        </details>
      {/if}
    </fieldset>
  </div>
</div>
