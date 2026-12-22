import assert from "node:assert/strict";
import { test } from "node:test";
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { execFileSync } from "node:child_process";
import { join } from "node:path";
import { tmpdir } from "node:os";
import { assertNativeArch, cacheDir, existingRuntime, extractZip, hostPlatform, spec } from "./ort-runtime.mjs";
import { fetchOrt } from "./fetch-ort.mjs";
import { findMsiFileEntry } from "./verify-ort-bundles.mjs";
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

test("extractZip unpacks a real zip archive including a single entry", () => {
  const dir = join(tmpdir(), "ort-zip-" + Math.random().toString(16).slice(2));
  const src = join(dir, "src");
  const out = join(dir, "out");
  const archive = join(dir, "sample.zip");
  mkdirSync(join(src, "nested"), { recursive: true });
  writeFileSync(join(src, "nested", "target.txt"), "ok");
  writeFileSync(join(src, "other.txt"), "skip");
  try {
    if (process.platform === "win32") {
      const tar = process.env.SystemRoot ? join(process.env.SystemRoot, "System32", "tar.exe") : "tar";
      execFileSync(tar, ["-a", "-cf", archive, "-C", src, "."]);
    } else {
      execFileSync("zip", ["-qr", archive, "."], { cwd: src });
    }
    extractZip(archive, out, "nested/target.txt");
    assert.equal(readFileSync(join(out, "nested", "target.txt"), "utf8"), "ok");
    assert.equal(existsSync(join(out, "other.txt")), false);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test("findMsiFileEntry matches MSI short|long filenames and checks file size", () => {
  const table = [
    "Path\trif24zcg.exe|ablebase-desktop.exe\t75020288",
    "PathFile_I214912ba36f64ee9832c9903d0eb8418\tREADME.md\t1067",
    "PathFile_I4626abd076a9482e887beec46aaf5457\ttrfx5ypi.dll|onnxruntime.dll\t14203464",
  ].join("\r\n");
  assert.equal(
    findMsiFileEntry(table, "onnxruntime.dll", 14203464),
    "PathFile_I4626abd076a9482e887beec46aaf5457",
  );
  assert.throws(() => findMsiFileEntry(table, "onnxruntime.dll", 999), /size mismatch/);
  assert.throws(() => findMsiFileEntry(table, "missing.dll", 1), /missing missing\.dll/);
});
