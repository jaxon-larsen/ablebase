import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { fileURLToPath } from "node:url";

export function seed(cli, db, options = {}) {
  const fixture = readFileSync(
    new URL("../fixtures/demo/seed.jsonl", import.meta.url),
    "utf8",
  );
  let parent;
  for (const line of fixture.trim().split(/\r?\n/)) {
    const request = JSON.parse(line);
    const bullet = request.params.parent_id === "$parent";
    if (bullet) request.params.parent_id = parent;
    const reply = JSON.parse(
      execFileSync(cli, ["--db", db, "json"], {
        ...options,
        input: JSON.stringify(request),
        encoding: "utf8",
      }),
    );
    if (!reply.ok) throw Error(reply.error.message);
    if (!bullet) parent = reply.result.entry_id;
  }
}

if (fileURLToPath(import.meta.url) === resolve(process.argv[1])) {
  if (process.argv.length !== 4)
    throw Error("Usage: node scripts/demo.mjs <cli> <new-db>");
  seed(resolve(process.argv[2]), resolve(process.argv[3]));
}
