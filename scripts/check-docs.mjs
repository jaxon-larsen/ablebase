// Check local inline Markdown links and API command contract parity.
import { execFileSync } from 'node:child_process';
import { existsSync, readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { dirname, relative, resolve, sep } from 'node:path';
import { parseArgs } from 'node:util';

const { values: options } = parseArgs({ options: {
  tracked: { type: 'boolean' }, verify: { type: 'boolean' }, 'expect-head': { type: 'string' },
} });
const head = () => execFileSync('git', ['rev-parse', 'HEAD'], { encoding: 'utf8' }).trim();
const start = options.verify || options['expect-head'] ? head() : null;
if (start) console.log('Checking working tree at HEAD ' + start);

const trackedList = execFileSync('git', ['ls-files', '-z'], { encoding: 'utf8' })
  .split('\0')
  .filter(Boolean)
  .map(file => resolve(file));
const tracked = new Set(trackedList);
const isTracked = target =>
  tracked.has(target) || trackedList.some(file => file.startsWith(target + sep));
const strictTracked = options.tracked || options.verify || Boolean(process.env.CI);

// Use Desktop's TypeScript scanner only for the post-install verification.
// Inspect the index too, so an unstaged fix cannot conceal a broken staged import.
if (options.verify) {
  const ts = createRequire(new URL('../apps/desktop/package.json', import.meta.url))('typescript');
  const changed = new Set(execFileSync('git', ['diff', '--name-only', '--no-renames', '-z'],
    { encoding: 'utf8' }).split('\0').filter(Boolean).map(file => resolve(file)));
  let imports = 0;
  function checkSource(file, source, staged) {
    if (file.endsWith('.svelte')) {
      const uncommented = source.replace(/<!--[\s\S]*?-->/g, '');
      source = [...uncommented.matchAll(/<script\b[^>]*>([\s\S]*?)<\/script>/g)].map(m => m[1]).join('\n');
    }
    for (const { fileName: spec } of ts.preProcessFile(source, true, true).importedFiles) {
      if (!/^(?:\.{1,2}|\$lib)\//.test(spec) || spec === './$types') continue;
      const path = spec.split(/[?#]/, 1)[0];
      const base = path.startsWith('$lib/') ? resolve('apps/desktop/src/lib', path.slice(5))
        : resolve(dirname(file), path);
      const candidates = [base, ...['.ts', '.js', '.mjs', '.json'].flatMap(ext =>
        [base + ext, resolve(base, 'index' + ext)])];
      if (base.endsWith('.js')) candidates.push(base.slice(0, -3) + '.ts');
      imports++;
      if (!candidates.some(path => tracked.has(path) && (staged || existsSync(path)))) {
        console.error(`${relative('.', file)} (${staged ? 'index' : 'working tree'}): missing or untracked local import ${spec}`);
        process.exitCode = 1;
      }
    }
  }
  for (const file of trackedList.filter(path => /\.(?:[cm]?[jt]s|svelte)$/.test(path))) {
    if (existsSync(file)) checkSource(file, readFileSync(file, 'utf8'), false);
    if (changed.has(file)) {
      const path = relative('.', file).split(sep).join('/');
      checkSource(file, execFileSync('git', ['show', ':' + path], { encoding: 'utf8' }), true);
    }
  }
  console.log(`Checked ${imports} local imports`);
  execFileSync('git', ['diff', '--cached', '--check'], { stdio: 'inherit' });
}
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
      } else if (path && tracked.has(resolve(file)) && !isTracked(target)) {
        const msg = `${file}:${i + 1} tracked doc links to untracked target ${href}`;
        if (strictTracked) {
          console.error(msg);
          process.exitCode = 1;
        } else {
          console.warn(`warning: ${msg}`);
        }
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

// Check Desktop TypeScript API Replies parity (allowlist host-wrapped or CLI-only commands).
const apiSrc = readFileSync('apps/desktop/src/lib/api.ts', 'utf8');
const repliesBlock = apiSrc.match(/type Replies = \{([\s\S]*?)\r?\n\}/)?.[1] ?? '';
const apiCommands = new Set(
  [...repliesBlock.matchAll(/^\s{2}"([a-z]+\.[a-z_]+)":/gm)].map(m => m[1]),
);
for (const rec of apiSrc.matchAll(/Record<\s*([\s\S]*?),/g)) {
  for (const m of rec[1].matchAll(/"([a-z]+\.[a-z_]+)"/g)) apiCommands.add(m[1]);
}
const apiAllowlist = new Set(['library.create', 'library.open', 'resume.score', 'template.get']);
const expectedApiCommands = new Set([...dispatcherCommands].filter(c => !apiAllowlist.has(c)));
compareCommands('apps/desktop/src/lib/api.ts Replies', apiCommands, expectedApiCommands);
console.log(`Checked ${dispatcherCommands.size} API commands across dispatcher, CLI help, contract table, and Desktop api.ts`);

if (start) {
  const end = head();
  const expected = options['expect-head'] ?? start;
  if (end !== start || start !== expected) {
    console.error(`HEAD changed during verification (expected ${expected}, started ${start}, ended ${end}). Review the diff and rerun affected checks.`);
    process.exitCode = 1;
  }
}
