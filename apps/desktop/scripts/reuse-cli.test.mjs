import assert from "node:assert/strict";
import { test } from "node:test";
import { createHash } from "node:crypto";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { tmpdir } from "node:os";
import { dirname } from "node:path";
import { fileURLToPath } from "node:url";
import { reuseCli } from "./reuse-cli.mjs";

const sha = "a".repeat(40);
const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..", "..");

function harness({
  event = "push",
  branch = "master",
  expired = false,
  missing = false,
  digest,
  commit = sha,
  artifactSha = sha,
  os = "Linux",
  reportedVersion = "ablebase 0.2.2\n",
} = {}) {
  const dest = join(tmpdir(), "reuse-cli-" + Math.random().toString(16).slice(2));
  mkdirSync(dest, { recursive: true });
  const payload = Buffer.from("artifact-bytes");
  const actual = "sha256:" + createHash("sha256").update(payload).digest("hex");
  function run(command, path) {
    assert.equal(command, "api");
    if (path === "repos/jaxon-larsen/ablebase") return JSON.stringify({ default_branch: "master" });
    if (path.includes("/actions/workflows/ci.yml/runs")) {
      return JSON.stringify({
        workflow_runs: [{
          id: 9,
          event,
          head_sha: sha,
          conclusion: "success",
          head_branch: branch,
          head_repository: { full_name: "jaxon-larsen/ablebase" },
        }],
      });
    }
    if (path.includes("/artifacts")) {
      if (missing) return JSON.stringify({ artifacts: [] });
      return JSON.stringify({
        artifacts: [{
          id: 42,
          name: os === "Windows" ? "ablebase-cli-Windows" : "ablebase-cli-Linux",
          expired,
          digest: digest ?? actual,
          workflow_run: { head_sha: artifactSha },
        }],
      });
    }
    throw new Error("unexpected api " + path);
  }
  return {
    dest,
    execute: () => reuseCli({
      sha,
      os,
      version: "0.2.2",
      dest,
      run,
      download: (_artifact, zipPath) => writeFileSync(zipPath, payload),
      extract: (_zip, extracted) => {
        writeFileSync(join(extracted, "COMMIT"), commit + "\n");
        writeFileSync(join(extracted, os === "Windows" ? "ablebase.exe" : "ablebase"), "bin-bytes");
        writeFileSync(join(extracted, os === "Windows" ? "onnxruntime.dll" : "libonnxruntime.so"), "lib-bytes");
      },
      inspectBinary: () => reportedVersion,
      inspectArch: () => {},
    }),
  };
}

test("macOS stays on a source build", () => {
  const result = reuseCli({ sha, os: "macOS", dest: tmpdir(), run() { throw new Error("no api"); } });
  assert.equal(result.mode, "source");
});

test("missing and expired artifacts fall back to a source build", () => {
  assert.equal(harness({ missing: true }).execute().mode, "source");
  assert.equal(harness({ expired: true }).execute().mode, "source");
});

test("pull-request or wrong-branch runs are not reused", () => {
  assert.equal(harness({ event: "pull_request" }).execute().mode, "source");
  assert.equal(harness({ branch: "feature" }).execute().mode, "source");
});

test("a matching artifact is reused after digest and COMMIT checks", () => {
  const result = harness().execute();
  assert.equal(result.mode, "reuse");
  assert.equal(result.artifactId, 42);
});

test("a tampered digest, wrong COMMIT, or wrong SHA fails instead of falling back", () => {
  assert.throws(() => harness({ digest: "sha256:" + "b".repeat(64) }).execute(), /digest mismatch/);
  assert.throws(() => harness({ commit: "c".repeat(40) }).execute(), /COMMIT does not match/);
  assert.throws(() => harness({ artifactSha: "d".repeat(40) }).execute(), /Artifact SHA mismatch/);
});

test("a nearby CLI version fails instead of matching as a substring", () => {
  assert.throws(() => harness({ reportedVersion: "ablebase 0.2.20\n" }).execute(), /version/i);
});

test("CI Clippy uses locked dependency resolution", () => {
  const workflow = readFileSync(join(root, ".github", "workflows", "ci.yml"), "utf8");
  assert.match(workflow, /cargo clippy --locked --workspace --all-features --all-targets -- -D warnings/);
});

test("the release workflow reuses CI CLI artifacts and falls back to a locked source build", () => {
  const workflow = readFileSync(join(root, ".github", "workflows", "release-desktop.yml"), "utf8");
  assert.match(workflow, /reuse-cli\.mjs/);
  assert.match(workflow, /cargo build --locked --release -p ablebase-cli/);
  assert.match(workflow, /"\$STAGE\/\$\{\{ matrix\.bin \}\}" --help/);
  assert.doesNotMatch(workflow, /RUNNER_OS" != "Windows"/);
  assert.doesNotMatch(workflow, /Build ablebase-core \(fetch ONNX Runtime\)/);
});
