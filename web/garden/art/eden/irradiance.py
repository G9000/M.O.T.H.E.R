"""Bake a diffuse ambient cube per cell. No ray tracing is needed on the client."""
import gzip
import struct

import bpy
import numpy as np

from geometry import ART

# The garden spans [-16,16] on both horizontal axes. The first sample is
# just above the path, the last is at the top of the arcade.
N, LAYERS = 64, 14
SPACING, BASE = 32/N, .095


def probe_atlas():
    """Each atlas texel corresponds to a 3 mm diffuse receiver.

    The six blocks are ordered +X, -X, +Y, -Y, +Z, -Z in runtime coordinates.
    Bake coordinates are in Blender (+Z up); the volume texture uses x,z,y.
    """
    h, w = N*LAYERS*6, N
    side, height, z, x = np.indices((6, LAYERS, N, N), dtype=np.int32).reshape(4,-1)
    axes = np.array([[1,0,0],[-1,0,0],[0,0,1],[0,0,-1],[0,-1,0],[0,1,0]], np.float32)
    tangents = np.array([[0,1,0],[0,1,0],[1,0,0],[1,0,0],[1,0,0],[1,0,0]], np.float32)
    bitangents = np.cross(axes,tangents)
    corners = np.array([[0,0],[1,0],[1,1],[0,1]],np.float32)
    base = np.column_stack(((x+.5-N/2)*SPACING, (N/2-z-.5)*SPACING, BASE+height*SPACING))
    local = ((corners[:,0:1]-.5)*tangents[:,None,:]+(corners[:,1:2]-.5)*bitangents[:,None,:])
    points = (base[:,None,:]+.003*local[side]+.004*axes[side,None,:]).astype(np.float32)
    uv = (np.column_stack((x,np.arange(w*h)//w))[:,None,:]+corners)/[w,h]
    mesh = bpy.data.meshes.new('Irradiance receivers')
    mesh.vertices.add(w*h*4)
    mesh.vertices.foreach_set('co',points.ravel())
    mesh.loops.add(w*h*4)
    mesh.loops.foreach_set('vertex_index',np.arange(w*h*4,dtype=np.int32))
    mesh.polygons.add(w*h)
    mesh.polygons.foreach_set('loop_start',np.arange(w*h,dtype=np.int32)*4)
    mesh.update(calc_edges=True)
    layer = mesh.uv_layers.new(name='Probe')
    layer.uv.foreach_set('vector',uv.astype(np.float32).ravel())
    obj = bpy.data.objects.new(mesh.name,mesh)
    bpy.context.scene.collection.objects.link(obj)
    for channel in ('diffuse','glossy','transmission','volume_scatter','shadow'):
        setattr(obj, 'visible_'+channel, False)
    mat = bpy.data.materials.new('White diffuser')
    if not mat.node_tree:
        mat.use_nodes = True
    nodes = mat.node_tree.nodes
    diffuser = nodes.new('ShaderNodeBsdfDiffuse')
    diffuser.inputs[0].default_value = (1,1,1,1)
    mat.node_tree.links.new(diffuser.outputs[0],nodes['Material Output'].inputs[0])
    target = nodes.new('ShaderNodeTexImage')
    target.image = bpy.data.images.new('Irradiance',w,h,alpha=False,float_buffer=True)
    target.image.colorspace_settings.name = 'Non-Color'
    nodes.active = target
    mesh.materials.append(mat)
    bpy.ops.object.select_all(action='DESELECT')
    obj.select_set(True)
    bpy.context.view_layer.objects.active = obj
    bpy.context.view_layer.update()
    return obj, target.image


def bake(scene, sun, samples):
    scene.cycles.samples = samples
    scene.cycles.use_denoising = False
    scene.cycles.use_adaptive_sampling = False
    receiver, image = probe_atlas()
    def trace(pass_name):
        print('Tracing',pass_name,flush=True)
        result = bpy.ops.object.bake(type='DIFFUSE', pass_filter={pass_name}, margin=0,
                                     use_clear=True, target='IMAGE_TEXTURES')
        if result != {'FINISHED'}:
            raise RuntimeError('Cycles bake failed')
        rgba = np.empty(6*LAYERS*N*N*4,dtype=np.float32)
        image.pixels.foreach_get(rgba)
        data = rgba.reshape(6,LAYERS,N,N,4)[...,:3]
        print(pass_name,'ambient cube averages:',data.mean(axis=(1,2,3)),flush=True)
        if not np.isfinite(data).all() or data.mean() < .001:
            raise RuntimeError('Invalid probe bake')
        return data

    # Indirect includes sun reflected from walls, paths and plants.
    # Retain skylight and diffuse fill. Direct sun is shadowed at runtime.
    indirect = trace('INDIRECT')
    sun.hide_render = True
    sky = trace('DIRECT')
    sun.hide_render = False
    bpy.data.objects.remove(receiver, do_unlink=True)
    # Small separable tent filter to reduce Monte Carlo noise. Clamp edge taps.
    value = indirect+sky
    for dim in (1,2,3):
        src = value
        p = np.arange(src.shape[dim])
        value = (.58*src+.21*src.take(p-1,axis=dim,mode='clip')+.21*src.take(p+1,axis=dim,mode='clip'))
    # Square-root encoding gives deep shadows extra precision. The first 16
    # bytes contain the loading contract in little-endian order.
    header = struct.pack('<4sHHff',b'GI01',N,LAYERS,SPACING,BASE)
    rgb = np.rint(255*np.sqrt(np.clip(value*.25,0,1))).astype('u1')
    (ART/'sky.bin.gz').write_bytes(gzip.compress(header+rgb.tobytes(),mtime=0))
    print('Saved',6*LAYERS*N*N,'diffuse samples',flush=True)
