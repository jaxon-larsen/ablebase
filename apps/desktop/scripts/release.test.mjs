import assert from "node:assert/strict";
import { test } from "node:test";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { basename, join } from "node:path";
import { release } from "./release.mjs";

const tag = "v1.2.3";

// No token, subprocess, or network. A failed edit can still change remote state.
function github({ draft = true, editFails = false, staysDraft = false, uploadFails = false } = {}) {
  const files = new Map();
  const writes = [];
  const assets = [];
  for (const name of ["demo.msi", "demo-setup.exe", "demo.AppImage", "demo.app.tar.gz"]) {
    assets.push({ name }, { name: name + ".sig" });
    files.set(name + ".sig", "signature-" + name);
  }
  for (const file of ["linux-x86_64.tar.gz", "macos.tar.gz", "windows-x86_64.zip"]) {
    const name = "ablebase-cli-" + file;
    const hash = "a".repeat(64);
    assets.push({ name, digest: "sha256:" + hash });
    files.set(name + ".sha256", hash + "  " + name + "\n");
  }

  function run(command, verb, ...args) {
    if (command === "api") return draft === null ? "" : JSON.stringify({ draft, assets });
    assert.equal(command, "release");
    assert.deepEqual(args.splice(0, 3), [tag, "-R", "jaxon-larsen/ablebase-releases"]);
    if (verb === "download") {
      const dir = args.at(-1);
      mkdirSync(dir, { recursive: true });
      for (const [name, data] of files) {
        if (args.includes(name) || args.includes("*." + name.split(".").at(-1))) {
          writeFileSync(join(dir, name), data);
        }
      }
      return;
    }
    writes.push(verb);
    assert.notEqual(draft, false, "attempted to change a published release");
    switch (verb) {
      case "create":
        assert.equal(draft, null);
        draft = true;
        break;
      case "upload":
        if (uploadFails) throw new Error("simulated asset upload failure");
        for (const file of args.slice(0, 2)) files.set(basename(file), readFileSync(file, "utf8"));
        break;
      case "edit":
        assert.ok(args.includes("--draft=false"));
        draft = staysDraft;
        if (editFails) throw new Error("simulated HTTP 500");
        break;
      default: assert.fail("Unexpected write " + verb);
    }
  }
  return { files, writes, execute: command => release(command, tag, run) };
}

test("create a missing draft exactly once and publish the expected metadata", () => {
  const { execute, writes, files } = github({ draft: null });
  assert.throws(() => execute("guard"), /Upload refused/);
  assert.equal(execute("prepare"), "draft=true");
  assert.equal(execute("prepare"), "draft=true");
  execute("guard");
  execute("publish");
  assert.deepEqual(writes, ["create", "upload", "edit"]);
  const manifest = JSON.parse(files.get("latest.json"));
  assert.equal(manifest.version, "1.2.3");
  assert.equal(manifest.platforms["windows-x86_64"].signature, "signature-demo-setup.exe");
  assert.equal(files.get("SHA256SUMS.txt").trim().split("\n").length, 3);
});

test("an asset upload error leaves the draft unpublished", () => {
  const { execute, writes } = github({ uploadFails: true });
  assert.throws(() => execute("publish"), /asset upload failure/);
  assert.deepEqual(writes, ["upload"]);
});

test("a lost publication response is safe only after public state and assets verify", () => {
  const { execute, writes } = github({ editFails: true });
  execute("publish");
  assert.deepEqual(writes, ["upload", "edit"]);
});

test("an unchanged draft after an error fails without another write", () => {
  const { execute, writes } = github({ editFails: true, staysDraft: true });
  assert.throws(() => execute("publish"), /HTTP 500/);
  assert.deepEqual(writes, ["upload", "edit"]);
});

test("a published tag skips packaging, rejects direct uploads and verifies read-only", () => {
  const { execute, writes } = github();
  execute("publish");
  writes.length = 0;
  assert.equal(execute("prepare"), "draft=false");
  assert.throws(() => execute("guard"), /Upload refused/);
  execute("publish");
  execute("verify");
  assert.deepEqual(writes, []);
});

test("reject corrupted public metadata without repairing it in place", () => {
  const { execute, files, writes } = github();
  execute("publish");
  writes.length = 0;
  const manifest = files.get("latest.json");
  files.set("latest.json", manifest.replace("1.2.3", "0.0.1"));
  assert.throws(() => execute("verify"), assert.AssertionError);
  files.set("latest.json", manifest);
  files.set("SHA256SUMS.txt", "corrupt");
  assert.throws(() => execute("publish"), assert.AssertionError);
  assert.deepEqual(writes, []);
});

test("missing signature or mismatched archive digest blocks publication before upload", () => {
  for (const file of ["demo.AppImage.sig", "ablebase-cli-macos.tar.gz.sha256"]) {
    const { execute, writes, files } = github();
    files.set(file, file.endsWith(".sig") ? "" : files.get(file).replace(/^a/, "b"));
    assert.throws(() => execute("publish"), /Empty signature|Archive digest mismatch/);
    assert.deepEqual(writes, []);
  }
});

test("a lookup error cannot be mistaken for an absent release", () => {
  assert.throws(() => release("prepare", tag, command => {
    assert.equal(command, "api");
    throw new Error("access denied");
  }), /access denied/);
});
