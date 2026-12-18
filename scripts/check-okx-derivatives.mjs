// Explicit opt-in only. Exercise the same Rust decoder and paging logic as the app.
import { spawnSync } from 'node:child_process';

const check = spawnSync('cargo', [
  'test', '--locked', '--manifest-path', 'src-tauri/Cargo.toml',
  '--features', 'custom-protocol', '--bin', 'crypto-coin-tool',
  'derivatives::tests::smoke_', '--', '--ignored', '--nocapture',
], {
  cwd: new URL('../', import.meta.url),
  stdio: 'inherit',
});
if (check.error) throw check.error;
process.exitCode = check.status ?? 1;
