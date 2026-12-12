"""Render the six site backgrounds from a packed Eden.blend in Blender."""
import argparse
from pathlib import Path
import sys

import bpy
from mathutils import Vector


def point_light(name, position, energy, color, radius):
    data = bpy.data.lights.new(name, 'POINT')
    data.energy, data.color, data.shadow_soft_size = energy, color, radius
    obj = bpy.data.objects.new(name, data)
    obj.location = position
    scene.collection.objects.link(obj)
    return data


def render(name):
    # Keep the arch on the right on desktop, above the title on a phone.
    for crop, size, shift, lens in [
        ('wide', (2560, 1536), (-.354, -.018), 21.8),
        ('tall', (1008, 1728), (-.002, -.195), 12.3),
    ]:
        scene.render.resolution_x, scene.render.resolution_y = size
        camera.shift_x, camera.shift_y = shift
        camera.lens = lens
        scene.render.filepath = str(args.output / f'{name}-{crop}.webp')
        bpy.ops.render.render(write_still=True)


parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('output', type=Path)
parser.add_argument('--gpu', choices=['OPTIX', 'CUDA', 'HIP', 'METAL', 'ONEAPI'])
parser.add_argument('--proof', action='store_true')
args = parser.parse_args(sys.argv[sys.argv.index('--') + 1:])
if not bpy.app.background or not bpy.data.filepath:
    parser.error('Open a packed Eden.blend in a background Blender process.')
args.output = args.output.resolve()
args.output.mkdir(parents=True, exist_ok=False)

scene = bpy.context.scene
scene.render.engine = 'CYCLES'
scene.cycles.device = 'CPU'
if args.gpu:
    prefs = bpy.context.preferences.addons['cycles'].preferences
    prefs.compute_device_type = args.gpu
    prefs.get_devices()
    for device in prefs.devices:
        device.use = device.type == args.gpu
    if not any(device.use for device in prefs.devices):
        parser.error('No matching Cycles device. Omit --gpu for CPU rendering.')
    scene.cycles.device = 'GPU'
scene.cycles.samples = 12 if args.proof else 160
scene.render.resolution_percentage = 25 if args.proof else 100
scene.render.image_settings.file_format = 'WEBP'
scene.render.image_settings.quality = 88
scene.render.image_settings.color_mode = 'RGB'
scene.camera = scene.objects['Through the roses']
camera = scene.camera.data
camera.dof.use_dof = True
camera.dof.focus_distance = 9.45
camera.dof.aperture_fstop = 2
camera.dof.aperture_blades = 9

sun = scene.objects['Morning']
top, bounce = [scene.objects[f'Skylight {n}'].data for n in (1, 2)]
sky = scene.world.node_tree.nodes['Background']
mix = next(n for n in scene.world.node_tree.nodes if n.type == 'MIX_RGB')
fog = next(n for n in bpy.data.materials['Morning mist'].node_tree.nodes if n.type == 'VOLUME_SCATTER')

fog.inputs['Density'].default_value = .0115
fog.inputs['Anisotropy'].default_value = .48
sun.data.color, sun.data.energy = (1, .766, .465), 12.5
sky.inputs['Strength'].default_value = .95
top.energy, bounce.energy = 325, 270
scene.view_settings.exposure = .45
render('daylight')

sun.rotation_euler = (-Vector((-.61, .8, .62))).to_track_quat('-Z', 'Y').to_euler()
sun.data.color, sun.data.energy, sun.data.angle = (1, .41, .104), 15, .08
mix.inputs[1].default_value = (.65, .46, .56, 1)
sky.inputs['Strength'].default_value = .84
fog.inputs['Density'].default_value = .017
fog.inputs['Color'].default_value = (1, .74, .61, 1)
top.color, top.energy = (1, .58, .46), 365
bounce.color, bounce.energy = (1, .545, .35), 335
horizon = point_light('Horizon', (1.3, 6.9, 4.6), 1700, (1, .33, .09), 2)
scene.view_settings.exposure = .32
render('sunset')

sun.rotation_euler = (-Vector((.46, .75, .68))).to_track_quat('-Z', 'Y').to_euler()
sun.data.color, sun.data.energy, sun.data.angle = (.34, .53, 1), 3.2, .085
mix.inputs[1].default_value = (.07, .125, .315, 1)
sky.inputs['Strength'].default_value = .48
fog.inputs['Density'].default_value = .019
fog.inputs['Color'].default_value = (.47, .72, 1, 1)
top.color, top.energy = (.34, .37, .87), 150
bounce.color, bounce.energy = (.48, .66, 1), 168
horizon.energy, horizon.color = 410, (.4, .52, .97)
for index, position in enumerate([(-1.22, -5.65, 1.35), (1.21, -5.68, 1.3), (1.08, 1.1, .91), (-.79, 4.15, .78)]):
    point_light(f'Glow {index}', position, 14, (1, .47, .15), .5)
scene.view_settings.exposure = .39
render('moonrise')
