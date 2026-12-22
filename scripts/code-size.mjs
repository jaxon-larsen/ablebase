// A working-tree baseline includes work that has not been added to Git yet.
import { execFileSync, spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';

const mode = process.argv[2];
if (process.argv.length > 3 || (mode && !['--save', '--compare'].includes(mode))) {
  throw Error('Usage: node scripts/code-size.mjs [--save | --compare]');
}
const baseline = 'dogfood/code-size.json';
const before = mode === '--compare' ? JSON.parse(readFileSync(baseline, 'utf8')) : {};
const files = execFileSync('git', ['ls-files', '-coz', '--exclude-standard'], { encoding: 'utf8' });
const current = {};
for (const file of files.split('\0')) {
  if (!/\.(rs|sql|ts|svelte|mjs|js|md)$/.test(file) || !existsSync(file)) continue;
  current[file] = readFileSync(file, 'utf8').replaceAll('\r\n', '\n');
}
if (mode === '--save') {
  mkdirSync('dogfood', { recursive: true });
  writeFileSync(baseline, JSON.stringify(current), { flag: 'wx' });
  console.log('Saved', baseline);
}

function group(file) {
  if (/\/(gen|generated)\/|\.generated\./.test(file)) return 'generated';
  if (file.endsWith('.md')) return 'docs';
  if (/\/tests?\/|(?:[._]tests?|\/tests?)\./.test(file)) return 'tests';
  if (file.includes('scripts/')) return 'tooling';
  return file.match(/^(?:crates|apps)\/[^/]+/)?.[0] ?? 'other';
}

const lines = text => text ? text.split('\n').length - Number(text.endsWith('\n')) : 0;
const empty = () => ({ lines: 0, added: 0, deleted: 0, net: 0 });
const totals = { tests: empty(), generated: empty(), docs: empty(), tooling: empty() };
for (const file of new Set([...Object.keys(current), ...Object.keys(before)])) {
  const row = totals[group(file)] ??= empty();
  const text = current[file] ?? '';
  const old = before[file] ?? '';
  row.lines += lines(text);
  if (mode !== '--compare' || text === old) continue;
  let added = lines(text), deleted = lines(old);
  if (text && old) {
    const diff = spawnSync('git', ['diff', '--no-index', '--numstat', '--ignore-cr-at-eol', '--', '-', file],
      { input: old, encoding: 'utf8' });
    if (diff.status !== 1) throw Error(diff.stderr || 'Cannot compare ' + file);
    [added, deleted] = diff.stdout.split('\t', 2).map(Number);
    if (!Number.isFinite(added + deleted)) throw Error('Expected text source in ' + file);
  }
  row.added += added;
  row.deleted += deleted;
  row.net += added - deleted;
}
const production = empty();
for (const [name, row] of Object.entries(totals)) {
  if (name.includes('/')) for (const key in row) production[key] += row[key];
}
console.table({ ...totals, production }, mode === '--compare' ? undefined : ['lines']);
