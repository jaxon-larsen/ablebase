<script lang="ts">
  import { onMount } from "svelte";
  import { goto } from "$app/navigation";
  import {
    api,
    resumeUrl,
    primary,
    type Summary,
    type Section,
    type Template,
    type Entry,
  } from "$lib/api";
  import SectionForm from "$lib/components/SectionForm.svelte";
  import { changes } from "$lib/changes.svelte";
  let resumes = $state<Summary[]>([]),
    templates = $state<Template[]>([]),
    choices = $state<Section[]>([]),
    skills = $state<Entry[]>([]);
  let label = $state("My résumé"),
    selected = $state(""),
    pages = $state(1),
    posting = $state(""),
    sections = $state<Section[]>([]);
  let manual = $state(true),
    error = $state(""),
    choice = $state(0),
    strict = $state(false);
  let reviewed = $state<string>(),
    confirmed = $state<string[]>([]),
    reasons = $state<Record<string, string>>({}),
    unmatched = $state<string[]>([]);
  function template(id: string) {
    const t = templates.find((x) => x.template_id === id);
    if (!t) return;
    selected = id;
    pages = t.page_target;
    sections = $state.snapshot(t.sections);
  }
  function move(i: number, delta: number) {
    const [s] = sections.splice(i, 1);
    sections.splice(i + delta, 0, s);
    changes.dirty = true;
  }
  async function run(fn: () => Promise<void>) {
    error = "";
    changes.busy = true;
    try {
      await fn();
    } catch (e) {
      error = String(e);
    } finally {
      changes.busy = false;
    }
  }
  onMount(() => {
    void run(async () => {
      const [list, designs, settings, options] = await Promise.all([
        api("resume.list"),
        api("template.list"),
        api("library.settings"),
        api("template.sections"),
      ]);
      resumes = list.resumes;
      templates = designs.templates;
      choices = options.sections;
      template(settings.default_template_id);
      skills = (await api("entry.list", { kind: "skill" })).entries.filter(
        (e) => !e.data.exclude,
      );
    });
  });
  async function review() {
    const result = await api("resume.match", { posting });
    confirmed = result.matched.map((m) => m.skill_id);
    reviewed = posting;
    unmatched = result.unmatched_jd_terms;
    reasons = Object.fromEntries(
      [...result.matched, ...result.unresolved].map((m) => [
        m.skill_id,
        m.reason + " · " + m.term + " · " + m.priority,
      ]),
    );
  }
  async function submit() {
    const common = {
      label,
      template_id: selected,
      page_target: pages,
      sections,
    };
    const draft: Summary & { report?: { warnings: string[] } } = manual
      ? await api("resume.create", common)
      : await api("resume.build", {
          ...common,
          strict_fit: strict,
          ...(posting ? { posting, confirmed_skills: confirmed } : {}),
        });
    changes.dirty = false;
    changes.busy = false;
    await goto(resumeUrl(draft.resume_id), {
      state: { warnings: draft.report?.warnings ?? [] },
    });
  }
</script>

<div class="workspace">
  <aside class="panel stack">
    <h2>Saved résumés</h2>
    {#each resumes as draft}<a href={resumeUrl(draft.resume_id)}>
        {draft.label} <small class="muted">· revision {draft.revision}</small>
      </a>
    {:else}<p class="muted">No saved résumés yet.</p>{/each}
  </aside>
  <form
    class="panel"
    onsubmit={(e) => {
      e.preventDefault();
      void run(submit);
    }}
    oninput={() => (changes.dirty = true)}
  >
    <fieldset class="stack" disabled={changes.busy}>
      <h1>New résumé</h1>
      <div class="row">
        <button
          type="button"
          aria-pressed={manual}
          onclick={() => (manual = true)}
        >
          Create a résumé
        </button>
        <button
          type="button"
          aria-pressed={!manual}
          onclick={() => (manual = false)}
        >
          Generate from library
        </button>
      </div>
      <label>Résumé name<input required bind:value={label} /></label>
      <div class="fields">
        <label>
          Template<select
            value={selected}
            onchange={(e) => template(e.currentTarget.value)}
          >
            {#each templates as t}<option value={t.template_id}>
                {t.name}
              </option>{/each}
          </select>
        </label>
        <label>
          Pages (0 for unlimited)<input
            type="number"
            min="0"
            required
            step="1"
            bind:value={pages}
          />
        </label>
      </div>
      {#if !manual}
        <label>
          Posting (optional)<textarea
            rows="5"
            bind:value={posting}
            oninput={() => {
              reviewed = undefined;
              confirmed = [];
            }}></textarea>
        </label>
        {#if posting}
          <button
            type="button"
            disabled={!posting.trim()}
            onclick={() => run(review)}
          >
            Review matches
          </button>
          {#if reviewed === posting}
            <p>
              {confirmed.length} skills selected. Building confirms this list, including
              an empty list.
            </p>
            {#each skills as s}<label>
                <input
                  type="checkbox"
                  value={s.id}
                  bind:group={confirmed}
                />{primary(s)}
                <small class="muted">{reasons[s.id] ?? ""}</small>
              </label>{/each}
            {#if unmatched.length}<p class="muted">
                Unmatched terms · {unmatched.join(", ")}
              </p>{/if}
          {/if}
        {/if}
        <label>
          <input type="checkbox" bind:checked={strict} />Require a fit within
          the page target
        </label>
      {/if}
      <details>
        <summary>Sections ({sections.length})</summary>
        {#each sections as section, i (section.id)}
          <details>
            <summary>
              {section.title}{section.hidden ? " (hidden)" : ""}
            </summary>
            <SectionForm bind:section={sections[i]} />
            <div class="row">
              <button type="button" disabled={!i} onclick={() => move(i, -1)}>
                Move up
              </button>
              <button
                type="button"
                disabled={i === sections.length - 1}
                onclick={() => move(i, 1)}
              >
                Move down
              </button>
              <button
                type="button"
                onclick={() => {
                  sections.splice(i, 1);
                  changes.dirty = true;
                }}
              >
                Remove section
              </button>
            </div>
          </details>
        {/each}
        <div class="row">
          <select aria-label="Section type" bind:value={choice}>
            {#each choices as c, i}<option value={i}>{c.title}</option>{/each}
          </select>
          <button
            type="button"
            onclick={() => {
              sections.push({
                ...$state.snapshot(choices[choice]),
                id: crypto.randomUUID(),
              });
              changes.dirty = true;
            }}
          >
            Add section
          </button>
        </div>
      </details>
      <button
        class="primary"
        disabled={!selected || (!manual && !!posting && posting !== reviewed)}
      >
        {manual ? "Create draft" : "Build résumé"}
      </button>
    </fieldset>
    {#if error}<p role="alert" class="err">{error}</p>{/if}
  </form>
</div>
