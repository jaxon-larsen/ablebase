import { getVersion } from "@tauri-apps/api/app";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { relaunch } from "@tauri-apps/plugin-process";
import { check, type Update } from "@tauri-apps/plugin-updater";

export type UpdateStatus =
  | "idle"
  | "checking"
  | "available"
  | "up-to-date"
  | "downloading"
  | "installing"
  | "error";

export type CliUpdateOutcome = {
  cli_path: string;
  previous_version: string;
  updated_version: string;
  updated: boolean;
  skipped_reason?: string | null;
};

class UpdaterStore {
  appVersion = $state("");
  configured = $state<boolean | null>(null);
  status = $state<UpdateStatus>("idle");
  availableVersion = $state<string | null>(null);
  releaseNotes = $state("");
  downloadedBytes = $state(0);
  contentLength = $state<number | null>(null);
  cliNotice = $state("");
  error = $state("");
  dismissed = $state(false);
}

export const updaterState = new UpdaterStore();

let pendingUpdate: Update | null = null;
let initialized = false;

async function replacePendingUpdate(next: Update | null) {
  if (pendingUpdate && pendingUpdate !== next) {
    try {
      await pendingUpdate.close();
    } catch {
      // Best-effort resource cleanup.
    }
  }
  pendingUpdate = next;
}

export async function loadUpdaterMeta(): Promise<boolean> {
  if (!isTauri()) {
    updaterState.configured = false;
    return false;
  }
  try {
    const [version, configured] = await Promise.all([
      getVersion(),
      invoke<boolean>("updater_configured"),
    ]);
    updaterState.appVersion = version;
    updaterState.configured = configured;
    return configured;
  } catch {
    updaterState.configured = false;
    return false;
  }
}

export async function initUpdateCheck() {
  if (initialized || !isTauri()) return;
  initialized = true;
  const configured = await loadUpdaterMeta();
  if (!configured || import.meta.env.DEV) return;
  await checkForUpdates({ silent: true });
}

export async function checkForUpdates(options: { silent?: boolean } = {}) {
  const silent = options.silent ?? false;
  if (!isTauri()) {
    if (!silent) {
      updaterState.status = "error";
      updaterState.error = "Update checks only work inside the Ablebase desktop window.";
    }
    return;
  }
  if (updaterState.status === "checking" || updaterState.status === "downloading" || updaterState.status === "installing") {
    return;
  }

  const configured = updaterState.configured ?? (await loadUpdaterMeta());
  if (!configured) {
    if (!silent) {
      updaterState.status = "error";
      updaterState.error = "Updater signing key is not configured in this build.";
    }
    return;
  }

  updaterState.status = "checking";
  updaterState.error = "";
  updaterState.cliNotice = "";

  try {
    const found = await check();
    await replacePendingUpdate(found);
    if (found) {
      updaterState.availableVersion = found.version;
      updaterState.releaseNotes = found.body ?? "";
      updaterState.status = "available";
      updaterState.dismissed = false;
    } else {
      updaterState.availableVersion = null;
      updaterState.releaseNotes = "";
      updaterState.status = "up-to-date";
    }
  } catch (e) {
    if (silent) {
      updaterState.status = updaterState.availableVersion ? "available" : "idle";
      console.warn("ablebase: background update check failed:", e);
    } else {
      updaterState.status = "error";
      updaterState.error = String(e);
    }
  }
}

export async function installAndRestart() {
  if (!pendingUpdate || updaterState.status === "downloading" || updaterState.status === "installing") {
    return;
  }

  const update = pendingUpdate;
  updaterState.status = "downloading";
  updaterState.downloadedBytes = 0;
  updaterState.contentLength = null;
  updaterState.error = "";
  updaterState.cliNotice = "";

  try {
    await update.download((event) => {
      if (event.event === "Started") {
        updaterState.contentLength = event.data.contentLength ?? null;
      } else if (event.event === "Progress") {
        updaterState.downloadedBytes += event.data.chunkLength;
      }
    });

    updaterState.status = "installing";
    await invoke("retain_installed_reader");
    try {
      const cli = await invoke<CliUpdateOutcome | null>("sync_installed_cli", {
        targetVersion: update.version,
      });
      if (cli?.updated) {
        updaterState.cliNotice = `Updated CLI at ${cli.cli_path} to ${cli.updated_version}.`;
      } else if (cli?.skipped_reason && cli.skipped_reason !== "already up to date") {
        updaterState.cliNotice = `CLI at ${cli.cli_path} was skipped: ${cli.skipped_reason}`;
      }
    } catch (e) {
      updaterState.cliNotice = `CLI update skipped: ${String(e)}`;
    }

    await update.install();
    await relaunch();
  } catch (e) {
    updaterState.status = "error";
    updaterState.error = String(e);
  }
}

export function dismissUpdateBanner() {
  updaterState.dismissed = true;
}
