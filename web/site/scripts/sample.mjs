// Build the same offline sample as the Garden's standalone preview. The
// embedded owner application in assets/garden-explorer is never copied here.
import { execFileSync } from 'node:child_process';
import { copyFile, mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const garden = new URL('../../garden/', import.meta.url);
const output = new URL('../public/', import.meta.url);
const scratch = await mkdtemp(join(tmpdir(), 'mother-site-'));
try {
  const file = join(scratch, 'garden.html');
  execFileSync(process.execPath, ['sample.mjs', file], { cwd: garden, stdio: 'inherit' });
  const html = await readFile(file, 'utf8');
  if (!html.includes("connect-src 'none'") || !html.includes('The last ferry') || !html.includes('</body>')) {
    throw Error('Expected the network-disabled sample Garden.');
  }
  await mkdir(output, { recursive: true });
  // The frame stays sandboxed. Let the sample itself set the initial light.
  const light = await readFile(new URL('sample-light.js', import.meta.url), 'utf8');
  const page = html.replace('</body>', () => '<script>' + light + '</script></body>');
  await writeFile(new URL('garden.html', output), page);
} finally {
  await rm(scratch, { recursive: true, force: true });
}

const fonts = ['@fontsource/cormorant-garamond', '@fontsource-variable/dm-sans'];
const licenses = await Promise.all(fonts.map((font) =>
  readFile(new URL('../node_modules/' + font + '/LICENSE', import.meta.url), 'utf8')
));
await writeFile(new URL('fonts.txt', output), licenses.join('\n\n'));
await copyFile(new URL('../../../LICENSE', import.meta.url), new URL('LICENSE.txt', output));
