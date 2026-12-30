<script lang="ts">
  import { placementTitle } from "$lib/text";
  import type { Candidate, Params, Section, Placement } from "$lib/api";
  let {
    sections,
    candidates,
    scoped = false,
    within,
    suggestions = [],
    trimmed = [],
    change,
    query = $bindable(""),
  }: {
    sections: Section[];
    candidates: Candidate[];
    scoped?: boolean;
    within?: Placement;
    suggestions?: Section[];
    trimmed?: string[];
    change: (edits: Params[], removed: string[]) => void;
    query?: string;
  } = $props();
  type Copy = { item: Placement; section: Section; parent?: Placement };
  type Pick = { id: string; section: Section; parent?: string };
  let removed = $state<string[]>([]),
    added = $state<Record<string, Pick>>({});
  let destinations = $state<Record<string, string>>({}),
    parents = $state<Record<string, string>>({});
  let filter = $state("");
  const source = $derived(new Map(candidates.map((c) => [c.source_id, c])));
  const available = $derived([
    ...sections.filter((s) => !s.hidden),
    ...suggestions.filter((s) => !sections.some((t) => t.id === s.id)),
  ]);
  const copies = $derived.by(() => {
    const map = new Map<string, Copy[]>();
    function include(item: Placement, section: Section, parent?: Placement) {
      if (item.hidden || !item.source_id) return;
      const list = map.get(item.source_id) ?? [];
      list.push({ item, section, parent });
      map.set(item.source_id, list);
    }
    for (const s of sections)
      if (!s.hidden)
        for (const item of s.placements)
          if (!item.hidden && (!within || item.id === within.id)) {
            if (!within) include(item, s);
            for (const child of item.children) include(child, s, item);
          }
    return map;
  });
  const groups = $derived.by(() => {
    const groups = new Map<string, Candidate[]>();
    for (const c of candidates) {
      if (
        within &&
        !copies.has(c.source_id) &&
        (within.kind === "skill_group"
          ? c.kind !== "skill"
          : !within.source_id || c.parent_id !== within.source_id)
      )
        continue;
      if (c.kind === "profile" && !c.title?.trim()) continue;
      if (scoped && !copies.has(c.source_id) && !targets(c).length) continue;
      const kind = source.get(c.parent_id ?? "")?.kind ?? c.kind;
      const list = groups.get(kind) ?? [];
      list.push(c);
      groups.set(kind, list);
    }
    return Array.from(groups, ([kind, items]) => ({
      kind,
      items,
      title:
        suggestions.find(
          (s) => s.sources[0] === (kind === "profile" ? "summary" : kind),
        )?.title ?? kind[0].toUpperCase() + kind.slice(1),
    })).sort((a, b) => a.title.localeCompare(b.title));
  });
  function shown(c: Candidate) {
    const parent = source.get(c.parent_id ?? "");
    const text = [
      c.title,
      c.text,
      c.subtitle,
      parent?.title,
      parent?.subtitle,
      ...(copies.get(c.source_id) ?? []).map((x) => name(x.item)),
    ]
      .join(" ")
      .toLowerCase();
    return query
      .toLowerCase()
      .trim()
      .split(/\s+/)
      .every((term) => text.includes(term));
  }
  const name = placementTitle;
  function targets(c: Candidate) {
    if (within) return sections;
    const owner = source.get(c.parent_id ?? "") ?? c;
    const key = owner.kind === "profile" ? "summary" : owner.kind;
    const matching = available.filter(
      (s) =>
        s.sources.includes(key) ||
        (!!c.parent_id && s.sources.includes("bullet")) ||
        (s.sources.includes("other") &&
          owner.source_id.startsWith("custom/")) ||
        (c.section_ids.includes(s.id) && !s.sources.includes("bullet")),
    );
    const existing = matching.filter((s) =>
      sections.some((current) => current.id === s.id),
    );
    return existing.length ? existing : matching;
  }
  function destination(c: Candidate) {
    const options = targets(c);
    const pick =
      (c.parent_id ? added[c.parent_id]?.section.id : undefined) ??
      destinations[c.source_id] ??
      (c.parent_id ? destinations[c.parent_id] : null);
    return options.find((s) => s.id === pick) ?? options[0];
  }
  function owners(c: Candidate) {
    return (copies.get(c.parent_id ?? "") ?? []).filter(
      (x) =>
        !removed.includes(x.item.id) && x.section.id === destination(c)?.id,
    );
  }
  function selectedParent(c: Candidate) {
    const choices = owners(c);
    return (choices.find((x) => x.item.id === parents[c.source_id]) ?? choices[0])?.item.id;
  }
  function publish() {
    const edits: Params[] = [],
      labels: string[] = [];
    const ids = new Set(sections.map((s) => s.id));
    for (const list of copies.values())
      for (const { item, parent } of list) {
        if (
          removed.includes(item.id) &&
          (!parent || !removed.includes(parent.id))
        ) {
          edits.push({ op: "remove_placement", placement_id: item.id });
          labels.push(
            name(item) +
              (item.children.length
                ? " (including " +
                  item.children
                    .map((c) => name(c) + (c.hidden ? " [hidden]" : ""))
                    .join(", ") +
                  ")"
                : ""),
          );
        }
      }
    for (const [source_id, p] of Object.entries(added)) {
      if (!ids.has(p.section.id)) {
        edits.push({ op: "add_section", ...p.section });
        ids.add(p.section.id);
      }
      edits.push({
        op: "add_evidence",
        section_id: p.section.id,
        source_id,
        parent_id: p.parent,
        placement_id: p.id,
      });
    }
    // Remove empty automatic groups only when every child was explicitly removed.
    // End the section's lifetime in the replay log so it can be selected again.
    const gone = new Set(removed);
    for (const s of sections) {
      for (const group of s.placements) {
        if (
          group.kind === "skill_group" &&
          !within &&
          !group.manual &&
          group.children.length &&
          group.children.every((p) => gone.has(p.id))
        ) {
          edits.push({ op: "remove_placement", placement_id: group.id });
          gone.add(group.id);
        }
      }
      if (
        s.placements.length &&
        s.placements.every((p) => gone.has(p.id)) &&
        !within &&
        suggestions.some((t) => t.id === s.id) &&
        !Object.values(added).some((p) => p.section.id === s.id)
      ) {
        edits.push({ op: "remove_section", section_id: s.id });
      }
    }
    change(edits, labels);
  }
  function removeAdded(key: string) {
    const id = added[key]?.id;
    if (id)
      for (const [child, p] of Object.entries(added))
        if (p.parent === id) delete added[child];
    delete added[key];
  }
  function toggle(c: Candidate, checked: boolean) {
    const section = destination(c);
    if (!section) return;
    if (!checked) removeAdded(c.source_id);
    else {
      let parent = within?.id;
      if (!within && c.parent_id && !section.sources.includes("bullet")) {
        parent = selectedParent(c);
        if (!parent) {
          const owner = c.parent_id;
          if (!added[owner])
            added[owner] = { id: crypto.randomUUID(), section };
          parent = added[owner].id;
        }
      }
      added[c.source_id] = { id: crypto.randomUUID(), section, parent };
    }
    publish();
  }
  function keep(item: Placement, checked: boolean) {
    if (checked) removed = removed.filter((id) => id !== item.id);
    else {
      removed.push(item.id);
      for (const [key, p] of Object.entries(added))
        if (p.parent === item.id) removeAdded(key);
    }
    publish();
  }
  function reason(c: Candidate) {
    if (trimmed.includes(c.source_id)) return "Left out to fit the page target";
    if (c.confirmed === false) return "Not confirmed for this posting";
    if (c.reason === "excluded_source") return "Excluded from automatic drafts";
    if (!destination(c)) return "Needs a compatible section";
    if (c.reason === "unlinked_skill") return "No linked evidence";
    if (c.reason === "min_course_number") return "Below the course minimum";
    const options = targets(c);
    if (options.every((s) => s.manual_only)) return "Manual selection only";
    if (
      options.every(
        (s) =>
          s.max_entries === 0 ||
          (c.parent_id && (s.max_bullets === 0 || s.per_entry === 0)),
      )
    )
      return "Automatic limit is zero";
    if (
      !c.parent_id &&
      options.every(
        (s) =>
          s.max_entries != null &&
          s.placements.reduce(
            (sum, p) =>
              sum +
              (p.hidden
                ? 0
                : p.kind === "skill_group"
                  ? p.children.filter((row) => !row.hidden).length
                  : 1),
            0,
          ) >= s.max_entries!,
      )
    )
      return "Section limit reached";
    if (
      c.parent_id &&
      options.every(
        (s) =>
          s.max_bullets != null &&
          s.placements.reduce(
            (sum, p) =>
              sum +
              (p.hidden
                ? 0
                : p.kind === "bullet"
                  ? 1
                  : p.children.filter(
                      (row) => row.kind === "bullet" && !row.hidden,
                    ).length),
            0,
          ) >= s.max_bullets!,
      )
    )
      return "Bullet limit reached";
    return "";
  }
  const visible = $derived(
    groups
      .filter((g) => !filter || filter === g.kind)
      .map((g) => ({ ...g, items: g.items.filter(shown) }))
      .filter((g) => g.items.length),
  );
</script>

<div class="picker">
  <div class="filters">
    <input
      type="search"
      aria-label="Search evidence"
      placeholder="Search Library"
      bind:value={query}
    />
    <select aria-label="Filter by type" bind:value={filter}
      ><option value="">All types</option>
      {#each groups as g}<option value={g.kind}>{g.title}</option
        >{/each}</select
    >
  </div>
  {#each visible as group (group.kind)}
    <h3>{group.title}</h3>
    {#each group.items as c (c.source_id)}
      {@const key = c.source_id}
      {@const existing = copies.get(key) ?? []}
      {@const options = targets(c)}
      {@const owner = source.get(c.parent_id ?? "")}
      {@const note = reason(c)}
      <div class="choice" class:child={!!owner && targets(owner).length > 0}>
        {#each existing as copy, i (copy.item.id)}
          {@const inactive = !!copy.parent && removed.includes(copy.parent.id)}
          <label
            ><input
              type="checkbox"
              disabled={inactive}
              checked={!inactive && !removed.includes(copy.item.id)}
              onchange={(e) => keep(copy.item, e.currentTarget.checked)}
            />
            <span
              >{name(copy.item)}{#if existing.length > 1}<small
                  >Copy {i + 1} · {copy.section.title}</small
                >{/if}
              {#if copy.item.fields.organization}<small
                  >{copy.item.fields.organization}</small
                >{/if}
            </span></label
          >
        {:else}
          <label
            ><input
              type="checkbox"
              disabled={!options.length || c.confirmed === false}
              checked={!!added[key]}
              onchange={(e) => toggle(c, e.currentTarget.checked)}
            />
            <span
              >{c.title || c.text || c.kind}{#if c.subtitle}<small
                  >{c.subtitle}</small
                >{/if}
              {#if owner && (query || !targets(owner).length)}<small
                  >{owner.title}</small
                >{/if}
              {#if note}<small>{note}</small>{/if}</span
            ></label
          >
          {#if options.length > 1 && !added[key] && !(c.parent_id && added[c.parent_id])}
            <select
              aria-label={"Section for " + (c.title || c.text)}
              value={destination(c)?.id}
              onchange={(e) => (destinations[key] = e.currentTarget.value)}
            >
              {#each options as s, i}<option value={s.id}
                  >{s.title}{!sections.some((t) => t.id === s.id)
                    ? " (new)"
                    : options.filter((t) => t.title === s.title).length > 1
                      ? " (" + (i + 1) + ")"
                      : ""}</option
                >{/each}</select
            >
          {/if}
          {#if owners(c).length > 1 && !added[key] && !destination(c)?.sources.includes("bullet")}
            <select
              aria-label={"Parent copy for " + (c.title || c.text)}
              value={selectedParent(c)}
              onchange={(e) => (parents[key] = e.currentTarget.value)}
            >{#each owners(c) as x, i}<option value={x.item.id}
                  >{name(x.item)} · Copy {i + 1}</option
                >{/each}</select
            >
          {/if}
        {/each}
      </div>
    {/each}
  {:else}<p class="muted">
      {groups.length ? "No entries match." : "No Library entries available."}
    </p>{/each}
</div>

<style>
  .picker {
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .filters {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(6.5rem, 36%);
    gap: 0.55rem;
  }
  h3 {
    border-bottom: 1px solid var(--line);
    padding-bottom: 0.45rem;
    margin: 1.45rem 0 0.35rem;
  }
  .choice label {
    padding: 0.42rem 0.1rem;
    align-items: flex-start;
    cursor: pointer;
    font-weight: 600;
  }
  .child {
    padding-left: 1.45rem;
  }
  .child label {
    font-weight: 400;
  }
  input[type="checkbox"] {
    margin: 0.13rem 0.15rem 0 0;
  }
  small {
    display: block;
    color: var(--ink-muted);
    font-weight: 400;
    font-size: 0.85rem;
  }
  .choice select {
    margin: 0 0 0.35rem 1.8rem;
    width: calc(100% - 1.8rem);
    font-size: 0.86rem;
    padding: 0.3rem;
  }
</style>
