// Shared by the release jobs. The verify command never writes to GitHub.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const repo = "jaxon-larsen/ablebase-releases";
const archives = [
  "ablebase-cli-linux-x86_64.tar.gz",
  "ablebase-cli-macos.tar.gz",
  "ablebase-cli-windows-x86_64.zip",
];

function gh(...args) {
  return execFileSync("gh", args, { encoding: "utf8", stdio: ["ignore", "pipe", "inherit"] });
}

export function release(command, tag, run = gh) {
  assert.match(tag, /^v\d+\.\d+\.\d+(?:-[\w.-]+)?(?:\+[\w.-]+)?$/);
  const version = tag.slice(1);
  const request = (verb, ...args) => run("release", verb, tag, "-R", repo, ...args);

  // Listing includes drafts for the release token. Only a successful empty
  // lookup means "absent". A transport or permissions error must stop the job.
  function lookup() {
    const result = run("api", "--paginate", "repos/" + repo + "/releases?per_page=100",
      "--jq", '.[] | select(.tag_name == "' + tag + '") | {draft, assets: [.assets[] | {name, digest}]}');
    if (!result.trim()) return undefined;
    const state = JSON.parse(result);
    assert.equal(typeof state.draft, "boolean", "Unknown release state");
    return state;
  }

  if (command === "prepare") {
    let state = lookup();
    if (!state) {
      request("create", "--draft", "--title", "Ablebase " + tag,
        "--notes-file", ".github/release-notes.md");
      state = lookup();
    }
    assert.ok(state, "Release missing after preparation");
    return "draft=" + state.draft;
  }

  if (command === "guard") {
    assert.equal(lookup()?.draft, true, "Upload refused. Expected an existing draft.");
    return "Draft confirmed";
  }

  assert.ok(["verify", "publish"].includes(command), "Unknown release command");
  const dir = mkdtempSync(join(tmpdir(), "ablebase-release-"));
  try {
    request("download", "-p", "*.sig", "-p", "*.sha256", "-D", dir);
    const current = lookup();
    assert.ok(current, "Release missing");
    const assets = new Map(current.assets.map(a => [a.name, a.digest]));
    const read = name => readFileSync(join(dir, name), "utf8").trim();
    const platforms = {};
    for (const [platform, suffixes] of Object.entries({
      "windows-x86_64": ["-setup.exe", ".msi"],
      "linux-x86_64": [".AppImage"],
      "darwin-aarch64": [".app.tar.gz"],
    })) {
      const file = suffixes.map(s => [...assets.keys()].find(name =>
        name.endsWith(s) && assets.has(name + ".sig"))).find(Boolean);
      assert.ok(file, "Missing signed installer for " + platform);
      const signature = read(file + ".sig");
      assert.ok(signature, "Empty signature for " + file);
      platforms[platform] = {
        signature,
        url: "https://github.com/" + repo + "/releases/download/" + tag + "/" + encodeURIComponent(file),
      };
    }
    const sums = archives.map(file => {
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
      try {
        request("edit", "--draft=false");
      } catch (error) {
        // A failed PATCH response can arrive after publication took effect.
        console.warn("Publication returned an error. Checking GitHub before proceeding.", error.message);
        if (lookup()?.draft !== false) throw error;
      }
    }

    assert.equal(lookup()?.draft, false, "Release is not public");
    const live = join(dir, "live");
    request("download", "-p", "latest.json", "-p", "SHA256SUMS.txt", "-D", live);
    assert.equal(readFileSync(join(live, "SHA256SUMS.txt"), "utf8"), sums);
    const actual = JSON.parse(readFileSync(join(live, "latest.json"), "utf8"));
    assert.ok(Number.isFinite(Date.parse(actual.pub_date)), "Invalid publication date");
    assert.deepEqual(actual, { ...manifest, pub_date: actual.pub_date });
    return "Verified " + tag;
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}

if (resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  console.log(release(process.argv[2], process.argv[3]));
}
