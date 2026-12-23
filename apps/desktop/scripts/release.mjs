// Shared by the release jobs. The verify and dry-run commands never write to GitHub.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { verifyMinisign } from "./minisign.mjs";

const repo = "jaxon-larsen/ablebase-releases";
const archives = [
  "ablebase-cli-linux-x86_64.tar.gz",
  "ablebase-cli-macos.tar.gz",
  "ablebase-cli-windows-x86_64.zip",
];
const cliArchives = version => version === "0.2.2" ? archives :
  [...archives, ...archives.map(name => "recovery-v0.2.2-" + name)];
const lookupDelaysMs = [250, 500, 1000, 2000, 4000];

function gh(...args) {
  return execFileSync("gh", args, { encoding: "utf8", stdio: ["ignore", "pipe", "inherit"] });
}

function defaultSleep(ms) {
  Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, ms);
}

function loadPubkey(options) {
  if (options.pubkey) return options.pubkey;
  if (process.env.ABLEBASE_UPDATER_PUBKEY) return process.env.ABLEBASE_UPDATER_PUBKEY;
  const conf = JSON.parse(readFileSync(
    join(dirname(fileURLToPath(import.meta.url)), "..", "src-tauri", "tauri.conf.json"),
    "utf8",
  ));
  const pubkey = (conf.plugins?.updater?.pubkey || "").trim();
  assert.ok(pubkey, "Updater public key is empty");
  return pubkey;
}

export function expectedDraftAssets(version) {
  return [
    `Ablebase_${version}_x64-setup.exe`,
    `Ablebase_${version}_x64-setup.exe.sig`,
    `Ablebase_${version}_x64_en-US.msi`,
    `Ablebase_${version}_x64_en-US.msi.sig`,
    `Ablebase_${version}_amd64.AppImage`,
    `Ablebase_${version}_amd64.AppImage.sig`,
    `Ablebase_${version}_amd64.deb`,
    `Ablebase_${version}_amd64.deb.sig`,
    `Ablebase_${version}_aarch64.dmg`,
    "Ablebase_aarch64.app.tar.gz",
    "Ablebase_aarch64.app.tar.gz.sig",
    ...cliArchives(version).flatMap(name => [name, name + ".sha256"]),
  ];
}

export function release(command, tag, run = gh, options = {}) {
  assert.match(tag, /^v\d+\.\d+\.\d+(?:-[\w.-]+)?(?:\+[\w.-]+)?$/);
  const version = tag.slice(1);
  const sleep = options.sleep ?? defaultSleep;
  const pubkey = options.pubkey ?? (command === "prepare" || command === "guard" ? null : loadPubkey(options));
  const request = (verb, ...args) => run("release", verb, tag, "-R", repo, ...args);
  const writes = new Set(["create", "upload", "edit", "delete"]);

  function guardedRun(...args) {
    if (command === "dry-run" || command === "verify") {
      if (args[0] === "release" && writes.has(args[1])) {
        throw new Error(command + " refused a GitHub write");
      }
    }
    return run(...args);
  }

  // Listing includes drafts for the release token. Only a successful empty
  // lookup means "absent". A transport or permissions error must stop the job.
  function lookup() {
    const result = guardedRun("api", "--paginate", "repos/" + repo + "/releases?per_page=100",
      "--jq", '.[] | select(.tag_name == "' + tag + '") | {id, tag_name, draft, assets: [.assets[] | {name, digest}]}');
    const lines = result.trim() ? result.trim().split(/\r?\n/) : [];
    assert.ok(lines.length <= 1, "Duplicate drafts for " + tag);
    if (!lines.length) return undefined;
    const state = JSON.parse(lines[0]);
    assert.equal(state.tag_name, tag, "Release tag changed");
    assert.equal(typeof state.draft, "boolean", "Unknown release state");
    assert.ok(Array.isArray(state.assets), "Unknown release assets");
    const names = state.assets.map(asset => asset.name);
    assert.equal(new Set(names).size, names.length, "Duplicate asset names");
    return state;
  }

  function lookupById(id) {
    const result = guardedRun("api", "repos/" + repo + "/releases/" + id,
      "--jq", "{id, tag_name, draft, assets: [.assets[] | {name, digest}]}");
    if (!result.trim()) return undefined;
    const state = JSON.parse(result);
    assert.equal(state.tag_name, tag, "Release tag changed");
    assert.equal(typeof state.draft, "boolean", "Unknown release state");
    return state;
  }

  function waitForRelease(id) {
    for (let attempt = 0; attempt <= lookupDelaysMs.length; attempt++) {
      const state = id ? lookupById(id) ?? lookup() : lookup();
      if (state) return state;
      if (attempt < lookupDelaysMs.length) sleep(lookupDelaysMs[attempt]);
    }
    return undefined;
  }

  if (command === "prepare") {
    let state = lookup();
    if (!state) {
      let createdId;
      let createError;
      try {
        const created = request("create", "--draft", "--title", "Ablebase " + tag,
          "--notes-file", ".github/release-notes.md");
        if (created && created.trim().startsWith("{")) {
          const parsed = JSON.parse(created);
          createdId = parsed.id;
          if (parsed.tagName || parsed.tag_name) {
            assert.equal(parsed.tagName || parsed.tag_name, tag, "Release tag changed");
          }
        }
      } catch (error) {
        createError = error;
      }
      state = waitForRelease(createdId);
      if (!state && createError) throw createError;
    }
    assert.ok(state, "Release missing after preparation");
    return "draft=" + state.draft;
  }

  if (command === "guard") {
    assert.equal(lookup()?.draft, true, "Upload refused. Expected an existing draft.");
    return "Draft confirmed";
  }

  const mode = command === "dry-run" ? "verify" : command;
  assert.ok(["verify", "publish"].includes(mode), "Unknown release command");
  const dir = mkdtempSync(join(tmpdir(), "ablebase-release-"));
  try {
    const current = lookup();
    assert.ok(current, "Release missing");
    const expected = expectedDraftAssets(version);
    const present = new Set(current.assets.map(asset => asset.name));
    for (const name of expected) assert.ok(present.has(name), "Missing asset " + name);
    if (mode === "publish" && current.draft) {
      for (const name of present) {
        assert.ok(expected.includes(name), "Unexpected draft asset " + name);
      }
    }

    const downloads = [
      ...expected.filter(name => !name.endsWith(".sha256")),
      ...cliArchives(version).map(name => name + ".sha256"),
    ];
    guardedRun("release", "download", tag, "-R", repo, ...downloads.flatMap(name => ["-p", name]), "-D", dir);

    const assets = new Map(current.assets.map(a => [a.name, a.digest]));
    const read = name => readFileSync(join(dir, name), "utf8").trim();
    const platforms = {};
    for (const [platform, file] of Object.entries({
      "windows-x86_64": `Ablebase_${version}_x64-setup.exe`,
      "linux-x86_64": `Ablebase_${version}_amd64.AppImage`,
      "darwin-aarch64": "Ablebase_aarch64.app.tar.gz",
    })) {
      assert.ok(present.has(file) && present.has(file + ".sig"), "Missing signed installer for " + platform);
      const signature = read(file + ".sig");
      assert.ok(signature, "Empty signature for " + file);
      try {
        verifyMinisign(readFileSync(join(dir, file)), signature, pubkey);
      } catch (error) {
        throw new Error("Invalid signature for " + file + ": " + error.message);
      }
      platforms[platform] = {
        signature,
        url: "https://github.com/" + repo + "/releases/download/" + tag + "/" + encodeURIComponent(file),
      };
    }
    for (const file of [
      `Ablebase_${version}_x64_en-US.msi`,
      `Ablebase_${version}_amd64.deb`,
    ]) {
      const signature = read(file + ".sig");
      assert.ok(signature, "Empty signature for " + file);
      try {
        verifyMinisign(readFileSync(join(dir, file)), signature, pubkey);
      } catch (error) {
        throw new Error("Invalid signature for " + file + ": " + error.message);
      }
    }
    const sums = cliArchives(version).map(file => {
      const line = read(file + ".sha256");
      const [hash, name, extra] = line.split(/\s+/);
      assert.equal(extra, undefined, "Expected one checksum per file");
      assert.equal(name, file);
      assert.match(hash, /^[a-f0-9]{64}$/);
      assert.equal(assets.get(file), "sha256:" + hash, "Archive digest mismatch for " + file);
      return hash + "  " + file;
    }).join("\n") + "\n";
    const manifest = { version, notes: "Ablebase " + tag, pub_date: new Date().toISOString(), platforms };

    if (command === "publish" && current.draft) {
      const latest = join(dir, "latest.json");
      const checksums = join(dir, "SHA256SUMS.txt");
      writeFileSync(latest, JSON.stringify(manifest, null, 2) + "\n");
      writeFileSync(checksums, sums);
      request("upload", latest, checksums, "--clobber");
      const uploaded = lookup();
      assert.ok(uploaded?.assets.some(asset => asset.name === "latest.json"), "Uploaded manifest missing");
      const draftDir = join(dir, "draft");
      request("download", "-p", "latest.json", "-D", draftDir);
      const draftManifest = JSON.parse(readFileSync(join(draftDir, "latest.json"), "utf8"));
      assert.equal(draftManifest.version, version, "Draft manifest version mismatch");
      try {
        request("edit", "--draft=false");
      } catch (error) {
        // A failed PATCH response can arrive after publication took effect.
        console.warn("Publication returned an error. Checking GitHub before proceeding.", error.message);
        if (lookup()?.draft !== false) throw error;
      }
    }

    if (command === "dry-run" && current.draft) {
      return "Dry run verified draft " + tag;
    }

    assert.equal(lookup()?.draft, false, "Release is not public");
    const live = join(dir, "live");
    guardedRun("release", "download", tag, "-R", repo, "-p", "latest.json", "-p", "SHA256SUMS.txt", "-D", live);
    assert.equal(readFileSync(join(live, "SHA256SUMS.txt"), "utf8"), sums);
    const actual = JSON.parse(readFileSync(join(live, "latest.json"), "utf8"));
    assert.ok(Number.isFinite(Date.parse(actual.pub_date)), "Invalid publication date");
    assert.deepEqual(actual, { ...manifest, pub_date: actual.pub_date });
    if (!tag.includes("-")) {
      const latestTag = guardedRun("api", "repos/" + repo + "/releases/latest", "--jq", ".tag_name").trim();
      assert.equal(latestTag, tag, "Stable latest endpoint does not point at " + tag);
    }
    return command === "dry-run" ? "Dry run verified " + tag : "Verified " + tag;
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}

if (resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  console.log(release(process.argv[2], process.argv[3]));
}
