#!/usr/bin/env node
// Fetch or reuse the pinned ONNX Runtime library without compiling ablebase-core.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import {
  copyFileSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  rmSync,
  statSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import {
  assertNativeArch,
  cacheDir,
  cachedLibPath,
  existingRuntime,
  hashFile,
  hostPlatform,
  spec,
} from "./ort-runtime.mjs";

function skipDownload() {
  const value = process.env.ABLEBASE_SKIP_ORT_DOWNLOAD;
  return Boolean(value && value !== "0");
}

function download(url, dest) {
  const curl = process.platform === "win32" ? "curl.exe" : "curl";
  execFileSync(curl, ["-fsSL", "-o", dest, url], { stdio: "inherit" });
}

function extract(nupkg, entry, destDir) {
  mkdirSync(destDir, { recursive: true });
  if (process.platform === "win32") {
    const tar = process.env.SystemRoot ? join(process.env.SystemRoot, "System32", "tar.exe") : "tar";
    execFileSync(tar, ["-xf", nupkg, "-C", destDir, entry], { stdio: "inherit" });
  } else {
    execFileSync("unzip", ["-oq", nupkg, entry, "-d", destDir], { stdio: "inherit" });
  }
}

export async function fetchOrt({
  platform = process.platform,
  arch = process.arch,
  downloadFile = download,
  extractFile = extract,
} = {}) {
  const mapped = hostPlatform(platform, arch);
  const reused = existingRuntime(platform, arch);
  if (reused) return { path: reused, reused: true, version: spec.version, rid: mapped.rid };

  if (skipDownload()) {
    throw new Error("ONNX Runtime " + spec.version + " is missing and ABLEBASE_SKIP_ORT_DOWNLOAD is set");
  }

  const dir = cacheDir(platform);
  mkdirSync(dir, { recursive: true });
  const nupkg = join(dir, spec.package + "." + spec.version + ".nupkg");
  if (!existsSync(nupkg)) downloadFile(spec.nupkgUrl, nupkg);
  assert.equal(statSync(nupkg).size, spec.nupkgSize, "ONNX Runtime package size mismatch");
  const digest = await hashFile(nupkg, "sha512", "base64");
  assert.equal(digest, spec.nupkgSha512, "ONNX Runtime package checksum mismatch");

  const extractDir = mkdtempSync(join(tmpdir(), "ablebase-ort-"));
  try {
    const entry = "runtimes/" + mapped.rid + "/native/" + mapped.lib;
    extractFile(nupkg, entry, extractDir);
    const extracted = join(extractDir, entry);
    assert.ok(existsSync(extracted), mapped.lib + " missing from " + spec.package);
    assertNativeArch(extracted, mapped);
    const dest = cachedLibPath(platform, arch);
    mkdirSync(dirname(dest), { recursive: true });
    copyFileSync(extracted, dest);
    assertNativeArch(dest, mapped);
    rmSync(nupkg, { force: true });
    return { path: dest, reused: false, version: spec.version, rid: mapped.rid };
  } finally {
    rmSync(extractDir, { recursive: true, force: true });
  }
}

if (resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const result = await fetchOrt();
  if (process.env.GITHUB_OUTPUT) {
    writeFileSync(process.env.GITHUB_OUTPUT, "path=" + result.path + "\n", { flag: "a" });
  }
  if (process.env.GITHUB_ENV) {
    writeFileSync(process.env.GITHUB_ENV, "ORT_DYLIB_PATH=" + result.path + "\n", { flag: "a" });
  }
  console.log(JSON.stringify(result));
}
