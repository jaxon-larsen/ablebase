// Temporary development checks until the normal release suite covers the cutover.
import { spawnSync } from 'node:child_process';
import { statfsSync } from 'node:fs';

function run(command) {
  console.log('>', command);
  const [program, ...args] = command.split(' ');
  const result = spawnSync(program, args, { stdio: 'inherit' });
  if (result.error) throw result.error;
  if (result.status !== 0) process.exit(result.status ?? 1);
}

const focused = process.argv[2] === '--focused';
if (process.argv.length > (focused ? 3 : 2)) throw Error('Usage: node scripts/check-cutover.mjs [--focused]');
if (process.platform === 'win32') {
  const { bavail, bsize } = statfsSync('C:/');
  console.log(`C: ${(bavail * bsize / 2 ** 30).toFixed(1)} GiB free`);
  process.env.CARGO_PROFILE_TEST_DEBUG ??= '0';
}
const tests = '--quiet --test editing --test generation --test cutover';
if (focused) {
  run('cargo test --locked -j 4 -p ablebase-cli ' + tests);
} else {
  run('node scripts/check-docs.mjs');
  run('git diff --check HEAD');
  run('cargo fmt --all -- --check');
  run('cargo clippy --locked --profile test -j 4 --workspace --lib --tests --no-deps -- -D warnings');
  run('cargo test --locked -j 4 --workspace --lib ' + tests +
    ' --test export_inspection --test builder_flow --test embedding_contract' +
    ' --test automation_loop --test pack_snapshots');
}
