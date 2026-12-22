// Verify the published v0.2.2 bytes before extracting or executing.
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { execFileSync } from "node:child_process";
import { basename, dirname, join } from "node:path";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { extractZip } from "../apps/desktop/scripts/ort-runtime.mjs";

const hashes = {
  "ablebase-cli-linux-x86_64.tar.gz": "bc9ddb8be4b9376e200fad63c46f34b778b4a1138a1637642dffcefcca67d358",
  "ablebase-cli-macos.tar.gz": "dcc8e239dbda3b460cfcc6ee50bb17d901908d99501c9715b17fc7ff8f9f758c",
  "ablebase-cli-windows-x86_64.zip": "686978984f66c79f1180f08302e5458253ad9ecfe39356391f3c7bfd5d96bac0"
};
const archive = process.argv[2];
const bytes = readFileSync(archive);
const hash = createHash("sha256").update(bytes).digest("hex");
assert.equal(hash,hashes[basename(archive)],"previous CLI checksum mismatch");
const name = "recovery-v0.2.2-" + basename(archive);
writeFileSync(name,bytes,{flag:"wx"});
writeFileSync(name+".sha256",hash+"  "+name+"\n",{flag:"wx"});
const dir=join(dirname(archive),"reader");
mkdirSync(dir,{mode:0o700});
if (archive.endsWith(".zip")) {
  extractZip(archive, dir);
} else {
  execFileSync("tar", ["-xf", archive, "-C", dir]);
}
