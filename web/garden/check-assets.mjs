import { buildGarden } from './build.mjs';

const changes = await buildGarden();
if (changes.length) {
  console.error('Embedded Garden assets were stale:\n' + changes.join('\n'));
  console.error('The build refreshed assets/garden-explorer. Review and commit those files with the source change.');
  process.exitCode = 1;
} else {
  console.log('Embedded Garden assets match the source build.');
}
