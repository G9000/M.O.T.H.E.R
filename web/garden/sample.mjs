import { build } from 'vite';
import { readFile, writeFile } from 'node:fs/promises';

const destination = process.argv[2];
if (!destination || !destination.endsWith('.html')) throw Error('Specify a new .html file for the sample.');
const result = await build({
  mode: 'sample',
  build: {
    write: false,
    assetsInlineLimit: file => file.endsWith('.mp3'),
    modulePreload: false,
    rolldownOptions: { output: { codeSplitting: false } },
  },
});
if (!('output' in result)) throw Error('Expected a single Garden build.');
const decoder = new TextDecoder('utf-8', { fatal: true });
const files = Object.fromEntries(result.output.map(file => {
  const source = file.type === 'chunk' ? file.code : file.source;
  return [file.fileName, typeof source === 'string' ? source : decoder.decode(source)];
}));
const {
  'assets/index.js': js,
  'assets/style.css': css,
  'index.html': html,
  'THIRD-PARTY-NOTICES.md': notices,
} = files;
if (!js || !css || !html || !notices || Object.keys(files).length !== 4 || !js.includes('The last ferry'))
  throw Error('Check the sample bundle before embedding it.');
const credits = await readFile(new URL('./GARDEN-CREDITS.md', import.meta.url), 'utf8');
const start = process.argv.includes('--walk') ? 'walk' : process.argv.includes('--read') ? 'read' : '';
const page = html
  .replace('<html lang="en">', start ? `<html lang="en" data-start="${start}">` : '<html lang="en">')
  .replace(
    '<head>',
    "<head><meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; connect-src 'none'; img-src data: blob:; media-src blob:; form-action 'none'; base-uri 'none'\">"
  )
  .replace(
    /<script [^>]*src="\.\/assets\/index\.js"><\/script>/,
    () => '<script type="module">' + js.replace(/<\/script/gi, '<\\/script') + '</script>'
  )
  .replace(/<link [^>]*href="\.\/assets\/style\.css">/, () => '<style>' + css + '</style>')
  .replace('</body>', () => '<!--\n' + (credits + '\n' + notices).replaceAll('-->', '-- >') + '\n-->\n</body>');
if (page.includes('src="./assets/') || page.includes('href="./assets/')) throw Error('Unexpected external assets.');
await writeFile(destination, page, { flag: 'wx' });
console.log('Created a standalone Garden sample with invented records.');
