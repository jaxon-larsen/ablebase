import { api, type Assembly, type Params } from "./api";

// Keep replayable operations, not a copy of every rendered PDF. One picker
// confirmation (including any new sections and parents) is one undo step.
export class AssemblyDraft {
  proposal = $state.raw<Assembly>()!;
  private steps = $state.raw<Params[][]>([]);
  private cursor = $state(0);

  constructor(
    readonly origin: Params,
    readonly initial: Params[],
    proposal: Assembly,
  ) {
    this.proposal = proposal;
  }

  get edits() {
    return this.initial.concat(this.steps.slice(0, this.cursor).flat());
  }
  get canUndo() {
    return this.cursor > 0;
  }
  get canRedo() {
    return this.cursor < this.steps.length;
  }
  get empty() {
    return !this.proposal.document.sections.some((s) =>
      !s.hidden && s.placements.some((p) =>
        !p.hidden && (p.kind !== "skill_group" || p.children.length),
      ),
    );
  }
  get blocked() {
    return (this.origin.mode === "automatic" && this.empty) ||
      (!!this.origin.strict_fit && this.proposal.overflow_pages > 0);
  }
  get notes() {
    return this.proposal.report.warnings.filter((m) => !m.startsWith("PDF exceeds the "));
  }

  private request(edits: Params[]) {
    return { ...this.origin, edits, basis_id: this.proposal.basis_id };
  }
  private async render(edits: Params[]) {
    const result = await api("resume.assemble", this.request(edits));
    if (!("preview_id" in result)) throw Error("Could not preview these changes.");
    return result;
  }
  preview(items: Params[]) {
    return this.render([...this.edits, ...items]);
  }
  accept(items: Params[], result: Assembly) {
    this.steps = [...this.steps.slice(0, this.cursor), items];
    this.cursor++;
    this.proposal = result;
  }
  async move(redo: boolean) {
    if (redo ? !this.canRedo : !this.canUndo) return;
    const next = this.cursor + (redo ? 1 : -1);
    this.proposal = await this.render(this.initial.concat(this.steps.slice(0, next).flat()));
    this.cursor = next;
  }
  async save() {
    const saved = await api("resume.assemble", {
      ...this.request(this.edits),
      confirm: true,
      preview_id: this.proposal.preview_id,
    });
    if ("preview_id" in saved) throw Error("This proposal needs another review.");
    return saved.resume_id;
  }
}
