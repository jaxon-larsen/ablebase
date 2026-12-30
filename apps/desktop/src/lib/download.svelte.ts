import { save } from "@tauri-apps/plugin-dialog";
import {
  api,
  ApiError,
  openWordExport,
  type Receipt,
  type Summary,
} from "./api";
import { changes } from "./changes.svelte";

export type Format = "pdf" | "docx";

function fileName(label: string, format: Format) {
  // A résumé label can contain slashes, reserved device names or path segments.
  const base = Array.from(label.replace(/[<>:"/\\|?*\p{Cc}]/gu, " ").trim())
    .slice(0, 120)
    .join("")
    .replace(/[. ]+$/, "");
  return (
    (!base || /^(con|prn|aux|nul|com\d|lpt\d)(\.|$)/i.test(base)
      ? "resume"
      : base) +
    "." +
    format
  );
}

export class Download {
  receipt = $state<Receipt>();
  error = $state("");
  pending = $state(false);

  clear() {
    this.receipt = undefined;
    this.error = "";
  }

  async save(draft: Summary, format: Format) {
    if (changes.busy || changes.dirty) return;
    changes.busy = true;
    this.clear();
    try {
      // Skip the file dialog for a protected draft that already exceeds its target.
      // The export command independently checks the saved version before writing.
      if (format === "pdf") {
        const { document, revision } = await api("resume.get", {
          resume_id: draft.resume_id,
        });
        if (revision !== draft.revision) {
          this.error =
            "This résumé changed since it was loaded. Reload before downloading.";
          return;
        }
        if (document.strict_fit) {
          const { page_count, revision: reviewedRevision } = await api(
            "resume.review",
            { resume_id: draft.resume_id },
          );
          if (reviewedRevision !== draft.revision) {
            this.error =
              "This résumé changed since it was loaded. Reload before downloading.";
            return;
          }
          if (page_count > document.page_target) return "overflow";
        }
      }
      const path = await save({
        defaultPath: fileName(draft.label, format),
        filters: [
          { name: format === "pdf" ? "PDF" : "Word", extensions: [format] },
        ],
      });
      if (!path) return;
      this.pending = true;
      const {
        resume_id,
        revision,
        receipt_id,
        sha256,
        path: savedPath,
      } = await api("resume.export", {
        resume_id: draft.resume_id,
        expected_revision: draft.revision,
        format,
        path,
      });
      this.receipt = {
        resume_id,
        revision,
        receipt_id,
        sha256,
        format,
        path: savedPath,
      };
      return this.receipt;
    } catch (e) {
      if (
        format === "pdf" &&
        e instanceof ApiError &&
        e.code === "page_overflow"
      )
        return "overflow";
      this.error = e instanceof Error ? e.message : String(e);
    } finally {
      this.pending = false;
      changes.busy = false;
    }
  }

  async openWord() {
    if (!this.receipt || changes.busy) return;
    this.error = "";
    changes.busy = true;
    try {
      await openWordExport(this.receipt.receipt_id);
    } catch (e) {
      this.error = String(e);
    } finally {
      changes.busy = false;
    }
  }
}
