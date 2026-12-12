// Node is only needed to regenerate the page embedded by the native executable.
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { build } from 'vite';
import { refreshAssets } from './asset-freshness.mjs';

const here = path.dirname(fileURLToPath(import.meta.url));
const embedded = path.resolve(here, '../../assets/garden-explorer');
const pages = ['attachments.html', 'attachment-review.js', 'trust.html', 'trust.js', 'memory-controls.js'];

async function bundle(out) {
  await build({
    configFile: path.join(here, 'vite.config.mjs'),
    build: { outDir: out, reportCompressedSize: false },
  });

  // Vite can retain duplicate CR characters around injected HTML on CRLF checkouts.
  const html = path.join(out, 'index.html');
  fs.writeFileSync(html, fs.readFileSync(html, 'utf8').replace(/\r+\n/g, '\n'));
  // Normalize whitespace in bundled Three.js GLSL without changing its tokens.
  const walk = path.join(out, 'assets/main.js');
  fs.writeFileSync(walk, fs.readFileSync(walk, 'utf8')
    .replace(/[ \t]+$/gm, '')
    .replace(/^[ \t]+/gm, indent => indent.replaceAll('\t', '  ')));

  for (const name of pages) {
    fs.copyFileSync(path.join(here, 'public', name), path.join(out, name));
  }
  fs.copyFileSync(path.join(here, 'GARDEN-CREDITS.md'), path.join(out, 'CREDITS.md'));

  // Only publish the offline files served by src/explorer.rs.
  const expected = [
    ...pages, 'CREDITS.md', 'THIRD-PARTY-NOTICES.md', 'index.html',
    'assets/index.js', 'assets/main.js', 'assets/style.css',
  ].sort();
  const files = fs.readdirSync(out, { recursive: true, withFileTypes: true })
    .filter(entry => entry.isFile())
    .map(entry => path.relative(out, path.join(entry.parentPath, entry.name)).split(path.sep).join('/'))
    .sort();
  if (files.length !== expected.length || files.some((file, i) => file !== expected[i])) {
    throw Error('Unexpected Garden bundle inventory: ' + files.join(', '));
  }
  const bytes = files.reduce((sum, file) => sum + fs.statSync(path.join(out, file)).size, 0);
  console.log(`total: ${(bytes / 1048576).toFixed(1)} MB in ${files.length} files`);
}

export function buildGarden() {
  return refreshAssets(embedded, bundle);
}

if (import.meta.main) await buildGarden();
