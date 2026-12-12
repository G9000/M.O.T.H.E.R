// Builds the memory garden page into ../../assets/garden-explorer, which the executable embeds. Every path is
// relative and every file name fixed (src/explorer.rs lists them); nothing is loaded from another host.
import { fileURLToPath } from 'node:url';

const here = fileURLToPath(new URL('.', import.meta.url));
// Babylon includes lazy internal loaders. Keep all of them in the walk
// chunk so the native owner can serve its fixed, offline asset inventory.
const names = {
  entryFileNames: 'assets/[name].js',
  chunkFileNames: 'assets/[name].js',
  assetFileNames: 'assets/[name][extname]',
  codeSplitting: { groups: [{ name: 'main', includeDependenciesRecursively: false, test: /@babylonjs|[\\/]src[\\/](?:pond|sanctuary)[\\/]/ }] },
};

export default {
  root: here,
  base: './',
  publicDir: false,
  build: {
    target: 'es2022',
    outDir: `${here}../../assets/garden-explorer`,
    emptyOutDir: true,
    assetsInlineLimit: 0,
    cssCodeSplit: false,
    modulePreload: { polyfill: false },
    chunkSizeWarningLimit: 8000,
    rolldownOptions: { output: names },
    // Babylon's notice, and any other library's, into the page's files
    license: { fileName: 'THIRD-PARTY-NOTICES.md' },
  },
};
