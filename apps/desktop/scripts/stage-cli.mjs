#!/usr/bin/env node
// Stage a release CLI binary and the matching ONNX Runtime library.
import assert from "node:assert/strict";
import { chmodSync, copyFileSync, existsSync, mkdirSync, rmSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { existingRuntime, hostPlatform } from "./ort-runtime.mjs";

export function stageCli({ dest, bin, lib, commit } = {}) {
  const mapped = hostPlatform();
  const binName = process.platform === "win32" ? "ablebase.exe" : "ablebase";
  mkdirSync(dest, { recursive: true });
  const stagedBin = join(dest, binName);
  const stagedLib = join(dest, mapped.lib);
  copyFileSync(bin, stagedBin);
  copyFileSync(lib, stagedLib);
  if (process.platform !== "win32") chmodSync(stagedBin, 0o755);
  if (commit) writeFileSync(join(dest, "COMMIT"), commit + "\n");
  return { bin: stagedBin, lib: stagedLib };
}

if (resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const dest = process.env.CLI_STAGE;
  assert.ok(dest, "CLI_STAGE is required");
  rmSync(dest, { recursive: true, force: true });
  const bin = process.env.CLI_BIN;
  const lib = process.env.CLI_LIB || existingRuntime();
  assert.ok(bin && existsSync(bin), "CLI binary missing");
  assert.ok(lib && existsSync(lib), "ONNX Runtime library missing");
  const staged = stageCli({
    dest,
    bin,
    lib,
    commit: process.env.CLI_COMMIT,
  });
  console.log(JSON.stringify(staged));
}
