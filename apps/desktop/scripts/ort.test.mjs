import assert from "node:assert/strict";
import { test } from "node:test";
import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { tmpdir } from "node:os";
import { assertNativeArch, cacheDir, existingRuntime, hostPlatform, spec } from "./ort-runtime.mjs";
import { fetchOrt } from "./fetch-ort.mjs";
import { readFileSync } from "node:fs";
import { dirname } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..", "..");

function writePe(path) {
  const buf = Buffer.alloc(2048);
  buf[0] = 0x4d;
  buf[1] = 0x5a;
  buf.writeUInt32LE(0x80, 0x3c);
  buf.writeUInt16LE(0x8664, 0x84);
  writeFileSync(path, buf);
}

test("shared runtime spec matches the core build script pin", () => {
  const build = readFileSync(join(root, "crates", "ablebase-core", "build.rs"), "utf8");
  assert.equal(spec.version, "1.24.4");
  assert.match(build, /ort-runtime\.json/);
  assert.equal(hostPlatform("win32", "x64").lib, "onnxruntime.dll");
  assert.equal(hostPlatform("linux", "x64").rid, "linux-x64");
  assert.equal(hostPlatform("darwin", "arm64").rid, "osx-arm64");
  assert.match(cacheDir("win32"), /1\.24\.4$/);
});

test("architecture checks accept a matching PE library", () => {
  const path = join(tmpdir(), "ort-arch-" + Math.random().toString(16).slice(2) + ".dll");
  writePe(path);
  assertNativeArch(path, { os: "windows", arch: "x86_64" });
  assert.throws(() => assertNativeArch(path, { os: "windows", arch: "aarch64" }), /architecture mismatch/);
});

test("Windows staging reuses the pinned library from the legacy cache", () => {
  const previous = {
    LOCALAPPDATA: process.env.LOCALAPPDATA,
    ORT_DYLIB_PATH: process.env.ORT_DYLIB_PATH,
  };
  const base = join(tmpdir(), "ort-legacy-" + Math.random().toString(16).slice(2));
  process.env.LOCALAPPDATA = base;
  delete process.env.ORT_DYLIB_PATH;
  try {
    if (process.platform !== "win32") return;
    const dir = join(base, "ablebase", "onnxruntime", spec.version);
    mkdirSync(dir, { recursive: true });
    const lib = join(dir, "onnxruntime.dll");
    writePe(lib);
    assert.equal(existingRuntime("win32", "x64"), lib);
  } finally {
    if (previous.LOCALAPPDATA === undefined) delete process.env.LOCALAPPDATA;
    else process.env.LOCALAPPDATA = previous.LOCALAPPDATA;
    if (previous.ORT_DYLIB_PATH === undefined) delete process.env.ORT_DYLIB_PATH;
    else process.env.ORT_DYLIB_PATH = previous.ORT_DYLIB_PATH;
  }
});

test("fetch-ort reuses a verified cached library", async () => {
  const previous = {
    LOCALAPPDATA: process.env.LOCALAPPDATA,
    ORT_DYLIB_PATH: process.env.ORT_DYLIB_PATH,
  };
  const base = join(tmpdir(), "ort-cache-" + Math.random().toString(16).slice(2));
  process.env.LOCALAPPDATA = base;
  delete process.env.ORT_DYLIB_PATH;
  try {
    if (process.platform !== "win32") return;
    const dir = cacheDir("win32");
    mkdirSync(dir, { recursive: true });
    writePe(join(dir, "onnxruntime.dll"));
    const result = await fetchOrt({
      downloadFile() { throw new Error("download should not run"); },
    });
    assert.equal(result.reused, true);
    assert.match(result.path, /onnxruntime\.dll$/);
  } finally {
    if (previous.LOCALAPPDATA === undefined) delete process.env.LOCALAPPDATA;
    else process.env.LOCALAPPDATA = previous.LOCALAPPDATA;
    if (previous.ORT_DYLIB_PATH === undefined) delete process.env.ORT_DYLIB_PATH;
    else process.env.ORT_DYLIB_PATH = previous.ORT_DYLIB_PATH;
  }
});
