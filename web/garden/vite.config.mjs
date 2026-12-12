import { fileURLToPath } from 'node:url';

const here = fileURLToPath(new URL('.', import.meta.url));
// The native reader serves one lazy walk chunk with fixed, relative asset names.
const names = {
  entryFileNames: 'assets/[name].js',
  chunkFileNames: 'assets/[name].js',
  assetFileNames: 'assets/[name][extname]',
  codeSplitting: { groups: [{
    name: 'main',
    includeDependenciesRecursively: false,
    test: /[\\/]three[\\/]|[\\/]src[\\/](?:eden|sanctuary)[\\/]/,
  }] },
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
    chunkSizeWarningLimit: 10000,
    rolldownOptions: { output: names },
    // Ship dependency licences with the embedded page.
    license: { fileName: 'THIRD-PARTY-NOTICES.md' },
  },
};
