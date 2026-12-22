// Run the actual previous release on synthetic data, with isolated host state.
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import {
  copyFileSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync,
  renameSync,
  readdirSync,
} from "node:fs";
import { join, resolve } from "node:path";

const [cli, reader] = process.argv.slice(2).map((p) => resolve(p));
const root = resolve(import.meta.dirname, "../dogfood");
mkdirSync(root, { recursive: true });
const dir = mkdtempSync(join(root, "recovery-test-"));
const env = {
  ...process.env,
  ABLEBASE_LEXICAL_ONLY: "1",
  APPDATA: dir,
  LOCALAPPDATA: dir,
  XDG_DATA_HOME: dir,
  XDG_CONFIG_HOME: dir,
  HOME: dir,
};
delete env.ABLEBASE_DB;
const source = join(dir, "library.db");
const digest = (p) =>
  createHash("sha256").update(readFileSync(p)).digest("hex");
function run(bin, db, command, params = {}, error = false) {
  const args = db ? ["--db", db, "json"] : ["json"];
  const r = spawnSync(bin, args, {
    cwd: dir,
    env,
    encoding: "utf8",
    input: JSON.stringify({
      schema_version: bin === cli ? 3 : 2,
      command,
      params,
    }),
  });
  assert.ifError(r.error);
  const reply = JSON.parse(r.stdout);
  assert.equal(
    reply.ok,
    !error,
    JSON.stringify({ command, error: reply.error }),
  );
  return reply.result ?? reply.error;
}
const api = (...args) => run(cli, ...args);
const old = (command, params) => run(reader, source, command, params);
try {
  old("entity.upsert", {
    kind: "experience",
    entity: {
      id: "experience/demo",
      title: "Analyst",
      organization: "Example",
    },
  });
  old("entity.upsert", {
    kind: "bullet",
    entity: {
      id: "experience/demo:0",
      entity_id: "experience/demo",
      entity_kind: "experience",
      position: 0,
      text: "Prepared reports",
    },
  });
  const { selection_id } = old("resume.build", {
    general: true,
    starter: "professional",
    page_target: 1,
  });
  const before = digest(source);
  const preview = api(source, "library.upgrade", { reader });
  assert.equal(preview.drafts, 1);
  assert.ok(!existsSync(preview.destination));
  assert.equal(digest(source), before);
  console.log("Verified read-only preview");
  const probe = join(dir, "disposable.db");
  copyFileSync(source, probe); // closed synthetic fixture with no live WAL
  assert.ok(
    JSON.stringify(
      run(reader, probe, "selection.get", { id: selection_id }),
    ).includes(selection_id),
  );
  console.log("Opened previous draft on disposable copy");
  const { destination, preview_id } = preview;
  const apply = { destination, reader, preview_id, confirm: true };
  for (const input of [undefined, join(dir, "bad"), join(dir, "wrong")]) {
    if (input === join(dir, "bad")) copyFileSync(reader, input); // missing runtime
    if (input === join(dir, "wrong")) writeFileSync(input, "wrong digest");
    const check = api(source, "library.upgrade", { reader: input });
    api(
      source,
      "library.upgrade",
      { reader: input, preview_id: check.preview_id, confirm: true },
      true,
    );
    assert.ok(!existsSync(destination));
  }
  writeFileSync(destination, "occupied");
  api(source, "library.upgrade", apply, true);
  assert.equal(readFileSync(destination, "utf8"), "occupied");
  renameSync(destination, join(dir, "occupied"));
  const result = api(source, "library.upgrade", apply);
  assert.equal(result.status, "activated");
  assert.equal(digest(source), before);
  const backup = join(result.recovery_dir, "source.db");
  const copy = join(dir, "read.db");
  copyFileSync(backup, copy);
  const saved = run(result.reader, copy, "selection.get", { id: selection_id });
  assert.ok(JSON.stringify(saved).includes(selection_id));
  assert.equal(digest(backup), result.source_sha256);
  assert.equal(api(null, "library.info").db_path, destination);
  assert.equal(api(source, "library.info").converted_to, destination);
  assert.ok(
    api(source, "library.open", {}, true).message.includes(destination),
  );
  assert.equal(
    api(source, "library.upgrade", apply).status,
    "already_activated",
  );
  console.log("Verified activation, recovery and path precedence");
  const savedId = api(destination, "resume.create", {
    label: "Keep me",
  }).resume_id;
  assert.equal(
    api(source, "library.upgrade", apply).status,
    "already_activated",
  );
  assert.ok(api(null, "resume.get", { resume_id: savedId }));
  const zip = join(dir, "full.zip");
  api(destination, "library.backup", { path: zip });
  const fresh = join(dir, "restore.db");
  api(fresh, "library.create");
  const replace = { mode: "replace", path: zip };
  const plan = api(fresh, "library.restore", replace);
  assert.equal(plan.format_version, 3);
  const restored = api(fresh, "library.restore", {
    ...replace,
    preview_id: plan.preview_id,
    confirm: true,
  });
  assert.ok(existsSync(restored.backup));
  assert.ok(api(fresh, "resume.get", { resume_id: savedId }));
  console.log("Verified full restore and destination backup");
  const {reader:retained}=api(null,"library.retain_reader",{reader});
  assert.equal(digest(retained),digest(reader));
  const state=join(retained,"..","..","..","state.json");
  const host=JSON.parse(readFileSync(state,"utf8"));
  host.unrelated="keep";
  writeFileSync(state,JSON.stringify(host));
  const next=join(dir,"second.db");
  copyFileSync(source,next);
  const stale=api(next,"library.upgrade");
  assert.equal(stale.reader,retained);
  const change=title=>run(reader,next,"entity.upsert",{kind:"experience",entity:{id:"experience/demo",title,organization:"Example"}});
  change("Updated");
  api(next,"library.upgrade",{preview_id:stale.preview_id,confirm:true},true);
  assert.ok(!existsSync(stale.destination));
  const second=api(next,"library.upgrade");
  const dirs=()=>readdirSync(dir).filter(name=>name.startsWith(".ablebase-recovery-"));
  const previous=dirs();
  const lock=join(state,"..","state.lock");
  if (existsSync(lock)) renameSync(lock,lock+".old");
  mkdirSync(lock);
  api(next,"library.upgrade",{preview_id:second.preview_id,confirm:true},true);
  assert.ok(existsSync(second.destination));
  assert.equal(api(null,"library.info").db_path,destination);
  rmSync(lock,{recursive:true});
  const kit=dirs().find(name=>!previous.includes(name));
  assert.ok(kit);
  const finish={destination:second.destination,recovery_dir:join(dir,kit)};
  const original=readFileSync(next);
  change("Another change");
  api(next,"library.upgrade",finish,true);
  writeFileSync(next,original);
  const published=readFileSync(second.destination);
  api(second.destination,"resume.create",{label:"Changed"});
  api(next,"library.upgrade",finish,true);
  writeFileSync(second.destination,published);
  const retry=api(next,"library.upgrade",finish);
  api(next,"library.upgrade",{...finish,preview_id:retry.preview_id,confirm:true});
  assert.equal(api(null,"library.info").db_path,second.destination);
  assert.equal(JSON.parse(readFileSync(state,"utf8")).unrelated,"keep");
  env.ABLEBASE_DB=next;
  assert.equal(api(null,"library.info").requires_upgrade,true);
  delete env.ABLEBASE_DB;
  renameSync(second.destination,second.destination+".moved");
  api(null,"library.info",{},true);
  writeFileSync(state,"{");
  api(null,"library.info",{},true);
  assert.equal(api(destination,"library.info").schema_version,"10");
  console.log("Verified retained reader, interruption recovery, stale inputs and failed discovery");
} catch (e) {
  console.error("Recovery test diagnostics in", dir);
  throw e;
}
rmSync(dir, { recursive: true, force: true });
