# Making the rose garden

The walk is an offline Three.js scene with a central garden authored in Blender. The first-person camera can pass through the central arch, circle the figure, reach all five memory beds and follow paths beyond the railing. Memory flowers, their companions and the reading view are generated locally from the current selection.

## Open an invented garden

From `web/garden`, use the Node version in `.node-version`. These commands build a single HTML file with synthetic records. Choose a new filename for each sample.

```powershell
npm ci --ignore-scripts
npm run sample -- "$env:TEMP\rose-garden.html" --walk
```

Open the file in a browser with WebGL 2. Drag to look, click the path to walk and press **Home** to return to the gate. Press **F** for scenery only or **L** for the book. Click the statue, then hold **E** to greet M.O.T.H.E.R when the prompt appears. Elsewhere, **E** visits a nearby memory. The garden menu offers daylight, sunset and moonrise. See [Memory Garden](garden-explorer.md) for the reader and touch controls.

## Generate an editable scene

The source in `web/garden/art/eden` runs in Blender's Python environment. It uses the bundled glTF importer, exporter and NumPy. The scene was built with Blender 5.3. The CC0 statue geometry and source maps are local. See [Garden credits](../web/garden/GARDEN-CREDITS.md). The authoring tools never open the owner's database or read a memory file.

Run from `web/garden` with the Blender executable on your path, or substitute its absolute path. Use a new scratch folder outside the repository. The following command saves a packed `Eden.blend` and renders `entrance.png`. The optional `--gpu OPTIX` selects an available NVIDIA device for this process. Omit it for CPU rendering.

```powershell
$art = Join-Path $env:TEMP ('rose-court-' + [guid]::NewGuid())
blender -b --factory-startup --disable-autoexec --python-exit-code 1 --python art/eden/build.py -- "$art" --save --render --size 2400 1600 --samples 192 --gpu OPTIX
```

A taller output size such as `--size 1650 2200` selects **Spring in the court**. The wide camera is **Through the roses**. Select **At the pearl** in Blender for the six-winged statue. All three cameras are stored in the file. Render with Cycles to see the textured materials and participating mist. The solid viewport shows the mesh colours. Repeated roses, fronds and stones share mesh data, so editing one shared mesh changes its other instances.

`angel.py` builds the face, veil, flowers, emblem, pearl and three pairs of carved wings. Each wing is a separate mesh. The walk uses the origin of `Pearl_Heart` for the light in the raised hand. When the player finishes a hold, `src/eden/statue.js` emits one bubbling `garden:statue` event from the greeting button. It carries no record data. The only response is local light, steady when reduced motion is enabled.

## Bring Blender edits back to the walk

Make a copy of the scene for editing. The command below reads the saved file, bakes indirect light and exports its geometry without saving over it. Adjust the path to the edited file.

```powershell
blender -b --factory-startup --disable-autoexec "$art\Eden.blend" --python-exit-code 1 --python art/eden/build.py -- "$art" --from-blend --bake --export --samples 192 --gpu OPTIX
npm run build
npm run check
```

For a generator change, omit the input `.blend` path and `--from-blend`. Use both `--bake` and `--export` after moving static objects so occlusion matches the geometry. The uncompressed `eden.glb` stays in the scratch folder. The commands replace `src/eden/art/eden.glb.gz` and `src/eden/art/sky.bin.gz` in the checkout. The compiled page goes in `assets/garden-explorer` at the repository root. Rebuilding these files leaves any running owner service untouched.

Before compression, the exporter rounds coordinates on the marble and wood meshes to a 1/32768 metre grid and normal components to steps of 1/16384. It preserves the exact mesh bounds. This affects only the browser copy. The editable scene and uncompressed GLB keep full precision.

- The plan in `src/eden/layout.json` drives the generator and navigation. Its horizontal coordinates `[x,z]` become `(x,-z,height)` in Blender. A structural edit to a column, planter, sun or pedestal needs a matching plan change. The tests check positions, routes, the opening camera, the mesh contract and the lighting volume.
- Keep the key light **Morning** and volume **Morning mist**. The latter is removed from the temporary export scene. Browser mist uses depth and shadow data.
- Mesh names carry a material family before the first underscore. Use `Lime`, `Paving`, `Marble`, `Pearl`, `Wood`, `Earth`, `Rose`, `Grove`, `Leaf`, `Fern` or `Grass`. Preserve the active `Tint` vertex colour attribute and the UVs on cutout leaves. The browser supplies its own shaders and WebP maps. Arbitrary Blender shader graphs, modifiers with animation and cameras do not become runtime controls.
- The generator supplies distant mesh variants for ramblers and leaf sprays. If you redesign their silhouettes, update the lighter variants in `flowers.py` too.

## Beyond the gates

At load time the walk opens four passages in the exported railing and fits the paths to the court. The Blender file and the exported model keep the original closed composition. The browser uses the same oak, limestone, leaf and rose meshes in the surrounding landscape.

Each 16-metre patch gets its layout from its grid coordinates. The renderer reuses a seven-by-seven grid around the camera. On opening or jumping to a distant spot, the walk builds the inner 25 patches first. The 24 patches in the misty outer ring follow one per frame, nearest first. When the court hides that ring, loading it waits for regular draws so a paused view can stay still.

A nearby rendering origin keeps the graphics coordinates small on long walks. Path curves, ground heights, pools, trees and stone posts are shared by the scenery, collision checks and route planner. Click-to-walk plans a local journey of up to 30 metres per click. Manual walking and the **P** stroll continue across patches.

### Leaves, grass and paths

On desktop, `canopy.js` replaces each modelled crown leaf with a cut-out sprig. It draws the sprig once at load time from the bundled shrub leaf. The new card uses two triangles instead of four and gives the crown a rounded surface for the light. Multisampling smooths the cut edges.

Wildflowers near the camera have rounded petals. Farther away, a lighter outline takes their place. Short turf grows between them and thins out beside the trails. The path shader adds small stones and fine grit that repeat every 128 metres, so they stay steady when the rendering origin moves.

Touch devices and smaller graphics configurations keep the modelled leaves, without turf or path stones.

## How the light works

Cycles samples 64 × 64 × 14 positions at half-metre intervals, looking in six directions per position. One diffuse bake captures indirect bounce with the sun on. A second captures direct sky and fill with the sun off. The six volumes are square-root encoded, compressed and packed into a single Three.js 3D texture. Surface normals blend the three relevant directions, including on memory flowers that did not exist when the bake ran.

Daylight uses the sun in the Blender plan. Sunset brings the light down across the court and moonrise lights it from the other side. All three share the Cycles field. When the light changes, the browser updates the shadow map and uses the same direction for the shafts in the mist. Outside the court, the baked field fades into skylight and the shadow camera follows the walk in eight-metre steps. The pearl casts a little warm light on the marble at night.

Nearby lily pools reflect the canopy and masonry from a mirrored camera. The walk reuses that view while the camera holds still. At lower quality or greater distances, the pools use the sky texture alone.

The walk softens scattered light at quarter resolution. Close-ups use a separate half-resolution pass for out-of-focus colours so the petals stay sharp against the woods. Fine petal folds and veins are most visible in the reader.

## How the walk stays responsive

Memory flowers in the beds use lighter petals. Selecting one draws its full close-up in the same spot, while its neighbours and the shadow map keep the lighter version. The swap builds one pair of plants, about 12 ms on a desktop.

Repeated plants and stones keep their slots in the near and distant draw lists until they change visibility or detail. Only the affected span of matrices in each list needs an upload. Touch devices and smaller graphics configurations use thinner distant foliage and static scenery shadows.

The walk compiles its shaders side by side before it draws the first frame, and the page stays responsive meanwhile. If a shader fails, the reading room opens instead.

Where the browser can time the GPU, the walk measures the cost of each frame. If a desktop has plenty of time to spare, it moves up to a finer level: up to 8.3 million pixels, four samples per pixel, fuller turf, closer bark grain and sharper textures at low angles. It also redraws a still view more often. If the cost climbs, it returns to the ordinary level. After a second return it stays there for the rest of the visit. Browsers without GPU timing start and stay at the ordinary level.

If frames consistently take too long to draw while you move, the renderer lowers resolution and sample counts in two steps. It restores detail as frame times improve or after a short stop. Buffer changes leave the camera in place. The reader animates zoom at the display cadence, then slows ambient updates. Pause and reduced motion still allow direct control. If WebGL resets, the walk rebuilds its graphics resources from the loaded scene. The reading room remains available without WebGL.

## Recheck a change

Run `npm run check` and verify that the bundled files match. In the standalone sample, click the statue from the gate. Release a hold early, then hold for 0.8 seconds to see the pearl light up once. Check the same gesture on a touchscreen and with reduced motion. Walk through the arch, visit each location, select a cutting and inspect its companion. Open the book, cross the 96-record boundary, return to page one and press **Escape**. Click the path, interrupt the route and return home.

Start a stroll with **P**, follow it past several crossings and take over by dragging. Visit each view under **Beyond the gates**, look down at the path and up into a crown, change the light at the lily pool and return with **Home**. Test portrait and landscape layouts and the `?view=walk&nowebgl` fallback. For a native release, run the repository's locked Rust checks after rebuilding the embedded page.
