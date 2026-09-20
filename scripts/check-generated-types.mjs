/**
 * Regenerates the ts-rs bindings and fails if the committed files in
 * `src/types/generated/` drifted from the Rust wire types. Requires `dist/`
 * for the src-tauri test target (run `npm run build` once).
 */
import { spawnSync } from 'node:child_process';

const test = spawnSync('cargo', ['test', '--workspace', 'export_bindings', '--quiet'], {
  stdio: 'inherit',
});
if (test.status !== 0) {
  process.exit(test.status ?? 1);
}

const status = spawnSync('git', ['status', '--porcelain', '--', 'src/types/generated/'], {
  encoding: 'utf8',
});
if (status.status !== 0) {
  process.stderr.write(status.stderr);
  process.exit(status.status ?? 1);
}
if (status.stdout.trim()) {
  console.error('src/types/generated/ is stale — run `npm run types:generate` and commit the result:');
  console.error(status.stdout);
  process.exit(1);
}
console.log('src/types/generated/ is in sync with the Rust wire types.');
