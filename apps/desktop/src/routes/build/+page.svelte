<script lang="ts">
  import { goto } from "$app/navigation";
  import { onMount } from "svelte";
  import {
    api,
    buildResume,
    encodeSelectionId,
    FILE_KIND_LABELS,
    libraryInfo,
    matchJob,
    resumeTitle,
    upsertJob,
    type Job,
    type MatchItem,
    type MatchProposal,
    type ResumeFileKind,
    type ResumeSelection,
    type SkillSummary,
  } from "$lib/api";
  import { newEntityId } from "$lib/slug";

  type Starter = {id:string;name:string;pages:number;outline:{sections:{title:string}[];style:{name:string;color:string}}};
  let starters=$state<Starter[]>([]);
  let starter=$state("professional");
  let strictFit=$state(false);
  let generalSkills=$state(false);
  let pageTarget=$state(1);
  let jd = $state("");
  let mode = $derived<"job"|"general">(jd.trim()?"job":"general");
  let title = $state("");
  let company = $state("");
  let name = $state("");
  let hasLibraryRules = $state(false);
  let libraryEnforceRules = $state(false);
  let enforceRules = $state({ job: true, general: false });
  let fileKind = $state<ResumeFileKind>("pdf");
  const fileKinds: ResumeFileKind[] = ["pdf", "docx"];
  let busy = $state(false);
  let loadingDefaults = $state(true);
  let error = $state("");
  let status = $state("");
  let saved = $state<ResumeSelection[]>([]);
  let jobs = $state(new Map<string, Job>());
  let loadingSaved = $state(true);
  let savedError = $state("");
  const dateFormat = new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" });

  // Match → confirm → pack. The job row is saved before `match`, and the build reuses its id.
  let jobId = $state<string | null>(null);
  let proposal = $state<MatchProposal | null>(null);
  let proposalJd = $state("");
  let checked = $state<Record<string, boolean>>({});
  let added = $state<SkillSummary[]>([]);
  let librarySkills = $state<SkillSummary[]>([]);
  const reviewing = $derived(mode === "job" && proposal !== null);
  const stale = $derived(reviewing && proposalJd !== jd.trim());
  const confirmedIds = $derived([
    ...Object.keys(checked).filter((id) => checked[id]),
    ...added.map((s) => s.id),
  ]);
  const addable = $derived.by(() => {
    const listed = new Set([
      ...(proposal?.matched ?? []).map((m) => m.skill_id),
      ...(proposal?.unresolved ?? []).map((m) => m.skill_id),
      ...added.map((s) => s.id),
    ]);
    return librarySkills.filter((s) => !s.exclude && !listed.has(s.id));
  });

  onMount(() => {
    void loadSaved();
    void api<{starters:Starter[];saved:(Starter & {kind:string})[]}>("preset.list").then(r=>starters=[...r.starters,...r.saved.filter(item=>item.kind==="starter")]).catch(e=>error=String(e));
    void libraryInfo().then(({ settings }) => {

      const r = settings.rules;
      hasLibraryRules = r.enforce_rules || r.require_evidence || r.max_skills_per_heading !== null || r.detect_duplicate_skills || r.min_course_number !== null;
      libraryEnforceRules = r.enforce_rules;
      enforceRules.job = true;
      enforceRules.general = false;
    }).catch((e) => (error = String(e))).finally(() => (loadingDefaults = false));
  });

  async function loadSaved() {
    loadingSaved = true;
    savedError = "";
    try {
      const [selections, jobList] = await Promise.all([
        api<{ items: ResumeSelection[] }>("selection.list"),
        api<{ items: Job[] }>("job.list"),
      ]);
      saved = selections.items.sort((a, b) =>
        b.updated_at.localeCompare(a.updated_at) || a.id.localeCompare(b.id),
      );
      jobs = new Map(jobList.items.map((job) => [job.id, job]));
    } catch (e) {
      savedError = String(e);
    } finally {
      loadingSaved = false;
    }
  }

  function updatedLabel(timestamp: string) {
    const date = new Date(timestamp);
    return Number.isNaN(date.getTime()) ? "" : dateFormat.format(date);
  }

  function currentLabel() {
    return name.trim() || (mode === "general" ? starters.find(s=>s.id===starter)?.name ?? "Resume" : null);
  }

  function currentJob(id: string) {
    return {
      id,
      title: mode === "job" ? title.trim() || null : null,
      company: mode === "job" ? company.trim() || null : null,
      jd_text: mode === "job" ? jd : "",
      mode,
    };
  }

  function ensureJobId() {
    const label = currentLabel();
    jobId ??= newEntityId("job", label || [company.trim(), title.trim()].filter(Boolean).join("-") || "resume");
    return jobId;
  }

  function submit(event: SubmitEvent) {
    event.preventDefault();
    if (mode === "job" && (!proposal || stale)) void review();
    else void build(false);
  }

  async function review() {
    if (busy) return;
    error = "";
    status = "";
    if (!jd.trim()) {
      error = "Paste a job description first.";
      return;
    }
    busy = true;
    status = "Matching your skills to the job description…";
    try {
      const id = ensureJobId();
      await upsertJob(currentJob(id));
      const [next, skills] = await Promise.all([
        matchJob(id),
        librarySkills.length
          ? Promise.resolve(librarySkills)
          : api<{ items: SkillSummary[] }>("entity.list", { kind: "skill" }).then((r) => r.items),
      ]);
      librarySkills = skills;
      proposal = next;
      proposalJd = jd.trim();
      checked = Object.fromEntries([
        ...next.matched.map((m) => [m.skill_id, true] as const),
        ...next.unresolved.map((m) => [m.skill_id, false] as const),
      ]);
      added = [];
      status = "";
    } catch (e) {
      error = String(e);
      status = "";
    } finally {
      busy = false;
    }
  }

  function addSkill(event: Event & { currentTarget: HTMLSelectElement }) {
    const skill = addable.find((s) => s.id === event.currentTarget.value);
    if (skill) added = [...added, skill];
    event.currentTarget.value = "";
  }

  function removeAdded(id: string) {
    added = added.filter((s) => s.id !== id);
  }

  function hitDetail(item: MatchItem) {
    return `${item.priority} · “${item.term}”`;
  }

  async function build(acceptAll: boolean) {
    if (busy) return;
    error = "";
    status = "";
    if (mode === "job" && !jd.trim()) {
      error = "Paste a job description first.";
      return;
    }
    busy = true;
    try {
      status = "Selecting evidence for your resume…";
      const label = currentLabel();
      const id = ensureJobId();
      const enforceOverride = !hasLibraryRules
        ? null
        : !enforceRules[mode]
          ? false
          : mode === "general" && libraryEnforceRules
            ? true
            : null;
      const tailored = mode === "job";
      const built = await buildResume({
        job: currentJob(id),
        pageTarget, starter, generalSkills, strictFit:strictFit && fileKind==="pdf" && pageTarget>0,
        label,
        fileKind,
        enforceRules: enforceOverride,
        acceptMatches: tailored && acceptAll,
        confirmedSkills: tailored && !acceptAll ? confirmedIds : null,
      });
      await goto(`/resume/${encodeSelectionId(built.selection_id)}`);
    } catch (e) {
      error = String(e);
      status = "";
      void loadSaved();
    } finally {
      busy = false;
    }
  }
</script>

<section class="build">
  <header>
    <h1>New résumé</h1>
  </header>

  <div class="build-grid">
    <form class="form" onsubmit={submit}>
      <fieldset class="starters" disabled={busy}>
        <legend>Choose a starting point</legend>
        {#each starters as item (item.id)}
          <button type="button" aria-pressed={starter===item.id} onclick={()=>{starter=item.id; pageTarget=item.pages;strictFit=false;}}>
            <span class="sheet" aria-hidden="true" style:color={item.outline.style.color}>
              <b></b>
              {#each item.outline.sections.slice(0,3) as section}<i></i><em></em>{/each}
            </span>
            <span><strong>{item.name}</strong><small>{item.outline.sections.slice(0,2).map(x=>x.title).join(" · ") || "Start from scratch"}</small></span>
          </button>
        {/each}
      </fieldset>
      <label>Job description (optional)
        <textarea bind:value={jd} placeholder="Paste a posting to tailor this résumé"></textarea>
      </label>

      {#if reviewing && proposal}
        <fieldset class="review" disabled={busy}>
          <legend>Skills for this job</legend>
          {#if stale}
            <p class="muted">The job description changed. Review skills again before building.</p>
          {:else}
            <p class="muted">
              Checked skills count as asked for by this job. Uncheck wrong matches; add skills the matcher missed.
            </p>
          {/if}

          {#if proposal.matched.length}
            <ul class="checklist">
              {#each proposal.matched as item (item.skill_id)}
                <li>
                  <label class="check">
                    <input type="checkbox" bind:checked={checked[item.skill_id]} />
                    <span class="skill">{item.name}</span>
                    <small class="muted">{hitDetail(item)}</small>
                  </label>
                </li>
              {/each}
            </ul>
          {:else}
            <p class="muted">No library skill matched this job description.</p>
          {/if}

          {#if proposal.unresolved.length}
            <h3>Needs your call</h3>
            <ul class="checklist">
              {#each proposal.unresolved as item (item.skill_id)}
                <li>
                  <label class="check">
                    <input type="checkbox" bind:checked={checked[item.skill_id]} />
                    <span class="skill">{item.name}</span>
                    <small class="muted">“{item.term}” · {item.reason}</small>
                  </label>
                </li>
              {/each}
            </ul>
          {/if}

          {#if added.length}
            <h3>Added by you</h3>
            <ul class="checklist">
              {#each added as skill (skill.id)}
                <li class="added">
                  <span class="skill">{skill.name}</span>
                  <button type="button" class="link" onclick={() => removeAdded(skill.id)}>Remove</button>
                </li>
              {/each}
            </ul>
          {/if}

          {#if addable.length}
            <label>
              <span>Add a skill</span>
              <select onchange={addSkill}>
                <option value="">Choose a library skill…</option>
                {#each addable as skill (skill.id)}
                  <option value={skill.id}>{skill.name}</option>
                {/each}
              </select>
            </label>
          {/if}

          {#if proposal.unmatched_jd_terms.length}
            <p class="muted terms">
              Job terms no skill claims: {proposal.unmatched_jd_terms.join(", ")}
            </p>
          {/if}
          {#if !stale && confirmedIds.length === 0}
            <p class="muted">No skills will be added automatically unless you choose general skills.</p>
          {/if}
          <label class="check"><input type="checkbox" bind:checked={generalSkills}/> Use general skills beyond the confirmed set</label>
        </fieldset>
      {/if}

      <div class="layout-options">
        <label>
          <span>Page target</span>
          <input type="number" min="0" step="1" required bind:value={pageTarget} disabled={busy || loadingDefaults}/>
          <small>0 for unlimited</small>
        </label>
        <label>
          <span>File kind</span>
          <select bind:value={fileKind} disabled={busy || loadingDefaults}>
            {#each fileKinds as kind (kind)}
              <option value={kind}>{FILE_KIND_LABELS[kind]}</option>
            {/each}
          </select>
        </label>
      </div>

      {#if fileKind==="pdf" && pageTarget>0}
        <label class="check"><input type="checkbox" bind:checked={strictFit}/> Require the PDF to fit this page target</label>
      {/if}
      <details>
        <summary>Resume labels (optional)</summary>
        <div class="labels">
          {#if mode === "job"}
            <label><span>Company</span><input bind:value={company} /></label>
            <label><span>Job title</span><input bind:value={title} /></label>
          {/if}
          <label><span>Draft name</span><input bind:value={name} /></label>
        </div>
        {#if hasLibraryRules}
          <label class="rule-toggle">
            <input type="checkbox" bind:checked={enforceRules[mode]} disabled={busy || loadingDefaults} />
            <span>Strict rules: treat validate findings as errors (heading caps apply whenever set; course level and evidence always apply)</span>
          </label>
        {/if}
      </details>

      {#if error}
        <p class="err" role="alert">{error}</p>
      {/if}
      {#if status}
        <p class="status muted" role="status">{status}</p>
      {/if}

      <div class="actions">
        <button class="primary" type="submit" disabled={busy || loadingDefaults}>
          {#if busy}
            Working…
          {:else if mode === "general"}
            Build resume
          {:else if !reviewing}
            Review skills
          {:else if stale}
            Review skills again
          {:else}
            Build with {confirmedIds.length} {confirmedIds.length === 1 ? "skill" : "skills"}
          {/if}
        </button>
        {#if mode === "job"}
          <button type="button" disabled={busy || loadingDefaults} onclick={() => build(true)}>
            Accept all matches and build
          </button>
        {/if}
      </div>
    </form>
    <aside class="saved" aria-labelledby="saved-resumes">
      <h2 id="saved-resumes">Saved resumes</h2>
      {#if loadingSaved}
        <p class="muted" role="status">Loading resumes…</p>
      {:else if savedError}
        <p class="err" role="alert">{savedError}</p>
        <button type="button" onclick={loadSaved}>Try again</button>
      {:else if saved.length === 0}
        <p class="muted">Resumes you build will appear here.</p>
      {:else}
        <ul>
          {#each saved as selection (selection.id)}
            {@const job = jobs.get(selection.job_id)}
            {@const jobLabel = [job?.company, job?.title].filter(Boolean).join(" · ")}
            {@const updated = updatedLabel(selection.updated_at)}
            <li>
              <a href={`/resume/${encodeSelectionId(selection.id)}`}>
                <strong>{resumeTitle(selection, job)}</strong>
                {#if selection.label && jobLabel && selection.label !== jobLabel}
                  <span>{jobLabel}</span>
                {/if}
                {#if updated}
                  <time class="muted" datetime={selection.updated_at}>{updated}</time>
                {/if}
              </a>
            </li>
          {/each}
        </ul>
      {/if}
    </aside>
  </div>
</section>

<style>
  .starters { display:grid;grid-template-columns:repeat(auto-fit,minmax(12rem,1fr));gap:.5rem;border:0;padding:0;margin:0 }
  .starters legend {font-weight:600;margin-bottom:.55rem}
  .starters button {display:flex;align-items:center;text-align:left;gap:.7rem;padding:.65rem;white-space:normal}
  .starters button[aria-pressed="true"] {border-color:var(--accent);box-shadow:inset 0 0 0 1px var(--accent);background:color-mix(in srgb,var(--accent) 6%,var(--panel))}
  .starters small {display:block;color:var(--muted);margin-top:.2rem;font-size:.77rem}
  .sheet {flex:none;background:white;border:1px solid #d8dcd9;box-shadow:0 2px 4px #1222;width:2.55rem;height:3.35rem;padding:.28rem}
  .sheet b,.sheet i,.sheet em {display:block;background:currentColor;height:2px;width:65%}
  .sheet i {margin:.3rem 0 .12rem;width:45%}
  .sheet em {width:100%;height:1px;background:#a9afb5;box-shadow:0 2px #ced4d8}

  header {
    margin-bottom: 1.25rem;
    max-width: 40rem;
  }

  .build-grid {
    display: grid;
    grid-template-columns: minmax(0, 2fr) minmax(0, 1fr);
    align-items: start;
    gap: 1rem;
  }

  .form,
  .saved {
    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: 10px;
    padding: 1rem 1.1rem 1.2rem;
    box-shadow: var(--shadow);
  }

  .form {
    display: flex;
    flex-direction: column;
    gap: 0.85rem;
  }

  .saved ul {
    list-style: none;
    margin: 0.55rem 0 0;
    padding: 0;
  }

  .saved li + li {
    border-top: 1px solid var(--line);
  }

  .saved a {
    display: grid;
    gap: 0.15rem;
    padding: 0.65rem 0;
    overflow-wrap: anywhere;
  }

  .saved time {
    font-size: 0.85rem;
  }

  label {
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
    font-weight: 600;
    font-size: 0.92rem;
  }

  label span {
    color: var(--ink-muted);
    font-weight: 600;
  }

  .layout-options,
  .labels {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 0.75rem;
  }

  summary {
    width: fit-content;
    cursor: pointer;
    color: var(--accent);
  }

  .labels {
    margin-top: 0.6rem;
  }

  .rule-toggle {
    flex-direction: row;
    align-items: center;
    margin-top: 0.75rem;
    font-weight: 500;
  }

  .rule-toggle input {
    width: auto;
    margin: 0;
    accent-color: var(--accent);
  }

  .review {
    display: flex;
    flex-direction: column;
    gap: 0.6rem;
    margin: 0;
    padding: 0.75rem 0.9rem 0.9rem;
    border: 1px solid var(--line);
    border-radius: 8px;
  }

  .review legend {
    padding: 0 0.3rem;
    font-weight: 600;
  }

  .review p,
  .review h3 {
    margin: 0;
  }

  .review h3 {
    font-size: 0.88rem;
    color: var(--ink-muted);
  }

  .checklist {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 0.3rem;
  }

  .check {
    flex-direction: row;
    align-items: baseline;
    flex-wrap: wrap;
    gap: 0.5rem;
    font-weight: 500;
  }

  .check input {
    width: auto;
    margin: 0;
    accent-color: var(--accent);
  }

  .check .skill,
  .added .skill {
    color: inherit;
  }

  .added {
    display: flex;
    align-items: baseline;
    gap: 0.75rem;
  }

  .link {
    padding: 0;
    border: 0;
    background: none;
    color: var(--accent);
    cursor: pointer;
  }

  .review small,
  .terms {
    font-size: 0.85rem;
  }

  .actions {
    display: flex;
    align-items: center;
    gap: 1rem;
    flex-wrap: wrap;
  }

  .status {
    margin: 0;
    font-size: 0.88rem;
  }

  @media (max-width: 700px) {
    .labels,
    .build-grid {
      grid-template-columns: 1fr;
    }
  }
</style>
