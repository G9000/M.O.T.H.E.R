import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { snapshotAssets, changedAssets } from './asset-freshness.mjs';

const assets = fileURLToPath(new URL('../../assets/garden-explorer/', import.meta.url));
const before = snapshotAssets(assets);
const build = spawnSync(process.execPath, [fileURLToPath(new URL('./build.mjs', import.meta.url))], {stdio: 'inherit'});
if (build.error) throw build.error;
if (build.status !== 0) process.exit(build.status ?? 1);
const changes = changedAssets(before, snapshotAssets(assets));
if (changes.length) {
  console.error('Embedded Garden assets were stale:\n' + changes.join('\n'));
  console.error('The build refreshed assets/garden-explorer. Review and commit those files with the source change.');
  process.exitCode = 1;
} else {
  console.log('Embedded Garden assets match the source build.');
}
