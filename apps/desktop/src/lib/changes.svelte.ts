import { beforeNavigate, goto } from "$app/navigation";
import { onDestroy } from "svelte";

export const changes = $state({ dirty: false, busy: false, prompt: "", confirmLabel: "" });
let resolveChoice: ((accepted: boolean) => void) | undefined;

// The desktop dialog plugin can supply an asynchronous window.confirm.
// Use one explicit decision for navigation and destructive operations.
export function ask(message: string, confirmLabel = ""): Promise<boolean> {
  if (resolveChoice) return Promise.resolve(false);
  changes.confirmLabel = confirmLabel;
  changes.prompt = message;
  return new Promise((resolve) => {
    resolveChoice = resolve;
  });
}
export function decide(accepted: boolean) {
  const respond = resolveChoice;
  resolveChoice = undefined;
  changes.prompt = "";
  respond?.(accepted);
}
export async function canLeave() {
  return (
    !changes.busy && (!changes.dirty || (await ask("Discard unsaved changes?")))
  );
}
export function guard() {
  beforeNavigate(({ cancel, willUnload, to }) => {
    if (willUnload || (!changes.busy && !changes.dirty && !changes.prompt))
      return;
    // Cancel synchronously. Only resume this destination after confirmation.
    cancel();
    if (!to || changes.busy || changes.prompt) return;
    void canLeave().then((leave) => {
      if (!leave) return;
      changes.dirty = false;
      void goto(to.url);
    });
  });
  const before = (e: BeforeUnloadEvent) => {
    if (changes.dirty || changes.busy) {
      e.preventDefault();
      e.returnValue = true;
    }
  };
  window.addEventListener("beforeunload", before);
  onDestroy(() => window.removeEventListener("beforeunload", before));
}
