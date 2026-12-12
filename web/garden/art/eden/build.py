"""Generate the editable Blender scene, runtime geometry and optional Cycles probes.

Run in Blender's background process. See docs/garden-art.md for inputs and commands.
"""
import argparse
import gzip
import json
import math
from pathlib import Path
import struct
import sys

import bpy
from mathutils import Vector

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))
from geometry import ART, LAYOUT
import masonry


def surface(name, image=None, scale=None, strength=1, leaves=False):
    mat = bpy.data.materials.new(name)
    if not mat.node_tree:
        mat.use_nodes = True
    nodes, link = mat.node_tree.nodes, mat.node_tree.links.new
    bsdf = nodes['Principled BSDF']
    bsdf.location = (240, 240)
    nodes['Material Output'].location = (620, 240)
    bsdf.inputs['Roughness'].default_value = .69
    bsdf.inputs['Specular IOR Level'].default_value = .24
    color = nodes.new('ShaderNodeVertexColor')
    color.layer_name = 'Tint'
    color.location = (-380, 430)
    dye = color.outputs['Color']
    if image:
        tex = nodes.new('ShaderNodeTexImage')
        tex.image = bpy.data.images.load(str(ART / (image+'.webp')), check_existing=True)
        tex.location = (-420, 110)
        if scale:
            tex.projection = 'BOX'
            tex.projection_blend = .27
            coords = nodes.new('ShaderNodeTexCoord')
            coords.location = (-950, 80)
            mapping = nodes.new('ShaderNodeVectorMath')
            mapping.operation = 'SCALE'
            mapping.location = (-710, 80)
            mapping.inputs['Scale'].default_value = scale
            link(coords.outputs['Object'], mapping.inputs[0])
            link(mapping.outputs[0], tex.inputs['Vector'])
            bump = nodes.new('ShaderNodeBump')
            bump.location = (-50, -180)
            bump.inputs['Strength'].default_value = .4
            bump.inputs['Distance'].default_value = .012
            link(tex.outputs[0], bump.inputs['Height'])
            link(bump.outputs[0], bsdf.inputs['Normal'])
        mix = nodes.new('ShaderNodeMixRGB')
        mix.location = (-56, 275)
        mix.blend_type = 'MULTIPLY'
        mix.inputs[0].default_value = strength
        link(dye, mix.inputs[1])
        link(tex.outputs[0], mix.inputs[2])
        dye = mix.outputs[0]
    link(dye, bsdf.inputs['Base Color'])
    if leaves:
        translucence = nodes.new('ShaderNodeBsdfTranslucent')
        translucence.location = (240, -400)
        dual = nodes.new('ShaderNodeMixShader')
        dual.location = (615, 15)
        dual.inputs[0].default_value = .23
        link(dye, translucence.inputs[0])
        link(bsdf.outputs[0], dual.inputs[1])
        link(translucence.outputs[0], dual.inputs[2])
        shader = dual.outputs[0]
        if image:
            # Opacity must clip the transmitted leaf light as well as the
            # front surface, including on the baked shadow rays.
            cutout = nodes.new('ShaderNodeMixShader')
            cutout.location = (855, 136)
            clear = nodes.new('ShaderNodeBsdfTransparent')
            clear.location = (615, 235)
            link(tex.outputs['Alpha'], cutout.inputs[0])
            link(clear.outputs[0], cutout.inputs[1])
            link(shader, cutout.inputs[2])
            shader = cutout.outputs[0]
        nodes['Material Output'].location = (1090, 40)
        link(shader, nodes['Material Output'].inputs[0])


def lighting(scene):
    scene.world = bpy.data.worlds.new('High summer')
    if not scene.world.node_tree:
        scene.world.use_nodes = True
    sky = scene.world.node_tree.nodes['Background']
    sky.inputs['Strength'].default_value = 1.22
    nodes, link = scene.world.node_tree.nodes, scene.world.node_tree.links.new
    env = nodes.new('ShaderNodeTexEnvironment')
    env.location = (-700, -160)
    env.image = bpy.data.images.load(str(ART / 'forest.webp'))
    mix = nodes.new('ShaderNodeMixRGB')
    mix.location = (-290, 225)
    mix.inputs[1].default_value = (.64,.78,.91,1)
    path = nodes.new('ShaderNodeLightPath')
    path.location = (-710, 245)
    link(path.outputs['Is Camera Ray'], mix.inputs[0])
    link(env.outputs['Color'], mix.inputs[2])
    link(mix.outputs[0], sky.inputs['Color'])
    sun = bpy.data.lights.new('Morning', 'SUN')
    sun.color = (1, .815, .561)
    sun.energy, sun.angle = 9.35, .027
    light = bpy.data.objects.new('Morning', sun)
    scene.collection.objects.link(light)
    x, y, z = LAYOUT['sun']
    light.location = Vector((x, -z, y))*12
    light.rotation_euler = (-light.location).to_track_quat('-Z', 'Y').to_euler()
    # Broad fill under the leaves keeps the mouldings readable in the
    # approach. This diffuse contribution lives in the baked field too.
    for i, (position, target, watts, size) in enumerate([
            ((-2.1,-6.7,5.85), (0,-3.6,2), 420, 6.5),
            ((.7,1.35,6.24), (0,2.8,1.8), 235, 5.2)]):
        data = bpy.data.lights.new('Skylight '+str(i+1), 'AREA')
        data.color = (.89,.944,1)
        data.energy, data.size = watts,size
        fill = bpy.data.objects.new(data.name, data)
        scene.collection.objects.link(fill)
        fill.location = position
        fill.rotation_euler = (Vector(target)-fill.location).to_track_quat('-Z','Y').to_euler()
    camera = bpy.data.objects.new('Through the roses', bpy.data.cameras.new('Entrance'))
    scene.collection.objects.link(camera)
    camera.location = (-.46, -10.48, 1.64)
    camera.rotation_euler = (Vector((.08, 3.35, 2.99))-camera.location).to_track_quat('-Z', 'Y').to_euler()
    camera.data.sensor_fit = 'VERTICAL'
    camera.data.lens = 24 / (2*math.tan(.503))
    scene.camera = camera
    portrait = bpy.data.objects.new('Spring in the court', bpy.data.cameras.new('Portrait'))
    scene.collection.objects.link(portrait)
    portrait.location = (.74, -8.74, 1.58)
    portrait.rotation_euler = (Vector((.03, 1.25, 2.52))-portrait.location).to_track_quat('-Z','Y').to_euler()
    portrait.data.sensor_fit = 'VERTICAL'
    portrait.data.lens = 24 / (2*math.tan(.57))
    court = bpy.data.objects.new('At the pearl', bpy.data.cameras.new('Statue court'))
    scene.collection.objects.link(court)
    cx, cz = LAYOUT['statue']
    court.location = (cx-.23,-cz-4.31,1.67)
    court.rotation_euler = (Vector((cx, -cz, 2.16))-court.location).to_track_quat('-Z','Y').to_euler()
    court.data.sensor_fit = 'VERTICAL'
    court.data.lens = 23.3
    return light


def mist():
    # Cycles preview only. Three.js integrates the same shaft effect along
    # view rays in the depth buffer, so neither export nor bake this medium.
    bpy.ops.mesh.primitive_cube_add(size=2, location=(0,0,5))
    box = bpy.context.object
    box.name = 'Morning mist'
    box.scale = (25,25,11)
    box.display_type = 'WIRE'
    mat = bpy.data.materials.new('Morning mist')
    if not mat.node_tree:
        mat.use_nodes = True
    nodes = mat.node_tree.nodes
    nodes.remove(nodes['Principled BSDF'])
    v = nodes.new('ShaderNodeVolumeScatter')
    v.inputs['Density'].default_value = .009
    v.inputs['Color'].default_value = (.84,.935,1,1)
    v.inputs['Anisotropy'].default_value = .31
    mat.node_tree.links.new(v.outputs[0], nodes['Material Output'].inputs['Volume'])
    box.data.materials.append(mat)
    return box


def configure(scene, args):
    scene.render.engine = 'CYCLES'
    scene.cycles.samples = args.samples
    scene.cycles.use_denoising = True
    scene.cycles.max_bounces = 5
    scene.cycles.diffuse_bounces = 3
    scene.cycles.transparent_max_bounces = 16
    scene.cycles.sample_clamp_indirect = 8
    if args.gpu:
        pref = bpy.context.preferences.addons['cycles'].preferences
        pref.compute_device_type = args.gpu
        pref.get_devices()
        for dev in pref.devices:
            dev.use = dev.type == args.gpu
        if not any(dev.use for dev in pref.devices):
            raise RuntimeError('No matching Cycles device. Omit --gpu for CPU rendering.')
        scene.cycles.device = 'GPU'
    scene.render.resolution_x, scene.render.resolution_y = args.size
    scene.render.resolution_percentage = 100
    scene.render.image_settings.file_format = 'PNG'
    scene.view_settings.view_transform = 'AgX'
    scene.view_settings.look = 'AgX - Medium High Contrast'
    scene.view_settings.exposure = .55


def runtime_geometry(path):
    """Trim subpixel float noise in the two densest mesh families before gzip."""
    data = bytearray(path.read_bytes())
    if sys.byteorder != 'little':
        return data
    end = 20 + struct.unpack_from('<I', data, 12)[0]
    gltf = json.loads(data[20:end])
    if data[16:20] != b'JSON' or data[end+4:end+8] != b'BIN\0':
        raise ValueError('Expected an embedded Blender GLB')
    for mesh in gltf['meshes']:
        if not mesh['name'].startswith(('Marble_', 'Wood_')):
            continue
        for primitive in mesh['primitives']:
            for kind, scale in [('POSITION', 32768), ('NORMAL', 16384)]:
                index = primitive['attributes'].get(kind)
                if index is None:
                    continue
                attr = gltf['accessors'][index]
                if attr['componentType'] != 5126 or attr['type'] != 'VEC3' or 'sparse' in attr:
                    continue
                view = gltf['bufferViews'][attr['bufferView']]
                if view.get('byteStride', 12) != 12 or view['buffer'] != 0:
                    continue
                start = end + 8 + view.get('byteOffset', 0) + attr.get('byteOffset', 0)
                points = memoryview(data)[start:start+12*attr['count']].cast('f')
                # Keep the exact extrema recorded in the glTF accessor.
                lo, hi = attr.get('min'), attr.get('max')
                for i, value in enumerate(points):
                    q = round(value*scale)/scale
                    axis = i % 3
                    if lo and (value <= lo[axis] or q < lo[axis]):
                        continue
                    if hi and (value >= hi[axis] or q > hi[axis]):
                        continue
                    points[i] = q
    return data


def export(folder):
    path = folder / 'eden.glb'
    # The full-detail linked objects are kept intact in the .blend. The
    # browser uses these lighter templates when a flower spans a few pixels.
    from random import Random
    from flowers import rose, spray
    from geometry import place
    rng = Random(557)
    for generator, count in [(rose,4),(spray,3)]:
        for i in range(count):
            lod = generator(rng,i,True)
            lod.name = lod.name.split('.')[0]+'_LOD'
            place(lod)
    # Blender groups linked meshes under the same parent into glTF instances.
    parent = bpy.data.objects.new('Rose court', None)
    bpy.context.scene.collection.objects.link(parent)
    for obj in list(bpy.context.scene.objects):
        if obj.type == 'MESH':
            if obj.data.name.split('_')[0] not in {
                    'Lime','Paving','Marble','Pearl','Grove','Wood','Earth','Rose','Leaf','Fern','Grass'}:
                raise ValueError(f'Unknown Garden mesh family for {obj.data.name}. See garden-art.md.')
            old_world = obj.matrix_world.copy() if obj.parent else None
            obj.parent = parent
            if old_world is not None:
                obj.matrix_parent_inverse.identity()
                obj.matrix_world = old_world
    bpy.context.view_layer.update()
    bpy.ops.export_scene.gltf(filepath=str(path), export_format='GLB', export_cameras=False,
        export_lights=False, export_gpu_instances=True, export_normals=True, export_materials='NONE',
        export_vertex_color='ACTIVE', export_active_vertex_color_when_no_material=True,
        export_skins=False, export_animations=False, export_morph=False)
    asset = gzip.compress(runtime_geometry(path), compresslevel=9, mtime=0)
    print(f'Garden geometry: {len(asset):,} compressed bytes', flush=True)
    (ART / 'eden.glb.gz').write_bytes(asset)


def create(args):
    import planting
    bpy.ops.wm.read_factory_settings(use_empty=True)
    scene = bpy.context.scene
    sun = lighting(scene)
    if args.size[1] > args.size[0]:
        scene.camera = bpy.data.objects['Spring in the court']
    surface('Lime', 'limestone', .68, .73)
    surface('Marble', 'marble', .42, .32)
    surface('Paving', 'marble', .38, .68)
    surface('Earth', 'moss', .37)
    surface('Wood', 'bark', .6)
    surface('Leaf', 'leaf', leaves=True)
    surface('Rose', leaves=True)
    surface('Fern', 'fern', leaves=True)
    surface('Grass', 'grass', leaves=True)
    surface('Grove', leaves=True)
    masonry.build(Path(__file__).with_name('figure.glb'))
    planting.build()
    fog = mist() if args.render or args.save else None
    return scene, sun, fog


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('folder', type=Path)
    parser.add_argument('--gpu', choices=['OPTIX','CUDA','HIP','METAL','ONEAPI'])
    parser.add_argument('--size', type=int, nargs=2, default=(1280, 800))
    parser.add_argument('--samples', type=int, default=32)
    parser.add_argument('--from-blend', action='store_true', help='Use the open Eden.blend instead of rebuilding')
    parser.add_argument('--save', action='store_true')
    parser.add_argument('--render', action='store_true')
    parser.add_argument('--export', action='store_true')
    parser.add_argument('--bake', action='store_true')
    args = parser.parse_args(sys.argv[sys.argv.index('--')+1:])
    if not bpy.app.background:
        parser.error('Build only in a new Blender background process.')
    folder = args.folder.resolve()
    folder.mkdir(parents=True, exist_ok=True)
    if args.from_blend:
        if args.save or not bpy.data.filepath:
            parser.error('Open the edited .blend on the command line and omit --save.')
        scene = bpy.context.scene
        sun = scene.objects['Morning']
        fog = scene.objects.get('Morning mist')
    else:
        scene, sun, fog = create(args)
    if args.export and not any(obj.type == 'MESH' and obj.data.name == 'Pearl_Heart'
                               for obj in scene.objects):
        parser.error('The walk needs the Pearl_Heart mesh. Regenerate the statue before exporting.')
    configure(scene, args)
    bpy.context.view_layer.update()
    print('Objects:', len(scene.objects), 'Unique meshes:', len(bpy.data.meshes), flush=True)
    if args.save:
        bpy.ops.object.select_all(action='DESELECT')
        bpy.ops.file.pack_all()
        for image in bpy.data.images:
            if image.packed_file:
                image.filepath_raw = '//' + Path(image.filepath).name
                for packed in image.packed_files:
                    packed.filepath = image.filepath_raw
        scene.render.filepath = '//entrance.png'
        for screen in bpy.data.screens:
            for a in screen.areas:
                if a.type == 'VIEW_3D':
                    a.spaces.active.region_3d.view_perspective = 'CAMERA'
                    a.spaces.active.overlay.show_overlays = False
                    a.spaces.active.shading.color_type = 'VERTEX'
        bpy.ops.wm.save_as_mainfile(filepath=str(folder/'Eden.blend'), compress=True)
    if args.render:
        scene.render.filepath = str(folder / 'entrance.png')
        bpy.ops.render.render(write_still=True)
    if fog:
        bpy.data.objects.remove(fog, do_unlink=True)
    if args.bake:
        import irradiance
        irradiance.bake(scene, sun, args.samples)
    if args.export:
        export(folder)


if __name__ == '__main__':
    main()
