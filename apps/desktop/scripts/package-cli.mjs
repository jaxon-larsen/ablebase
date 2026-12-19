#!/usr/bin/env node
// Build a flat public CLI archive and checksum. COMMIT stays out of the archive.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { copyFileSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

export function packageCli({ bin, lib, archive }) {
  assert.ok(bin && lib && archive, "bin, lib, and archive are required");
  const stage = mkdtempSync(join(tmpdir(), "ablebase-cli-pack-"));
  try {
    copyFileSync(bin, join(stage, basename(bin)));
    copyFileSync(lib, join(stage, basename(lib)));
    rmSync(archive, { force: true });
    if (archive.endsWith(".zip")) {
      if (process.platform === "win32") {
        execFileSync("powershell.exe", [
          "-NoProfile",
          "-NonInteractive",
          "-Command",
          `Compress-Archive -Path '${stage.replace(/'/g, "''")}\\*' -DestinationPath '${resolve(archive).replace(/'/g, "''")}'`,
        ], { stdio: "inherit" });
      } else {
        execFileSync("zip", ["-j", resolve(archive), join(stage, basename(bin)), join(stage, basename(lib))], {
          stdio: "inherit",
        });
      }
    } else {
      execFileSync("tar", ["-C", stage, "-czf", resolve(archive), "."], { stdio: "inherit" });
    }
    const digest = createHash("sha256").update(readFileSync(archive)).digest("hex");
    writeFileSync(archive + ".sha256", digest + "  " + basename(archive) + "\n");
    return { archive, digest };
  } finally {
    rmSync(stage, { recursive: true, force: true });
  }
}

if (resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const result = packageCli({
    bin: process.env.CLI_BIN,
    lib: process.env.CLI_LIB,
    archive: process.env.CLI_ARCHIVE,
  });
  console.log(JSON.stringify(result));
}
