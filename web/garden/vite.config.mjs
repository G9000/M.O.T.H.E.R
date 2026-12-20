import { fileURLToPath } from 'node:url';

const here = fileURLToPath(new URL('.', import.meta.url));
const names = {
  entryFileNames: 'assets/[name].js',
  chunkFileNames: 'assets/[name].js',
  assetFileNames: 'assets/[name][extname]',
  codeSplitting: { groups: [{
    name: 'main',
    includeDependenciesRecursively: false,
    test: /[\\/]three[\\/]|[\\/]src[\\/](?:eden|sanctuary|valley)[\\/]|[\\/]public[\\/]audio[\\/]/,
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
    license: { fileName: 'THIRD-PARTY-NOTICES.md' },
  },
};
