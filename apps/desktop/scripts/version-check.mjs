#!/usr/bin/env node
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const root = path.resolve(here, "../../..");

const cargoPath = path.join(root, "Cargo.toml");
const pkgPath = path.join(root, "apps/desktop/package.json");
const lockPath = path.join(root, "apps/desktop/package-lock.json");
const tauriPath = path.join(root, "apps/desktop/src-tauri/tauri.conf.json");

const SEMVER_RE = /^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?(?:\+[0-9A-Za-z.-]+)?$/;

function parseCargoVersion(text) {
  const m = text.match(/\[workspace\.package\][\s\S]*?^version\s*=\s*"([^"]+)"/m);
  if (!m) {
    throw new Error(`Could not find [workspace.package].version in ${cargoPath}`);
  }
  return m[1];
}

function readVersions() {
  const cargo = parseCargoVersion(fs.readFileSync(cargoPath, "utf8"));
  const pkg = JSON.parse(fs.readFileSync(pkgPath, "utf8")).version;
  const lock = JSON.parse(fs.readFileSync(lockPath, "utf8"));
  const tauri = JSON.parse(fs.readFileSync(tauriPath, "utf8")).version;
  return {
    cargo,
    pkg,
    lockTop: lock.version,
    lockRoot: lock.packages?.[""]?.version,
    tauri,
  };
}

function setVersions(nextVersion) {
  if (!SEMVER_RE.test(nextVersion)) {
    throw new Error(`Invalid semver version '${nextVersion}'`);
  }

  const cargoText = fs.readFileSync(cargoPath, "utf8");
  const updatedCargo = cargoText.replace(
    /(\[workspace\.package\][\s\S]*?^version\s*=\s*")[^"]+(")/m,
    `$1${nextVersion}$2`,
  );
  if (updatedCargo === cargoText) {
    parseCargoVersion(cargoText);
  }
  fs.writeFileSync(cargoPath, updatedCargo);

  for (const file of [pkgPath, tauriPath]) {
    const raw = fs.readFileSync(file, "utf8");
    const eol = raw.includes("\r\n") ? "\r\n" : "\n";
    const json = JSON.parse(raw);
    json.version = nextVersion;
    fs.writeFileSync(file, JSON.stringify(json, null, 2).replace(/\n/g, eol) + eol);
  }

  const lockRaw = fs.readFileSync(lockPath, "utf8");
  const lockEol = lockRaw.includes("\r\n") ? "\r\n" : "\n";
  const lock = JSON.parse(lockRaw);
  lock.version = nextVersion;
  if (lock.packages?.[""]) {
    lock.packages[""].version = nextVersion;
  }
  fs.writeFileSync(lockPath, JSON.stringify(lock, null, 2).replace(/\n/g, lockEol) + lockEol);
}

function main() {
  const args = process.argv.slice(2);
  let tag = null;
  let setTarget = null;

  for (let i = 0; i < args.length; i += 1) {
    if (args[i] === "--tag") {
      tag = args[++i] ?? "";
    } else if (args[i] === "--set") {
      setTarget = args[++i] ?? "";
    } else {
      console.error(`Unknown argument: ${args[i]}`);
      process.exit(2);
    }
  }

  if (setTarget !== null) {
    setVersions(setTarget.replace(/^v/, ""));
    console.log(`Updated workspace versions to ${setTarget.replace(/^v/, "")}`);
    return;
  }

  const versions = readVersions();
  const values = Object.entries(versions);
  const canonical = versions.cargo;

  if (!SEMVER_RE.test(canonical)) {
    console.error(`Invalid Cargo workspace version '${canonical}'`);
    process.exit(1);
  }

  const mismatches = values.filter(([, v]) => v !== canonical);
  if (mismatches.length > 0) {
    console.error("Version mismatch across manifests:");
    for (const [label, v] of values) {
      console.error(`  ${label}: ${v}`);
    }
    process.exit(1);
  }

  if (tag !== null) {
    const normalizedTag = tag.replace(/^refs\/tags\//, "").replace(/^v/, "");
    if (!SEMVER_RE.test(normalizedTag)) {
      console.error(`Release tag '${tag}' is not a valid vX.Y.Z semver tag`);
      process.exit(1);
    }
    if (normalizedTag !== canonical) {
      console.error(`Release tag version '${normalizedTag}' does not match manifest version '${canonical}'`);
      process.exit(1);
    }
  }

  console.log(`Versions aligned: ${canonical}`);
}

main();
