// Builds the memory garden page into ../../assets/garden-explorer, which the executable embeds. Every path is
// relative and every file name fixed (src/explorer.rs lists them); nothing is loaded from another host.
import { fileURLToPath } from 'node:url';

const here = fileURLToPath(new URL('.', import.meta.url));
// Keep the 3D engine and its baked assets out of the reading room's startup
// path. The owner serves exactly one lazy walk chunk, with no CDN loaders.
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
