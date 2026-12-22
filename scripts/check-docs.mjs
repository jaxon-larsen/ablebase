// Check local inline Markdown links in the working tree, including new guides.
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
