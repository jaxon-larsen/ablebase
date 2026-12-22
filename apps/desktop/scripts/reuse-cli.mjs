// Reuse a trusted default-branch CI CLI artifact for a release tag.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import {
  chmodSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  statSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { assertNativeArch } from "./ort-runtime.mjs";

const repo = "jaxon-larsen/ablebase";
const defaultBranches = new Set(["master", "main"]);

function gh(...args) {
  return execFileSync("gh", args, { encoding: "utf8", stdio: ["ignore", "pipe", "inherit"] });
}

function sha256File(path) {
  return createHash("sha256").update(readFileSync(path)).digest("hex");
}

function artifactName(os) {
  if (os === "Windows") return "ablebase-cli-Windows";
  if (os === "Linux") return "ablebase-cli-Linux";
  return null;
}

function expectedFiles(os) {
  if (os === "Windows") return { bin: "ablebase.exe", lib: "onnxruntime.dll", osName: "windows", arch: "x86_64" };
  return { bin: "ablebase", lib: "libonnxruntime.so", osName: "linux", arch: "x86_64" };
}

export function reuseCli({
  sha,
  os,
  version,
  dest,
  run = gh,
  download,
  extract,
  hashFile = sha256File,
  inspectBinary,
  inspectArch = (path) => {
    const files = expectedFiles(os);
    assertNativeArch(path, { os: files.osName, arch: files.arch });
  },
} = {}) {
  assert.match(sha, /^[0-9a-f]{40}$/);
  if (os === "macOS") {
    return { mode: "source", reason: "macOS stays on a source build" };
  }
  const name = artifactName(os);
  assert.ok(name, "Unsupported runner OS " + os);

  const repoInfo = JSON.parse(run("api", "repos/" + repo, "--jq", "{default_branch}"));
  assert.ok(defaultBranches.has(repoInfo.default_branch), "Unexpected default branch");

  const runs = JSON.parse(run(
    "api",
    "repos/" + repo + "/actions/workflows/ci.yml/runs?head_sha=" + sha + "&event=push&status=success&per_page=20",
  ));
  const trusted = (runs.workflow_runs || []).find(item =>
    item.event === "push" &&
    item.head_sha === sha &&
    item.conclusion === "success" &&
    item.head_branch === repoInfo.default_branch &&
    item.head_repository?.full_name === repo
  );
  if (!trusted) {
    return { mode: "source", reason: "No successful default-branch CI push run for " + sha };
  }
  if (trusted.event === "pull_request") {
    throw new Error("Refusing pull-request artifacts");
  }

  const listed = JSON.parse(run(
    "api",
    "repos/" + repo + "/actions/runs/" + trusted.id + "/artifacts?name=" + name,
  ));
  const artifact = (listed.artifacts || []).find(item => item.name === name);
  if (!artifact) {
    return { mode: "source", reason: "CI artifact " + name + " was never built" };
  }
  if (artifact.expired) {
    return { mode: "source", reason: "CI artifact " + name + " expired" };
  }
  assert.equal(artifact.workflow_run?.head_sha, sha, "Artifact SHA mismatch");
  assert.ok(artifact.digest, "Artifact digest missing");

  const zipPath = join(dest, name + ".zip");
  mkdirSync(dest, { recursive: true });
  if (download) download(artifact, zipPath);
  else {
    const bytes = execFileSync("gh", ["api", "repos/" + repo + "/actions/artifacts/" + artifact.id + "/zip"], {
      encoding: "buffer",
      stdio: ["ignore", "pipe", "inherit"],
      maxBuffer: 256 * 1024 * 1024,
    });
    writeFileSync(zipPath, bytes);
  }

  const digest = "sha256:" + hashFile(zipPath);
  assert.equal(digest, artifact.digest, "Artifact digest mismatch");

  const extracted = join(dest, "extracted");
  mkdirSync(extracted, { recursive: true });
  if (extract) extract(zipPath, extracted);
  else if (process.platform === "win32") {
    const tar = process.env.SystemRoot ? join(process.env.SystemRoot, "System32", "tar.exe") : "tar";
    execFileSync(tar, ["-xf", zipPath, "-C", extracted], { stdio: "inherit" });
  } else {
    execFileSync("unzip", ["-oq", zipPath, "-d", extracted], { stdio: "inherit" });
  }

  const files = expectedFiles(os);
  const names = readdirSync(extracted).sort();
  assert.deepEqual(names, [files.bin, "COMMIT", files.lib].sort(), "Unexpected artifact filenames");
  const commitPath = join(extracted, "COMMIT");
  const binPath = join(extracted, files.bin);
  const libPath = join(extracted, files.lib);
  assert.equal(readFileSync(commitPath, "utf8").trim(), sha, "COMMIT does not match the tag SHA");
  assert.ok(statSync(binPath).size > 0, files.bin + " is empty");
  assert.ok(statSync(libPath).size > 0, files.lib + " is empty");
  inspectArch(binPath, "bin");
  inspectArch(libPath, "lib");
  if (os !== "Windows") chmodSync(binPath, 0o755);

  const inspect = inspectBinary ?? (path => execFileSync(path, ["--version"], { encoding: "utf8" }));
  const reported = inspect(binPath).trim();
  if (version) assert.equal(reported, "ablebase " + version, "CLI version mismatch");

  return {
    mode: "reuse",
    reason: "Reused CI artifact " + artifact.id,
    artifactId: artifact.id,
    digest: artifact.digest,
    bin: binPath,
    lib: libPath,
    version: reported,
  };
}

if (resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const dest = process.env.RUNNER_TEMP
    ? join(process.env.RUNNER_TEMP, "cli-reuse")
    : mkdtempSync(join(tmpdir(), "cli-reuse-"));
  const version = (process.env.ABLEBASE_VERSION || "").replace(/^v/, "");
  const result = reuseCli({
    sha: process.env.GITHUB_SHA,
    os: process.env.RUNNER_OS,
    version: version || undefined,
    dest,
  });
  if (process.env.GITHUB_OUTPUT) {
    writeFileSync(process.env.GITHUB_OUTPUT, `mode=${result.mode}\nreason=${result.reason}\n`, { flag: "a" });
    if (result.bin) {
      writeFileSync(process.env.GITHUB_OUTPUT, `bin=${result.bin}\nlib=${result.lib}\n`, { flag: "a" });
    }
  }
  if (process.env.GITHUB_STEP_SUMMARY) {
    writeFileSync(
      process.env.GITHUB_STEP_SUMMARY,
      "### CLI reuse\n- mode: " + result.mode + "\n- reason: " + result.reason + "\n",
      { flag: "a" },
    );
  }
  console.log(JSON.stringify(result));
}
