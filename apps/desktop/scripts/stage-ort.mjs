#!/usr/bin/env node
// Copy the ONNX Runtime shared library into src-tauri/resources/ so `bundle.resources`
// ships it with the desktop installers. Runs as part of `beforeBuildCommand`.
//
// Lookup order (first hit wins):
//   1. $ORT_DYLIB_PATH
//   2. Pinned version cache populated by fetch-ort.mjs or ablebase-core/build.rs
//   3. On Windows, the same pinned library in the legacy ablebase cache
//
// Missing ORT is not fatal locally: the app falls back to lexical-only ranking / ORT_DYLIB_PATH.
// Release jobs set ABLEBASE_REQUIRE_ORT=1.

import { copyFileSync, mkdirSync, readdirSync, rmSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { existingRuntime, hostPlatform, spec } from "./ort-runtime.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const desktopDir = resolve(here, "..");
const outDir = join(desktopDir, "src-tauri", "resources");
const mapped = hostPlatform();

mkdirSync(outDir, { recursive: true });

for (const f of readdirSync(outDir)) {
  if (/onnxruntime/i.test(f)) rmSync(join(outDir, f), { force: true });
}

const src = existingRuntime();
if (!src) {
  const message =
    "stage-ort: ONNX Runtime " + spec.version + " shared library not found " +
    "(run `node scripts/fetch-ort.mjs` first, or set ORT_DYLIB_PATH).";
  if (process.env.ABLEBASE_REQUIRE_ORT && process.env.ABLEBASE_REQUIRE_ORT !== "0") {
    throw new Error(message);
  }
  console.warn(message + " The desktop bundle will not include it.");
} else {
  copyFileSync(src, join(outDir, mapped.lib));
  console.log(`stage-ort: bundled ${src} -> src-tauri/resources/${mapped.lib}`);
}
