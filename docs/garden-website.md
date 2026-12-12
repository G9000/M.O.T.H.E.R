# Garden website

The public introduction in `web/site` builds to static files. It is separate from the private Explorer embedded in the Rust executable. Building the site leaves the embedded assets and the running owner service alone.

## Build and check

From the repository root, use the Node version in `web/site/.node-version`. The site and the [Garden](garden-explorer.md) have independent npm lockfiles.

```sh
npm --prefix web/garden ci --ignore-scripts
npm --prefix web/site ci --ignore-scripts
npm --prefix web/site run check
```

Use `npm --prefix web/site run dev` while editing. The production output is `web/site/dist/`. Serve this directory at the root of a static host. The package has no deployment step. The setup and documentation links lead to the public repository. Once the public domain is known, set `site` in `astro.config.mjs` to include a canonical URL and the daylight image in social previews.

Run `npm --prefix web/site run test:browser` after a build with Playwright Chromium available. The browser test maps requests to local files and checks mobile navigation, the story, time of day, opening and closing the demo, and the reading fallback. The walk needs WebGL 2. The reader does not.

## What the site can see

The example of the missed ferry comes from the fictional records in `web/garden/src/garden/demo.js`. The account and its linked reflection keep separate dates and authorship. The page uses local fonts and the repository's existing logo and artwork.

The build runs the Garden's `sample.mjs` in sample mode. It generates a self-contained `garden.html` with invented memories, bundled assets and a policy that blocks network connections. Only an explicit visit opens this file. The page passes the chosen time of day to the sample, which applies it once when the walk mounts. Closing the demo removes the frame.

Keep `public/` limited to site assets. Never substitute an owner link, live Explorer build, exported memories or private service files. The generated sample, licence copies and build directories are ignored by Git.

## Re-render the rose arch

The six WebP files in `web/site/public/art/` are ready for use. To update them, create a packed `Eden.blend` using the [Garden art instructions](garden-art.md). The [Garden credits](../web/garden/GARDEN-CREDITS.md) cover the scene. With Blender 5.3, run from the repository root and use a new output directory.

```sh
blender -b --factory-startup --disable-autoexec /path/to/Eden.blend --python-exit-code 1 --python web/site/art/render.py -- /path/to/new-renders
```

Append `--proof` for a small preview or `--gpu OPTIX` on a supported NVIDIA device. The script changes the camera and lighting only in the background process. Inspect both crops at daylight, sunset and moonrise before copying the six final WebP files to `web/site/public/art/`.
