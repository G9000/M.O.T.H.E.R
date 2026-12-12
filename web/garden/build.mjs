// Builds the page the executable embeds: `npm ci --ignore-scripts`, then `npm run build`, then rebuild
// `mother`. Node is needed only for this step, never to run the executable.
import { execSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const out = path.resolve(here, '../../assets/garden-explorer');
execSync(`node "${path.join(here, 'node_modules/vite/bin/vite.js')}" build --config vite.config.mjs`, { cwd: here, stdio: 'inherit' });
// Vite can retain duplicate CR characters around injected HTML on CRLF checkouts.
// Canonicalize emitted HTML newlines so Windows and Linux embed the same page.
const html = path.join(out, 'index.html');
fs.writeFileSync(html, fs.readFileSync(html, 'utf8').replace(/\r+\n/g, '\n'));
// The minified walk still contains multiline GLSL from Babylon.js. Normalize
// redundant shader padding in that generated chunk without changing GLSL tokens.
const walkChunk = path.join(out, 'assets/main.js');
const shaders = fs.readFileSync(walkChunk, 'utf8');
const chunks = fs.readdirSync(path.dirname(walkChunk)).sort();
if (chunks.join(',') !== 'index.js,main.js,style.css') throw Error('The Garden has an unserved chunk: '+chunks.join(', '));
fs.writeFileSync(walkChunk, shaders.replace(/[ \t]+$/gm, ''));
// Keep the runtime inventory explicit. Legacy scenery and audio never enter the executable.
for (const name of ['attachments.html', 'attachment-review.js', 'trust.html', 'trust.js', 'memory-controls.js']) {
  fs.copyFileSync(path.join(here, 'public', name), path.join(out, name));
}
fs.copyFileSync(path.join(here, 'GARDEN-CREDITS.md'), path.join(out, 'CREDITS.md'));
const files = [];
const walk = (dir) => {
  for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
    const p = path.join(dir, e.name);
    if (e.isDirectory()) walk(p);
    else files.push([path.relative(out, p).split(path.sep).join('/'), fs.statSync(p).size]);
  }
};
walk(out);
files.sort();
for (const [name, size] of files) console.log(`${String(size).padStart(9)}  ${name}`);
console.log(`total: ${(files.reduce((sum, f) => sum + f[1], 0) / 1048576).toFixed(1)} MB in ${files.length} files`);
