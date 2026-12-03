#!/usr/bin/env node
// Copy the ONNX Runtime shared library into src-tauri/resources/ so `bundle.resources`
// ships it with the desktop installers. Runs as part of `beforeBuildCommand`.
//
// Lookup order (first hit wins):
//   1. $ORT_DYLIB_PATH
//   2. <repo>/target/release/<lib> (copied there by crates/ablebase-core/build.rs)
//   3. <cache>/ablebase/onnxruntime/<version>/<lib> (newest version first), where <cache> is
//      %LOCALAPPDATA%, else $XDG_CACHE_HOME, else $HOME/.cache (same as embed.rs / build.rs)
//
// Missing ORT is not fatal: the app falls back to lexical-only ranking / ORT_DYLIB_PATH.

import { copyFileSync, existsSync, mkdirSync, readdirSync, rmSync, statSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const desktopDir = resolve(here, "..");
const repoRoot = resolve(desktopDir, "..", "..");
const outDir = join(desktopDir, "src-tauri", "resources");

const libNames =
  process.platform === "win32"
    ? ["onnxruntime.dll"]
    : process.platform === "darwin"
      ? ["libonnxruntime.dylib"]
      : ["libonnxruntime.so"];

function isFile(p) {
  try {
    return statSync(p).isFile();
  } catch {
    return false;
  }
}

function cacheRoot() {
  const base =
    process.env.LOCALAPPDATA ||
    process.env.XDG_CACHE_HOME ||
    (process.env.HOME ? join(process.env.HOME, ".cache") : null);
  return base ? join(base, "ablebase", "onnxruntime") : null;
}

function findOrt() {
  const explicit = process.env.ORT_DYLIB_PATH;
  if (explicit && isFile(explicit)) return explicit;

  for (const name of libNames) {
    const built = join(repoRoot, "target", "release", name);
    if (isFile(built)) return built;
  }

  const root = cacheRoot();
  if (root && existsSync(root)) {
    const versions = readdirSync(root, { withFileTypes: true })
      .filter((d) => d.isDirectory() && d.name !== "extract")
      .map((d) => d.name)
      .sort()
      .reverse();
    for (const v of versions) {
      for (const name of libNames) {
        const p = join(root, v, name);
        if (isFile(p)) return p;
      }
    }
  }
  return null;
}

mkdirSync(outDir, { recursive: true });

// Drop stale ORT copies so a previous platform / version never ships by accident.
for (const f of readdirSync(outDir)) {
  if (/onnxruntime/i.test(f)) rmSync(join(outDir, f), { force: true });
}

const src = findOrt();
if (!src) {
  console.warn(
    "stage-ort: ONNX Runtime shared library not found; the desktop bundle will not include it " +
      "(run `cargo build --release -p ablebase-core` first, or set ORT_DYLIB_PATH).",
  );
} else {
  const name = src.split(/[\\/]/).pop();
  copyFileSync(src, join(outDir, name));
  console.log(`stage-ort: bundled ${src} -> src-tauri/resources/${name}`);
}
