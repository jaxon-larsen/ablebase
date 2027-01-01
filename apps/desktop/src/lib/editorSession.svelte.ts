import { tick } from "svelte";
import {
  api,
  ApiError,
  type Assembly,
  type Candidate,
  type Params,
  type Placement,
  type Preview,
  type Receipt,
  type Section,
} from "./api";
import { ask, changes } from "./changes.svelte";
import { Download } from "./download.svelte";
import type { AssemblyDraft } from "./assemblyDraft.svelte";
import { placementTitle } from "./text";

export class EditorSession {
  readonly download = new Download();
  private saved = $state<Preview>();
  get view() {
    return this.draft?.proposal ?? this.saved;
  }
  sectionDirty = $state(false);
  stale = $state(false);
  get pending() {
    return this.draft ? this.sectionDirty || !!this.selection.length : changes.dirty;
  }
  preview = $state<Preview | Assembly>();
  receipts = $state<Receipt[]>([]);
  choices = $state<Section[]>([]);
  suggestions = $state<Section[]>([]);
  proposal = $state<string[]>([]);
  error = $state("");
  notice = $state("");
  name = $state("");
  label = $state("");
  section = $state<Section>();
  item = $state<Placement>();
  kind = $state("");
  parent = $state<string>();
  share = $state<Placement>();
  inline = $state<{ text: string }>();
  mode = $state("");
  candidates = $state<Candidate[]>([]);
  selection = $state<Params[]>([]);
  removals = $state<string[]>([]);
  proposalToken = $state<string>();
  trigger: HTMLElement | null = null;
  mobileView = $state<"outline" | "preview">("outline");

  constructor(
    readonly id: string,
    private hooks: {
      jump: (id: string) => void;
      focusForm: (id?: string) => Promise<void>;
      scrollPanelTop: () => void;
    },
    readonly draft?: AssemblyDraft,
  ) {}

  get revision() {
    return { resume_id: this.id, expected_revision: this.view?.revision };
  }
  get doc() {
    return this.view?.document;
  }
  get target() {
    return this.preview ?? this.view;
  }

  captureTrigger() {
    this.mobileView = "outline";
    this.trigger =
      document.activeElement instanceof HTMLElement
        ? document.activeElement
        : null;
  }

  close(restoreFocus = false) {
    const prev = this.trigger;
    const comparing = this.mode === "review";
    this.mode = "";
    this.mobileView = "outline";
    this.name = "";
    this.item = undefined;
    this.inline = undefined;
    this.share = undefined;
    this.parent = undefined;
    this.section = undefined;
    this.preview = undefined;
    this.proposalToken = undefined;
    this.selection = [];
    this.removals = [];
    this.proposal = [];
    this.download.clear();
    this.notice = "";
    this.sectionDirty = false;
    changes.dirty = !!this.draft;
    this.error = "";
    this.trigger = null;
    if (restoreFocus) {
      void tick().then(() => {
        const target = comparing ? document.getElementById("compare-library") : prev;
        target?.focus({ preventScroll: true });
      });
    }
  }

  async run(action: () => Promise<void>) {
    if (changes.busy) return;
    changes.busy = true;
    this.error = "";
    this.download.clear();
    this.notice = "";
    try {
      await action();
    } catch (e) {
      if (this.draft && e instanceof ApiError && e.code === "conflict")
        this.stale = true;
      this.error = e instanceof Error ? e.message : String(e);
    } finally {
      changes.busy = false;
    }
  }

  async reload() {
    const comparing = this.mode === "review";
    const focusId = this.item?.id ?? this.parent ?? this.section?.id;
    const showStart = [
      "layout",
      "style",
      "actions",
      "picker",
      "resume.refit",
      "resume.refill",
    ].includes(this.mode);
    this.close();
    const params = { resume_id: this.id };
    try {
      const [draft, history] = await Promise.all([
        api("resume.preview", params),
        api("resume.exports", params),
      ]);
      this.saved = draft;
      this.receipts = history.exports;
      if (comparing) this.mode = "review";
      if (showStart) window.scrollTo(0, 0);
      else if (focusId) requestAnimationFrame(() => this.hooks.jump(focusId));
    } catch (e) {
      this.saved = undefined;
      this.error = "Could not load the saved résumé. " + String(e);
    }
  }

  edit(op: Params, dry = false) {
    return this.run(async () => {
      if (this.draft) {
        const result = await this.draft.preview([op]);
        this.draft.accept([op], result);
        this.close();
        return;
      }
      const result = await api("resume.edit", {
        ...this.revision,
        edits: [op],
        dry_run: dry,
      });
      if (dry) {
        this.preview = result as Preview;
        this.notice = "";
      } else await this.reload();
    });
  }

  mutate(
    command: "resume.undo" | "resume.redo" | "resume.acknowledge",
    extra: Params = {},
  ) {
    return this.run(async () => {
      if (this.draft) {
        await this.draft.move(command === "resume.redo");
        return;
      }
      await api(command, { ...this.revision, ...extra });
      await this.reload();
    });
  }

  applySelection() {
    if (!this.selection.length) {
      this.close(true);
      return Promise.resolve();
    }
    return this.run(async () => {
      if (this.draft) {
        if (this.preview && "basis_id" in this.preview) {
          this.draft.accept(this.selection, this.preview);
          this.close(true);
        } else this.preview = await this.draft.preview(this.selection);
        return;
      }
      try {
        const result = await api("resume.edit", {
          ...this.revision,
          edits: this.selection,
          dry_run: !this.preview,
          ...(this.preview?.preview_id
            ? { preview_id: this.preview.preview_id }
            : {}),
        });
        if (this.preview) await this.reload();
        else this.preview = result as Preview;
      } catch (e) {
        if (e instanceof ApiError && e.code === "conflict") {
          this.preview = undefined;
          this.error =
            "Library content changed since this preview. Preview again to confirm the updated text.";
          return;
        }
        throw e;
      }
    });
  }

  applyProposal() {
    if (!this.preview || !this.proposalToken) return;
    const command = this.mode as "resume.refill" | "resume.refit";
    return this.run(async () => {
      try {
        await api(command, {
          ...this.revision,
          apply: true,
          preview_id: this.proposalToken,
        });
        await this.reload();
      } catch (e) {
        if (e instanceof ApiError && e.code === "conflict") {
          this.preview = undefined;
          this.proposalToken = undefined;
          this.proposal = [];
          this.error =
            "The résumé or Library changed. Refresh suggestions before applying.";
          return;
        }
        throw e;
      }
    });
  }

  author(type: string, s?: Section, p?: Placement, parentId?: string) {
    this.captureTrigger();
    this.section = s;
    this.kind = type;
    this.item = p;
    this.parent = parentId;
    this.mode = "item";
    void this.hooks.focusForm(p?.id ?? parentId ?? s?.id);
  }

  editProfile() {
    if (!this.doc) return;
    this.author("profile", undefined, {
      id: "profile",
      kind: "profile",
      fields: this.doc.profile,
      links: this.doc.profile_links,
      children: [],
      source_id: null,
      hidden: false,
    });
  }

  editSection(s: Section) {
    this.captureTrigger();
    this.section = $state.snapshot(s);
    this.mode = "section";
    void this.hooks.focusForm(s.id);
  }

  showShare(p: Placement) {
    this.captureTrigger();
    this.item = p;
    this.share = p;
    this.mode = "shared";
    this.hooks.jump(p.id);
  }

  async leaveForm(action: () => void | Promise<void>) {
    if (!this.mode) {
      return action();
    }
    if (this.pending && !(await ask("Discard unsaved changes?"))) return;
    this.close();
    await tick();
    return action();
  }

  async cancel(restoreFocus = true) {
    if (this.pending && !(await ask("Discard unsaved changes?"))) return;
    this.close(restoreFocus);
  }

  pick(s?: Section, p?: Placement) {
    this.captureTrigger();
    return this.run(async () => {
      const result = this.draft?.proposal ?? await api("resume.evidence", {
        resume_id: this.id,
        section_id: s?.id,
      });
      this.candidates = result.candidates;
      this.selection = [];
      this.removals = [];
      this.section = s;
      this.item = p;
      this.suggestions = s
        ? []
        : this.draft?.proposal.suggestions ?? this.choices
            .filter((t) => t.sources.length)
            .map((t) => ({ ...t, id: crypto.randomUUID() }));
      this.mode = "picker";
    });
  }

  async fit(command: "resume.refit" | "resume.refill") {
    const refresh = this.mode === command;
    if (!refresh) this.captureTrigger();
    await this.run(async () => {
      if (refresh) {
        await this.reload();
        if (!this.view) return;
      }
      const result = await api(command, this.revision);
      this.preview = result;
      this.proposalToken = result.preview_id;
      const names = (v: Preview) =>
        new Map(
          v.document.sections.flatMap((s) =>
            s.placements
              .flatMap((p) => [p, ...p.children])
              .map(
                (p) => [p.id, s.title + " · " + placementTitle(p)] as const,
              ),
          ),
        );
      const original = names(this.view!),
        next = names(result);
      this.proposal = [
        ...result.added.map((id) => "Add " + next.get(id)),
        ...result.removed.map((id) => "Remove " + original.get(id)),
        ...result.fit_warnings,
      ];
      this.mode = command;
    });
  }

  compare(check_links = false) {
    this.captureTrigger();
    return this.run(async () => {
      const review = await api("resume.review", {
        resume_id: this.id,
        check_links,
      });
      if (!this.view || review.revision !== this.view.revision)
        throw Error("Draft changed. Reload before comparing.");
      Object.assign(this.view, review);
      this.mode = "review";
      if (check_links)
        this.notice = review.warnings.some(
          (i) => i.code === "link_check_failed",
        )
          ? "Review the unavailable links."
          : "No link failures found.";
    });
  }

  tool(next: string) {
    if (changes.busy) return;
    this.captureTrigger();
    this.download.clear();
    this.label = this.view?.label ?? "";
    this.mode = next;
    if (window.innerWidth > 780) window.scrollTo(0, 0);
    void tick().then(() => this.hooks.scrollPanelTop());
  }

  async removeSection(s: Section) {
    const action = { op: "remove_section", section_id: s.id };
    if (!s.placements.length) return this.edit(action);
    this.captureTrigger();
    await this.run(async () => {
      if (!this.draft) this.preview = (await api("resume.edit", {
        ...this.revision,
        dry_run: true,
        edits: [action],
      })) as Preview;
      this.mode = "remove";
      this.section = s;
    });
  }

  saveSection() {
    if (!this.section) return;
    const {
      id: section_id,
      title,
      hidden,
      manual_only,
      sources,
      tags,
      exclude_tags,
      order,
      max_entries,
      max_bullets,
      per_entry,
      max_skills_per_heading,
      linked_only,
      skill_target,
      min_course_number,
    } = this.section;
    return this.edit({
      op: "update_section",
      section_id,
      title,
      hidden,
      manual_only,
      sources,
      tags,
      exclude_tags,
      order,
      max_entries,
      max_bullets,
      per_entry,
      max_skills_per_heading,
      linked_only,
      skill_target,
      min_course_number,
    });
  }
}
