// Shared ONNX Runtime version, platform mapping, cache path, and architecture checks.
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { execFileSync } from "node:child_process";
import { createReadStream, existsSync, mkdirSync, readFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
export const specPath = resolve(here, "..", "..", "..", "crates", "ablebase-core", "ort-runtime.json");
export const spec = JSON.parse(readFileSync(specPath, "utf8"));

export function hostPlatform(platform = process.platform, arch = process.arch) {
  if (platform === "win32" && arch === "x64") return spec.platforms["win-x64"];
  if (platform === "linux" && arch === "x64") return spec.platforms["linux-x64"];
  if (platform === "linux" && arch === "arm64") return spec.platforms["linux-arm64"];
  if (platform === "darwin" && arch === "arm64") return spec.platforms["osx-arm64"];
  if (platform === "darwin" && arch === "x64") return spec.platforms["osx-x64"];
  throw new Error("No ONNX Runtime packaging for " + platform + "/" + arch);
}

export function cacheBase() {
  return process.env.LOCALAPPDATA ||
    process.env.XDG_CACHE_HOME ||
    (process.env.HOME ? join(process.env.HOME, ".cache") : null);
}

export function cacheDir(platform = process.platform) {
  const base = cacheBase();
  assert.ok(base, "No cache directory available for ONNX Runtime");
  const appDir = platform === "win32" ? "ablebase-build-cache" : "ablebase";
  return join(base, appDir, "onnxruntime", spec.version);
}

export function cachedLibPath(platform = process.platform, arch = process.arch) {
  return join(cacheDir(platform), hostPlatform(platform, arch).lib);
}

export function cachedLibCandidates(platform = process.platform, arch = process.arch) {
  const mapped = hostPlatform(platform, arch);
  const preferred = cachedLibPath(platform, arch);
  if (platform !== "win32") return [preferred];
  const base = cacheBase();
  if (!base) return [preferred];
  return [preferred, join(base, "ablebase", "onnxruntime", spec.version, mapped.lib)];
}

export function assertNativeArch(path, { os, arch }) {
  const buf = readFileSync(path);
  assert.ok(buf.length > 1024, path + " is too small to be the ONNX Runtime library");
  if (os === "windows") {
    assert.equal(buf[0], 0x4d, path + " is not a PE library");
    assert.equal(buf[1], 0x5a, path + " is not a PE library");
    const pe = buf.readUInt32LE(0x3c);
    const machine = buf.readUInt16LE(pe + 4);
    const expected = arch === "aarch64" ? 0xaa64 : 0x8664;
    assert.equal(machine, expected, path + " architecture mismatch");
    return;
  }
  if (os === "linux") {
    assert.equal(buf[0], 0x7f, path + " is not an ELF library");
    assert.equal(buf[1], 0x45, path + " is not an ELF library");
    assert.equal(buf[2], 0x4c, path + " is not an ELF library");
    assert.equal(buf[3], 0x46, path + " is not an ELF library");
    const machine = buf.readUInt16LE(18);
    const expected = arch === "aarch64" ? 183 : 62;
    assert.equal(machine, expected, path + " architecture mismatch");
    return;
  }
  if (os === "darwin") {
    const magic = buf.readUInt32LE(0);
    const swapped = magic === 0xcffaedfe || magic === 0xcefaedfe;
    const wide = magic === 0xcffaedfe || magic === 0xfeedfacf;
    assert.ok(
      magic === 0xfeedfacf || magic === 0xcffaedfe || magic === 0xfeedface || magic === 0xcefaedfe,
      path + " is not a Mach-O library",
    );
    const cputype = swapped ? buf.readUInt32BE(4) : buf.readUInt32LE(4);
    const expected = arch === "aarch64" ? 0x0100000c : 0x01000007;
    assert.equal(cputype >>> 0, expected, path + " architecture mismatch");
    assert.ok(wide || magic === 0xfeedface || magic === 0xcefaedfe, path + " is not a Mach-O library");
    return;
  }
  throw new Error("Unsupported OS for architecture check: " + os);
}

export function hashFile(path, algorithm, encoding) {
  return new Promise((resolveHash, reject) => {
    const hash = createHash(algorithm);
    const stream = createReadStream(path);
    stream.on("data", chunk => hash.update(chunk));
    stream.on("error", reject);
    stream.on("end", () => resolveHash(hash.digest(encoding)));
  });
}

export function extractZip(archive, destDir, entry, platform = process.platform) {
  mkdirSync(destDir, { recursive: true });
  if (platform === "win32") {
    const tar = process.env.SystemRoot ? join(process.env.SystemRoot, "System32", "tar.exe") : "tar";
    const args = ["-xf", archive, "-C", destDir];
    if (entry) args.push(entry);
    execFileSync(tar, args, { stdio: "inherit" });
  } else {
    const args = ["-oq", archive];
    if (entry) args.push(entry);
    args.push("-d", destDir);
    execFileSync("unzip", args, { stdio: "inherit" });
  }
}

export function existingRuntime(platform = process.platform, arch = process.arch) {
  const explicit = process.env.ORT_DYLIB_PATH;
  const mapped = hostPlatform(platform, arch);
  if (explicit && existsSync(explicit)) {
    assertNativeArch(explicit, mapped);
    return explicit;
  }
  for (const cached of cachedLibCandidates(platform, arch)) {
    if (!existsSync(cached)) continue;
    assertNativeArch(cached, mapped);
    return cached;
  }
  return null;
}
