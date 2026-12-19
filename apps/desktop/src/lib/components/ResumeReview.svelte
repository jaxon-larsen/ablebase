<script lang="ts">
  import { onMount } from "svelte";
  import {
    api,
    matchJob,
    type Job,
    type LinkCheckReport,
    type MatchProposal,
    type OmittedSkill,
    type PrintedEvidence,
    type ResumeSelection,
    type ReviewGet,
    type ValidateResult,
  } from "$lib/api";

  let {
    selectionId,
    onClose,
  }: {
    selectionId: string;
    onClose: () => void;
  } = $props();

  let dialog: HTMLDialogElement;
  let loading = $state(true);
  let checkingLinks = $state(false);
  let error = $state("");
  let selection = $state<ResumeSelection | null>(null);
  let printed = $state<PrintedEvidence | null>(null);
  let omittedSkills = $state<OmittedSkill[]>([]);
  let job = $state<Job | null>(null);
  let validation = $state<ValidateResult | null>(null);
  let proposal = $state<MatchProposal | null>(null);
  let linkReport = $state<LinkCheckReport | null>(null);
  let linkError = $state("");

  const includedSkillSet = $derived(new Set(printed?.skills ?? []));
  const confirmedIds = $derived(
    selection?.confirmed_skills ?? selection?.score_snapshot?.required_skills ?? [],
  );
  const skillNames = $derived.by(() => {
    const names: Record<string, string> = {};
    for (const item of [...(proposal?.matched ?? []), ...(proposal?.unresolved ?? [])]) {
      names[item.skill_id] = item.name;
    }
    for (const skill of omittedSkills) names[skill.id] = skill.name;
    return names;
  });
  const coveredConfirmed = $derived(confirmedIds.filter((id) => includedSkillSet.has(id)));
  const confirmedMissing = $derived(confirmedIds.filter((id) => !includedSkillSet.has(id)));
  // Hide omitted skills that have since been added back to the resume (e.g. via Choose evidence).
  const visibleOmitted = $derived(omittedSkills.filter((s) => !includedSkillSet.has(s.id)));
  const headingEntries = $derived(
    Object.entries(validation?.skill_heading_counts ?? {}),
  );

  onMount(() => {
    dialog.showModal();
    void load();
  });

  async function load() {
    loading = true;
    error = "";
    try {
      const [review, val] = await Promise.all([
        api<ReviewGet>("review.get", { id: selectionId }),
        api<ValidateResult>("validate", { selection_id: selectionId }),
      ]);
      selection = review.selection;
      printed = review.printed;
      omittedSkills = review.report?.omitted_required_skills ?? [];
      validation = val;
      const loadedJob = await api<Job>("job.get", { id: review.selection.job_id });
      job = loadedJob;
      if (loadedJob.mode === "job") {
        proposal = await matchJob(review.selection.job_id);
      } else {
        proposal = null;
      }
    } catch (e) {
      error = String(e);
    } finally {
      loading = false;
    }
  }

  async function checkLinks() {
    if (checkingLinks) return;
    checkingLinks = true;
    linkError = "";
    try {
      linkReport = await api<LinkCheckReport>("links.check", { selection_id: selectionId });
    } catch (e) {
      linkError = String(e);
    } finally {
      checkingLinks = false;
    }
  }
</script>

<dialog bind:this={dialog} aria-labelledby="review-heading" onclose={onClose}>
  <header>
    <h2 id="review-heading">Resume check &amp; coverage</h2>
    <button type="button" onclick={() => dialog.close()}>Close</button>
  </header>

  {#if loading}
    <p class="muted" role="status">Checking resume…</p>
  {:else if error}
    <p class="err" role="alert">{error}</p>
  {:else}
    <div class="sections">
      {#if validation}
        <section>
          <h3>Rules</h3>
          {#if validation.errors.length === 0 && validation.warnings.length === 0}
            <p class="muted">No rule issues found.</p>
          {/if}
          {#if validation.errors.length}
            <div class="warn" role="alert">
              <strong>Errors</strong>
              <ul>
                {#each validation.errors as issue (`e:${issue.code}:${issue.target ?? ""}:${issue.message}`)}
                  <li>{issue.message}</li>
                {/each}
              </ul>
            </div>
          {/if}
          {#if validation.warnings.length}
            <div class="warn">
              <strong>Warnings</strong>
              <ul>
                {#each validation.warnings as issue (`w:${issue.code}:${issue.target ?? ""}:${issue.message}`)}
                  <li>{issue.message}</li>
                {/each}
              </ul>
            </div>
          {/if}
          {#if headingEntries.length}
            <p class="muted">
              Skills by heading: {headingEntries.map(([h, n]) => `${h}: ${n}`).join(" · ")}
            </p>
          {/if}
        </section>
      {/if}

      {#if job?.mode === "job" && proposal}
        <section>
          <h3>Job coverage</h3>
          {#if selection?.score_snapshot?.fit_summary}
            <p class="muted">{selection.score_snapshot.fit_summary}</p>
          {/if}
          <p>
            <strong>On this draft:</strong>
            {coveredConfirmed.length} of {confirmedIds.length} confirmed
            {#if coveredConfirmed.length}
              ({coveredConfirmed.map((id) => skillNames[id] ?? id).join(", ")})
            {/if}
          </p>
          {#if visibleOmitted.length}
            <p class="warn">
              <strong>Omitted required skills:</strong>
              {visibleOmitted.map((s) => `${s.name} (${s.reason})`).join(", ")}
            </p>
          {:else if confirmedMissing.length}
            <p class="muted">
              Confirmed but not on page: {confirmedMissing.map((id) => skillNames[id] ?? id).join(", ")}
            </p>
          {/if}
          {#if proposal.unmatched_jd_terms.length}
            <p class="muted">
              Job terms not in your library: {proposal.unmatched_jd_terms.join(", ")}
            </p>
          {/if}
        </section>
      {/if}

      <section>
        <div class="row">
          <h3>Web links</h3>
          <button type="button" disabled={checkingLinks} onclick={checkLinks}>
            {checkingLinks ? "Checking…" : "Check web links"}
          </button>
        </div>
        {#if linkError}
          <p class="err" role="alert">{linkError}</p>
        {:else if linkReport}
          <p class="muted">
            Checked {linkReport.checked} {linkReport.checked === 1 ? "link" : "links"}:
            {linkReport.broken} broken, {linkReport.inconclusive} inconclusive.
          </p>
          {#if linkReport.items.some((item) => item.status !== "reachable")}
            <ul>
              {#each linkReport.items.filter((item) => item.status !== "reachable") as item (`${item.target}:${item.field}:${item.url}`)}
                <li>
                  <strong>{item.status}</strong> — {item.url}
                  <span class="muted">
                    ({item.http_status ? `HTTP ${item.http_status}` : (item.detail ?? item.target)})
                  </span>
                </li>
              {/each}
            </ul>
          {/if}
        {:else}
          <p class="muted">Test profile, project, and publication URLs when you are ready.</p>
        {/if}
      </section>
    </div>
  {/if}
</dialog>

<style>
  dialog {
    width: min(42rem, calc(100vw - 2rem));
    max-height: calc(100vh - 2rem);
    padding: 1rem 1.2rem;
    border: 1px solid var(--line);
    border-radius: 10px;
    background: var(--panel);
    color: var(--ink);
  }

  dialog::backdrop {
    background: rgb(28 36 33 / 45%);
  }

  header,
  .row {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 0.75rem;
  }

  header {
    margin-bottom: 0.9rem;
  }

  .sections {
    display: grid;
    gap: 1rem;
  }

  section {
    display: grid;
    gap: 0.45rem;
    padding-top: 0.75rem;
    border-top: 1px solid var(--line);
  }

  h2,
  h3,
  p {
    margin: 0;
  }

  ul {
    margin: 0.25rem 0 0;
    padding-left: 1.2rem;
  }
</style>
