// Check local inline Markdown links and API command contract parity.
import { execFileSync } from 'node:child_process';
import { existsSync, readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';

const paths = execFileSync('git', ['ls-files', '-coz', '--exclude-standard', '--', '*.md'],
  { encoding: 'utf8' }).split('\0').filter(file => file && existsSync(file));
const docs = new Map();
for (const file of paths) {
  const lines = readFileSync(file, 'utf8').split(/\r?\n/);
  const anchors = new Set();
  let fence;
  for (const [i, line] of lines.entries()) {
    const marker = line.match(/^\s*(`{3,}|~{3,})/)?.[1];
    if (marker || fence) {
      if (!fence) fence = marker;
      else if (marker?.startsWith(fence)) fence = undefined;
      lines[i] = '';
      continue;
    }
    const heading = line.match(/^#{1,6}\s+(.+)/)?.[1];
    if (heading) {
      const slug = heading.trim().toLowerCase().replace(/[^\p{L}\p{N}_ -]/gu, '').replaceAll(' ', '-');
      let id = slug;
      for (let n = 1; anchors.has(id); n++) id = slug + '-' + n;
      anchors.add(id);
    }
    for (const match of line.matchAll(/<a\s+(?:id|name)=["']([^"']+)["']/gi)) anchors.add(match[1]);
  }
  docs.set(resolve(file), { file, lines, anchors });
}

let count = 0;
for (const { file, lines } of docs.values()) {
  for (const [i, line] of lines.entries()) {
    for (const [, href] of line.matchAll(/\]\(([^\s)]+)\)/g)) {
      if (/^(?:[a-z][\w+.-]*:|\/\/)/i.test(href)) continue;
      const [path, fragment] = href.split('#');
      const target = path ? resolve(dirname(file), decodeURIComponent(path)) : resolve(file);
      const anchors = docs.get(target)?.anchors;
      if (!existsSync(target) || (fragment && anchors && !anchors.has(decodeURIComponent(fragment)))) {
        console.error(`${file}:${i + 1} broken link ${href}`);
        process.exitCode = 1;
      }
      count++;
    }
  }
}
console.log(`Checked ${count} local links in ${docs.size} Markdown files`);

function compareCommands(label, actual, expected) {
  const missing = [...expected].filter(c => !actual.has(c)).sort();
  const unexpected = [...actual].filter(c => !expected.has(c)).sort();
  if (missing.length || unexpected.length) {
    if (missing.length) console.error(`${label} missing commands: ${missing.join(', ')}`);
    if (unexpected.length) console.error(`${label} unexpected commands: ${unexpected.join(', ')}`);
    process.exitCode = 1;
  }
}

const dispatchSrc = readFileSync('crates/ablebase-build/src/dispatch.rs', 'utf8');
const dispatchEnum = dispatchSrc.match(/enum ApiCommand \{([\s\S]*?)\n\}/)?.[1] ?? '';
const dispatcherCommands = new Set(
  [...dispatchEnum.matchAll(/#\[serde\(rename = "([^"]+)"\)\]/g)].map(m => m[1]),
);
if (dispatcherCommands.size === 0) {
  console.error('Could not parse ApiCommand variants from crates/ablebase-build/src/dispatch.rs');
  process.exitCode = 1;
}

const cliSrc = readFileSync('crates/ablebase-cli/src/main.rs', 'utf8');
const helpBlock = cliSrc.match(/long_about = r#"Example:[^\n]*\n\n([^"]+)"#/)?.[1] ?? '';
const helpCommands = new Set(helpBlock.trim().split(/\s+/).filter(Boolean));
compareCommands('CLI json help', helpCommands, dispatcherCommands);

const contractSrc = readFileSync('docs/architecture-cutover.md', 'utf8');
const contractSection = contractSrc.match(/### CLI and JSON contract[\s\S]*?(\| Command group \|[\s\S]*?)\r?\n\r?\n/)?.[1] ?? '';
const docCommands = new Set();
for (const line of contractSection.split(/\r?\n/).slice(2)) {
  const cols = line.split('|').map(s => s.trim());
  if (cols.length < 3) continue;
  const group = cols[1].replaceAll('`', '');
  const ops = [...cols[2].matchAll(/`([^`]+)`/g)].map(m => m[1]);
  for (const op of ops) docCommands.add(`${group}.${op}`);
}
compareCommands('docs/architecture-cutover.md command table', docCommands, dispatcherCommands);
console.log(`Checked ${dispatcherCommands.size} API commands across dispatcher, CLI help, and contract table`);
