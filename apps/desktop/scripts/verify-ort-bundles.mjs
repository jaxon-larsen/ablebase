#!/usr/bin/env node
// Fail if a distributed desktop bundle does not contain the platform ONNX library.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { existsSync, mkdtempSync, readdirSync, rmSync, statSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { hostPlatform } from "./ort-runtime.mjs";

const mapped = hostPlatform();

function walk(dir, found = []) {
  if (!existsSync(dir)) return found;
  for (const name of readdirSync(dir)) {
    const path = join(dir, name);
    const stat = statSync(path);
    if (stat.isDirectory()) walk(path, found);
    else found.push(path);
  }
  return found;
}

function listing(command, args, options = {}) {
  return execFileSync(command, args, { encoding: "utf8", ...options });
}

function assertListed(label, text) {
  assert.match(text, new RegExp(mapped.lib.replace(/\./g, "\\.")), label + " is missing " + mapped.lib);
}

export function findMsiFileEntry(tableText, libName, expectedSize) {
  const entry = tableText
    .split(/\r?\n/)
    .map(line => line.split("\t"))
    .find(([, name]) => name && name.split("|").pop().toLowerCase() === libName.toLowerCase());
  assert.ok(entry, "MSI File table is missing " + libName + "\n" + tableText);
  const [cabKey, , fileSize] = entry;
  assert.equal(Number(fileSize), expectedSize, "MSI size mismatch for " + libName);
  return cabKey;
}

function msiFileTable(msiPath) {
  const script = [
    "$installer = New-Object -ComObject WindowsInstaller.Installer",
    "$db = $installer.OpenDatabase($env:ABLEBASE_MSI_PATH, 0)",
    "$view = $db.OpenView('SELECT File, FileName, FileSize FROM File')",
    "$view.Execute()",
    "while ($row = $view.Fetch()) { \"$($row.StringData(1))`t$($row.StringData(2))`t$($row.IntegerData(3))\" }",
  ].join("; ");
  return execFileSync("powershell", ["-NoProfile", "-Command", script], {
    encoding: "utf8",
    env: { ...process.env, ABLEBASE_MSI_PATH: msiPath },
  });
}

function main() {
  const roots = ["target", join("apps", "desktop", "src-tauri", "target")]
    .map(path => resolve(path))
    .filter(existsSync);
  assert.ok(roots.length, "No Cargo target directory found");

  const files = roots.flatMap(root => walk(join(root, "release", "bundle")));
  assert.ok(files.length, "No desktop bundles found");

  const resources = resolve("apps", "desktop", "src-tauri", "resources", mapped.lib);
  assert.ok(existsSync(resources), "Staged resource missing: " + resources);

  if (process.platform === "win32") {
    const setup = files.find(path => path.endsWith("-setup.exe"));
    const msi = files.find(path => path.endsWith(".msi"));
    assert.ok(setup, "NSIS installer missing");
    assert.ok(msi, "MSI installer missing");
    assertListed(setup, listing("7z", ["l", setup]));
    const cabKey = findMsiFileEntry(msiFileTable(msi), mapped.lib, statSync(resources).size);
    const msiContents = listing("7z", ["l", msi]);
    assert.ok(msiContents.includes(cabKey), msi + " CAB is missing key " + cabKey + " for " + mapped.lib + "\n" + msiContents);
  } else if (process.platform === "linux") {
    const deb = files.find(path => path.endsWith(".deb"));
    const appimage = files.find(path => path.endsWith(".AppImage"));
    assert.ok(deb, "deb bundle missing");
    assert.ok(appimage, "AppImage bundle missing");
    assertListed(deb, listing("dpkg-deb", ["-c", deb]));
    const extractDir = mkdtempSync(join(tmpdir(), "ablebase-appimage-"));
    try {
      listing(appimage, ["--appimage-extract"], { cwd: extractDir });
      assertListed(appimage, listing("find", [join(extractDir, "squashfs-root"), "-name", mapped.lib]));
    } finally {
      rmSync(extractDir, { recursive: true, force: true });
    }
  } else {
    const appTar = files.find(path => path.endsWith(".app.tar.gz"));
    const dmg = files.find(path => path.endsWith(".dmg"));
    assert.ok(appTar, "macOS updater archive missing");
    assert.ok(dmg, "dmg bundle missing");
    assertListed(appTar, listing("tar", ["-tzf", appTar]));
    const mount = mkdtempSync(join(tmpdir(), "ablebase-dmg-"));
    try {
      listing("hdiutil", ["attach", "-nobrowse", "-readonly", "-mountpoint", mount, dmg]);
      assertListed(dmg, listing("find", [mount, "-name", mapped.lib]));
    } finally {
      try { listing("hdiutil", ["detach", mount]); } catch { /* already detached */ }
      rmSync(mount, { recursive: true, force: true });
    }
  }

  console.log("Verified " + mapped.lib + " in desktop bundles");
}

if (resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  main();
}
