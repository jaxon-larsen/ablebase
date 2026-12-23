<script lang="ts">
  import { type Fields, type Params, type Placement } from "$lib/api";
  import { changes } from "$lib/changes.svelte";
  let {
    item,
    section,
    parent,
    kind,
    save,
    cancel,
    invalidate,
  }: {
    item?: Placement;
    section: string;
    parent?: string;
    kind: string;
    save: (edit: Params, preview: boolean) => void;
    cancel: () => void;
    invalidate: () => void;
  } = $props();
  const titles: Fields = {
    full_name: "Full name",
    email: "Email",
    phone: "Phone",
    location: "Location",
    headline: "Headline",
    title: "Title",
    organization: "Organization",
    gpa: "GPA",
    project_type: "Project type",
    dates: "Dates",
    text: "Text",
    name: "Skill name",
  };
  const defaults: Record<string, string[]> = {
    profile: ["full_name", "headline", "email", "phone", "location"],
    role: ["title", "organization", "location", "dates"],
    entry: ["title", "dates"],
    skill_group: ["title"],
    skill: ["name"],
    paragraph: ["text"],
    bullet: ["text"],
  };
  let fields = $state<Fields>({}),
    links = $state<{ key: string; url: string }[]>([]),
    extra = $state(""),
    bullets = $state("");
  function start() {
    fields = Object.fromEntries(
      [...new Set([...defaults[kind], ...Object.keys(item?.fields ?? {})])].map(
        (key) => [key, item?.fields[key] ?? ""],
      ),
    );
    links = Object.entries(item?.links ?? {}).map(([key, url]) => ({
      key,
      url,
    }));
  }
  start();
  function submit(preview: boolean) {
    const content = {
      fields: Object.fromEntries(
        Object.entries(fields).filter(
          ([k, v]) => v || item?.fields[k] !== undefined,
        ),
      ),
      links: Object.fromEntries(links.map((l) => [l.key, l.url])),
    };
    if (kind === "profile")
      return save({ op: "set_profile", ...content }, preview);
    if (item)
      return save(
        { op: "update_placement", placement_id: item.id, ...content },
        preview,
      );
    const children = bullets
      .split("\n")
      .map((x) => x.trim())
      .filter(Boolean)
      .map((text) => ({ kind: "bullet", fields: { text } }));
    const placement = { kind, ...content, children };
    save(
      parent
        ? { op: "add_child", parent_id: parent, placement }
        : { op: "add_placement", section_id: section, placement },
      preview,
    );
  }
</script>

<form
  class="stack"
  oninput={() => {
    changes.dirty = true;
    invalidate();
  }}
  onsubmit={(e) => {
    e.preventDefault();
    submit(false);
  }}
>
  <h3>
    {kind === "profile"
      ? "Contact details"
      : (item ? "Edit " : "Add ") + kind.replace("_", " ")}
  </h3>
  {#each Object.keys(fields) as key}
    <label>
      {titles[key] ?? key}{#if key === "text" || key === "details"}<textarea
          bind:value={fields[key]}></textarea>{:else}<input
          bind:value={fields[key]}
        />{/if}
    </label>
  {/each}
  {#if !item && (kind === "role" || kind === "entry")}<label>
      Bullets (one per line)<textarea rows="4" bind:value={bullets}></textarea>
    </label>{/if}
  <div class="row">
    <input
      aria-label="New field label"
      placeholder="Field label"
      bind:value={extra}
    />
    <button
      type="button"
      disabled={!extra.trim() || extra.trim() in fields}
      onclick={() => {
        fields = { ...fields, [extra.trim()]: "" };
        extra = "";
      }}
    >
      Add field
    </button>
  </div>
  {#each links as link, i}
    <div class="row">
      <input
        required
        placeholder="Label"
        aria-label="Link label"
        bind:value={link.key}
      /><input
        required
        placeholder="https://"
        aria-label="Link address"
        bind:value={link.url}
      />
      <button
        type="button"
        onclick={() => {
          links.splice(i, 1);
          changes.dirty = true;
        }}
      >
        Remove link
      </button>
    </div>
  {/each}
  <button
    type="button"
    onclick={() => {
      links.push({ key: "", url: "" });
      changes.dirty = true;
    }}
  >
    Add link
  </button>
  <div class="row">
    <button
      class="primary"
      disabled={new Set(links.map((l) => l.key)).size !== links.length}
    >
      Save changes
    </button><button type="button" onclick={() => submit(true)}>
      Preview changes
    </button><button type="button" onclick={cancel}>Discard</button>
  </div>
</form>
