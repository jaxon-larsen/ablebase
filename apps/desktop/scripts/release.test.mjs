import assert from "node:assert/strict";
import { test } from "node:test";
import { createHash, generateKeyPairSync, sign } from "node:crypto";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { basename, dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { expectedDraftAssets, release } from "./release.mjs";
import { verifyMinisign } from "./minisign.mjs";

const tag = "v1.2.3";
const version = "1.2.3";
const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..", "..");

function keyPair() {
  const { publicKey, privateKey } = generateKeyPairSync("ed25519");
  const raw = Buffer.from(publicKey.export({ format: "jwk" }).x, "base64url");
  const keyId = Buffer.from("testid01");
  const blob = Buffer.concat([Buffer.from("Ed"), keyId, raw]);
  const pubkey = Buffer.from(
    "untrusted comment: minisign public key: test\n" + blob.toString("base64") + "\n",
  ).toString("base64");
  return { privateKey, keyId, pubkey };
}

function signFile(bytes, privateKey, keyId) {
  const hashed = createHash("blake2b512").update(bytes).digest();
  const signature = sign(null, hashed, privateKey);
  const trusted = "timestamp:1\tfile:test\tversion:" + version;
  const global = sign(null, Buffer.concat([signature, Buffer.from(trusted)]), privateKey);
  const body = [
    "untrusted comment: signature from ablebase test key",
    Buffer.concat([Buffer.from("ED"), keyId, signature]).toString("base64"),
    "trusted comment: " + trusted,
    global.toString("base64"),
    "",
  ].join("\n");
  return Buffer.from(body).toString("base64");
}

const keys = keyPair();

function github({
  draft = true,
  editFails = false,
  staysDraft = false,
  uploadFails = false,
  createDelay = 0,
  loseCreate = false,
  duplicate = false,
} = {}) {
  const files = new Map();
  const writes = [];
  const assets = [];
  let lookupsAfterCreate = 0;
  let nextId = 17;

  const seen = new Set();
  function addAsset(name, digest) {
    if (seen.has(name)) return;
    seen.add(name);
    assets.push(digest ? { name, digest } : { name });
  }

  for (const name of expectedDraftAssets(version)) {
    if (name.endsWith(".sha256")) {
      const archive = name.slice(0, -".sha256".length);
      const hash = "a".repeat(64);
      addAsset(archive, "sha256:" + hash);
      addAsset(name);
      files.set(name, hash + "  " + archive + "\n");
      files.set(archive, "archive-" + archive);
    } else if (name.endsWith(".sig")) {
      const payload = name.slice(0, -".sig".length);
      const bytes = Buffer.from("payload-" + payload);
      files.set(payload, bytes);
      files.set(name, signFile(bytes, keys.privateKey, keys.keyId));
      addAsset(payload);
      addAsset(name);
    } else if (!name.startsWith("ablebase-cli-")) {
      addAsset(name);
      files.set(name, Buffer.from("payload-" + name));
    }
  }

  function snapshot() {
    return {
      id: nextId,
      tag_name: tag,
      draft,
      assets,
    };
  }

  function run(command, verb, ...args) {
    if (command === "api") {
      if (String(verb).includes("/releases/latest")) return tag;
      if (duplicate) {
        return JSON.stringify(snapshot()) + "\n" + JSON.stringify({ ...snapshot(), id: 18 });
      }
      if (draft === null) return "";
      if (createDelay && writes.includes("create") && lookupsAfterCreate < createDelay) {
        lookupsAfterCreate += 1;
        return "";
      }
      return JSON.stringify(snapshot());
    }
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
      if (files.has("latest.json")) writeFileSync(join(dir, "latest.json"), files.get("latest.json"));
      if (files.has("SHA256SUMS.txt")) writeFileSync(join(dir, "SHA256SUMS.txt"), files.get("SHA256SUMS.txt"));
      return;
    }
    writes.push(verb);
    assert.notEqual(draft, false, "attempted to change a published release");
    switch (verb) {
      case "create":
        assert.equal(draft, null);
        draft = true;
        if (loseCreate) throw new Error("simulated lost create response");
        return JSON.stringify({ id: nextId, isDraft: true, tagName: tag });
      case "upload":
        if (uploadFails) throw new Error("simulated asset upload failure");
        for (const file of args.filter(arg => !arg.startsWith("-") && arg !== "--clobber")) {
          files.set(basename(file), readFileSync(file, "utf8"));
          if (!assets.some(asset => asset.name === basename(file))) assets.push({ name: basename(file) });
        }
        break;
      case "edit":
        assert.ok(args.includes("--draft=false"));
        draft = staysDraft;
        if (editFails) throw new Error("simulated HTTP 500");
        break;
      default: assert.fail("Unexpected write " + verb);
    }
  }
  return {
    files,
    writes,
    execute: command => release(command, tag, run, { pubkey: keys.pubkey, sleep() {} }),
  };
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
  assert.equal(manifest.platforms["windows-x86_64"].url.includes("Ablebase_1.2.3_x64-setup.exe"), true);
  verifyMinisign(Buffer.from("payload-Ablebase_1.2.3_x64-setup.exe"),
    manifest.platforms["windows-x86_64"].signature, keys.pubkey);
  assert.equal(files.get("SHA256SUMS.txt").trim().split("\n").length, 3);
});

test("delayed draft visibility still creates only once", () => {
  const { execute, writes } = github({ draft: null, createDelay: 2 });
  assert.equal(execute("prepare"), "draft=true");
  assert.deepEqual(writes, ["create"]);
});

test("a lost create response recovers by reading state", () => {
  const { execute, writes } = github({ draft: null, loseCreate: true });
  assert.equal(execute("prepare"), "draft=true");
  assert.deepEqual(writes, ["create"]);
});

test("duplicate drafts stop preparation without another write", () => {
  const { execute, writes } = github({ duplicate: true });
  assert.throws(() => execute("prepare"), /Duplicate drafts/);
  assert.deepEqual(writes, []);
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
  execute("dry-run");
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

test("missing platform, bad signature or mismatched archive digest blocks publication before upload", () => {
  {
    const { execute, writes, files } = github();
    files.delete("Ablebase_1.2.3_amd64.AppImage.sig");
    assert.throws(() => execute("publish"), /Missing asset|Empty signature|Invalid signature|ENOENT/);
    assert.deepEqual(writes, []);
  }
  {
    const { execute, writes, files } = github();
    files.set("Ablebase_1.2.3_amd64.AppImage.sig", "");
    assert.throws(() => execute("publish"), /Empty signature|Invalid signature/);
    assert.deepEqual(writes, []);
  }
  {
    const { execute, writes, files } = github();
    files.set("Ablebase_1.2.3_amd64.AppImage.sig", signFile(Buffer.from("tampered"), keys.privateKey, keys.keyId));
    assert.throws(() => execute("publish"), /Invalid signature/);
    assert.deepEqual(writes, []);
  }
  {
    const { execute, writes, files } = github();
    files.set("ablebase-cli-macos.tar.gz.sha256", files.get("ablebase-cli-macos.tar.gz.sha256").replace(/^a/, "b"));
    assert.throws(() => execute("publish"), /Archive digest mismatch/);
    assert.deepEqual(writes, []);
  }
});

test("a lookup error cannot be mistaken for an absent release", () => {
  assert.throws(() => release("prepare", tag, command => {
    assert.equal(command, "api");
    throw new Error("access denied");
  }), /access denied/);
});

test("dry-run never writes even when the release is still a draft", () => {
  const { execute, writes } = github();
  assert.equal(execute("dry-run"), "Dry run verified draft " + tag);
  assert.deepEqual(writes, []);
});

test("workflow inputs match the pinned tauri-action metadata", () => {
  const workflow = readFileSync(join(root, ".github", "workflows", "release-desktop.yml"), "utf8");
  const allowed = new Set(JSON.parse(readFileSync(join(root, "apps", "desktop", "scripts", "tauri-action-inputs.json"), "utf8")).inputs);
  assert.match(workflow, /tauri-apps\/tauri-action@84b9d35b5fc46c1e45415bdb6144030364f7ebc5/);
  assert.doesNotMatch(workflow, /uploadUpdaterJson/);
  assert.match(workflow, /includeUpdaterJson:\s*false/);
  assert.doesNotMatch(workflow, /updaterJsonPreferNsis/);
  const block = workflow.split("uses: tauri-apps/tauri-action@")[1].split("cli:")[0];
  for (const line of block.split(/\r?\n/)) {
    const match = line.match(/^\s{10}([A-Za-z][A-Za-z0-9]*):/);
    if (match) assert.ok(allowed.has(match[1]), "Unknown tauri-action input " + match[1]);
  }
});
