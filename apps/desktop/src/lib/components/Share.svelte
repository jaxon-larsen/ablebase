<script lang="ts">
  import { onMount } from "svelte";
  import {
    api,
    primary,
    split,
    type Fields,
    type LinkDestination,
    type Placement,
    type Params,
    type Library,
    type Preview,
    type Entry,
  } from "$lib/api";
  import { fieldLabel, skillMatches } from "$lib/text";
  import { changes } from "$lib/changes.svelte";
  let {
    item,
    draft,
    pending,
    done,
    cancel,
  }: {
    item: Placement;
    draft: Preview;
    pending?: Params;
    done: () => Promise<void>;
    cancel: () => void;
  } = $props();
  type Result = Awaited<ReturnType<typeof api<"resume.save_evidence">>>;
  let library = $state<Library>(),
    error = $state(""),
    preview = $state<Result>(),
    parentId = $state(""),
    together = $state(false),
    kind = $state(""),
    sourceAction = $state("update");
  let fields = $state<string[]>([]),
    links = $state<string[]>([]),
    children = $state<string[]>([]),
    skills = $state(""),
    selected = $state<Fields>({}),
    mapped = $state<Fields>({});
  const owner = $derived(
    draft.document.sections
      .flatMap((s) => s.placements)
      .find(
        (p) =>
          p.id === pending?.parent_id ||
          p.children.some((c) => c.id === item.id),
      ),
  );
  const localBullet = $derived(
    item.kind === "bullet" &&
      (!item.source_id || sourceAction === "create") &&
      !owner?.source_id,
  );
  const parentOptions = $derived(
    library?.entries.filter(
      (e) =>
        !["skill", "profile"].includes(e.preset) &&
        (!owner || (owner.kind === "role") === (e.preset === "experience")),
    ) ?? [],
  );
  const target = $derived(together && owner ? owner : item);
  const profile = $derived(
    target.kind === "profile" || target.kind === "paragraph",
  );
  const current = $derived(
    library?.entries.find(
      (e) => e.id === (profile ? "profile" : target.source_id),
    ),
  );
  const action = $derived(
    (profile ? current : target.source_id) ? sourceAction : "create",
  );
  const type = $derived(
    profile
      ? "profile"
      : target.kind === "entry"
        ? current?.preset || kind
        : target.kind === "role"
          ? "experience"
          : target.kind,
  );
  const support = $derived(["entry", "role"].includes(target.kind));
  const record = $derived(library?.kinds.find((k) => k.kind === type));
  const types = $derived(
    [
      ...new Set([
        ...(library?.kinds.map((k) => k.kind) ?? []),
        ...(library?.entries.map((e) => e.preset) ?? []),
      ]),
    ].filter((t) => !["profile", "skill", "experience", "bullet"].includes(t)),
  );
  const descendants = $derived(
    together
      ? [item]
      : target.children.filter(
          (c) => c.kind === "bullet" && !c.source_id && !c.hidden,
        ),
  );
  const allowed = $derived(
    Object.keys(target.fields).filter((k) => {
      if (target.kind === "paragraph" || target.kind === "bullet")
        return k === "text";
      if (target.kind === "profile")
        return (
          k in target.fields &&
          ["full_name", "phone", "headline", "location", "email"].includes(k)
        );
      if (target.kind === "skill") return k === "name";
      return (
        k === "title" ||
        ([
          "organization",
          "location",
          "degree",
          "minor",
          "graduation",
          "gpa",
          "project_type",
          "issuer",
          "code",
          "semester",
          "venue",
          "status",
        ].includes(k) &&
          record?.fields.some((f) => f.name === k))
      );
    }),
  );
  const extra = $derived(
    support
      ? (record?.fields.filter(
          (field) => field.shareable && !allowed.includes(field.name),
        ) ?? [])
      : [],
  );
  const display = fieldLabel;
  const matches = (name: string) => skillMatches(library?.entries ?? [], name);
  const skillNames = $derived(
    target.kind === "skill" && action === "create"
      ? [target.fields.name]
      : split(skills),
  );
  function matchLabel(e: Entry) {
    return [primary(e), e.data.category, e.data.organization, e.data.location]
      .filter(Boolean)
      .join(" · ");
  }
  function resetFields() {
    fields = profile ? [] : [...allowed];
    links = [];
    mapped = {};
    selected = {};
    children = descendants.map((c) => c.id);
    skills = "";
    preview = undefined;
  }
  async function load() {
    error = "";
    try {
      library = await api("entry.list");
      sourceAction = item.variant_id ? "alternative" : "update";
      resetFields();
    } catch (e) {
      error = String(e);
    }
  }
  onMount(() => {
    void load();
  });
  function invalidate() {
    changes.dirty = true;
    preview = undefined;
    error = "";
  }
  function old(key: string) {
    return preview?.before?.data[key];
  }
  function oldLink(dest?: LinkDestination) {
    if (!dest?.existing) return;
    if (dest.storage === "fields")
      return preview?.before?.fields?.find(
        (f) => f.kind === "link" && f.label === dest.label &&
          ["both", "resume"].includes(f.destination ?? ""),
      )?.content;
    if (!profile) return old(dest.label);
    const links = preview?.before?.data.links;
    if (links && typeof links === "object") return Reflect.get(links, dest.label);
  }
  async function submit(confirm = false) {
    if (changes.busy) return;
    changes.busy = true;
    error = "";
    try {
      const params: Params = {
        resume_id: draft.resume_id,
        expected_revision: draft.revision,
        action,
        placement_id: target.id,
        fields,
        links,
        child_ids: children,
        pending,
      };
      if (profile || target.kind === "entry") params.kind = type;
      if (support) {
        params.mapped_fields = Object.fromEntries(
          Object.entries(mapped).filter(([, v]) => v?.trim()),
        );
        params.skills = split(skills).map((name) =>
          selected[name] ? { skill_id: selected[name] } : { name },
        );
      }
      if (
        target.kind === "skill" &&
        action === "create" &&
        selected[target.fields.name]
      )
        params.skill_id = selected[target.fields.name];
      if (localBullet && !together) params.parent_id = parentId;
      if (confirm && preview) {
        params.preview_id = preview.preview_id;
        params.confirm = true;
      }
      const result = await api("resume.save_evidence", params);
      if (result.applied) {
        preview = undefined;
        changes.dirty = false;
        await done();
      } else preview = result;
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
      preview = undefined;
    } finally {
      changes.busy = false;
    }
  }
</script>

<form
  class="stack"
  oninput={invalidate}
  onsubmit={(e) => {
    e.preventDefault();
    void submit();
  }}
>
  <h2>
    {profile
      ? "Library profile"
      : action === "create"
        ? "Add to Library"
        : "Apply to Library"}
  </h2>
  {#if library}
    {#if item.source_id && !profile && item.kind !== "bullet" && !item.children.some((c) => c.source_id)}
      <label
        >Library action<select bind:value={sourceAction}>
          <option value="update">Update existing evidence</option>
          <option value="create">Save as new evidence</option>
        </select></label
      >
    {/if}
    {#if localBullet}
      {#if owner}<label
          ><input
            type="checkbox"
            checked={together}
            onchange={(e) => {
              together = e.currentTarget.checked;
              kind = "";
              resetFields();
            }}
          />Save {owner.fields.title} with this bullet</label
        >{/if}
      {#if !together}<label
          >Library parent<select required bind:value={parentId}
            ><option value="">Choose an entry</option
            >{#each parentOptions as e}<option value={e.id}
                >{matchLabel(e)} · {e.preset}</option
              >{/each}</select
          ></label
        >
        {#if owner}<small
            >This also links {owner.fields.title} to the selected entry.</small
          >{/if}
      {/if}
    {/if}
    {#if target.kind === "entry" && !target.source_id}
      <label
        >Library type<select
          required
          value={kind}
          onchange={(e) => {
            kind = e.currentTarget.value;
            resetFields();
          }}
          ><option value="">Choose a type</option>{#each types as t}<option
              value={t}>{display(t)}</option
            >{/each}</select
        ></label
      >
    {/if}
    {#if target.kind === "bullet" && owner}<p>
        {owner.fields.title}{owner.fields.organization
          ? " · " + owner.fields.organization
          : ""}
      </p>{/if}
    {#if target.kind === "bullet" && target.source_id}
      <label
        >Wording<select aria-label="Wording" bind:value={sourceAction}>
          <option value="update" disabled={!!item.variant_id}
            >Update primary wording</option
          ><option value="alternative">Save as alternative</option><option
            value="create">Save as new bullet</option
          ></select
        ></label
      >
      {#if item.variant_id}<small
          >Use primary wording on the résumé before editing the original.</small
        >{/if}
    {/if}
    {#if target.kind === "paragraph"}
      <label
        ><input
          type="checkbox"
          required
          checked={fields.includes("text")}
          onchange={(e) => (fields = e.currentTarget.checked ? ["text"] : [])}
        />Use this paragraph as the profile summary</label
      >
    {:else if target.kind !== "bullet"}
      {#if target.kind === "profile"}<p>Choose fields to share.</p>{/if}
      {#each allowed as key}<label class="check"
          ><input type="checkbox" value={key} bind:group={fields} /><span
            >{display(key)}<small>{target.fields[key] || "Clear value"}</small
            ></span
          ></label
        >{/each}
    {/if}
    {#if support || target.kind === "profile"}
      {#each Object.entries(target.links) as [key, url]}<label class="check"
          ><input type="checkbox" value={key} bind:group={links} /><span
            >{key}<small>{url}</small></span
          ></label
        >{/each}
    {/if}
    {#if support}
      {#if extra.length}<details>
          <summary>Map other fields</summary>
          {#each Object.entries(target.fields).filter(([k]) => !allowed.includes(k)) as [k, v]}<p
            >
              {display(k)} · {v}
            </p>{/each}
          {#each extra as f}<label
              >{f.label}<input bind:value={mapped[f.name]} /></label
            >{/each}
        </details>{/if}
      {#if descendants.length}<strong>Bullets</strong>
        {#each descendants as c}<label class="check"
            ><input
              type="checkbox"
              value={c.id}
              disabled={together}
              bind:group={children}
            />{c.fields.text}</label
          >{/each}
      {/if}
      <label
        >Skills to link<input
          placeholder="Separate with commas"
          bind:value={skills}
        /></label
      >
    {/if}
    {#each skillNames as n}
      {@const options = matches(n)}
      {#if options.length > 1}<label
          >Which {n}?<select required bind:value={selected[n]}
            ><option value="">Choose a skill</option>
            {#each options as s}<option value={s.id}
                >{matchLabel(s)} · {s.id}</option
              >{/each}</select
          ></label
        >{/if}
    {/each}
    {#if preview}
      <div class="stack review" role="status">
        <h3>Library changes</h3>
        {#if preview.parent}<p>
            Parent · {String(
              preview.parent.data.title ??
                preview.parent.data.name ??
                preview.parent.data.institution ??
                "",
            )}
            {String(preview.parent.data.organization ?? "")}
          </p>{/if}
        {#if preview.reuse}
          <p>
            Reuse {library.entries.find((e) => e.id === preview?.reuse)?.data
              .name ?? preview.reuse}
          </p>
        {:else}
          {#each Object.entries(preview.patch) as [key, v]}
            {#if key !== "links" && !preview.link_destinations?.some(d => !profile && d.storage === "legacy" && d.label === key)}
              <div>
                <strong>{display(key)}</strong
                >{#if old(key) != null && old(key) !== v}<p class="muted">
                    Current · {String(old(key))}
                  </p>{/if}
                <p>
                  {action === "alternative" ? "New alternative · " : ""}{v ||
                    "Clear value"}
                </p>
              </div>
            {/if}
          {/each}
          {#each Object.entries(preview.shared_links) as [label, url]}
            {@const dest = preview.link_destinations?.find(
              (d) => d.key === label,
            )}
            {@const previous = oldLink(dest)}
            <div>
              <strong>{dest?.label ?? label}</strong>
              {#if previous && previous !== url}<p class="muted">
                  Current · {previous}
                </p>{/if}
              <p>{url}</p>
              {#if dest}<small
                  >{dest.existing ? "Updates existing link" : "New link"} · {dest.destination ===
                  "both"
                    ? "Shown on résumé and portfolio"
                    : "Résumé only"}</small
                >{/if}
            </div>
          {/each}
          {#each preview.children ?? [] as c}<p>Add bullet · {c.text}</p>{/each}
          {#each preview.skill_changes ?? [] as s}<p>
              {s.reuse ? "Link" : "Create and link"}
              {s.name}
            </p>{/each}
        {/if}
        {#if (action === "create" && !preview.reuse && !profile) || preview.children?.length}<small
            >New entries and bullets are included in portfolio exports by
            default.</small
          >{/if}
        <small>Résumé Undo leaves Library changes in place.</small>
      </div>
      <button type="button" class="primary" onclick={() => submit(true)}
        >Confirm library change</button
      >
    {:else}<button disabled={profile && !fields.length && !links.length}
        >Preview library change</button
      >{/if}
  {:else if !error}<p>Loading Library…</p>{:else}<button
      type="button"
      onclick={load}>Retry</button
    >{/if}
  {#if error}<p class="err" role="alert">{error}</p>{/if}
  <button type="button" onclick={cancel}
    >{pending ? "Back to edit" : "Cancel"}</button
  >
</form>

<style>
  .check {
    align-items: flex-start;
    font-weight: 500;
  }
  .check input {
    margin-top: 0.2rem;
  }
  small {
    font-size: 0.87rem;
    font-weight: 400;
    display: block;
    color: var(--ink-muted);
  }
  .review {
    border-top: 1px solid var(--stroke);
    padding-top: 1rem;
  }
  form {
    overflow-wrap: anywhere;
  }
</style>
