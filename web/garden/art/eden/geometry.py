"""Mesh templates for the Rose Garden. Local units are metres, +Z is up."""
from math import cos, sin, pi, tau
from pathlib import Path
import json

import bpy
from mathutils import Vector, Matrix

ROOT = Path(__file__).resolve().parents[2] / 'src' / 'eden'
ART = ROOT / 'art'
LAYOUT = json.loads((ROOT / 'layout.json').read_text())
Z = Vector((0, 0, 1))


def xy(angle, r=1, z=0):
    return Vector((cos(angle)*r, sin(angle)*r, z))


def tint(hex_color):
    return tuple(((hex_color >> shift) & 255) / 255 for shift in (16, 8, 0))


def mix(a, b, f):
    return tuple(x*(1-f) + y*f for x, y in zip(a, b))


def place(mesh, at=(0, 0, 0), turn=0, size=1):
    """Linked duplicates remain individually editable in Blender."""
    obj = bpy.data.objects.new(mesh.name, mesh)
    collection = bpy.data.collections.get(mesh.name.split('_')[0])
    if not collection:
        collection = bpy.data.collections.new(mesh.name.split('_')[0])
        bpy.context.scene.collection.children.link(collection)
    collection.objects.link(obj)
    obj.location = at
    if isinstance(turn, (int, float)):
        obj.rotation_euler.z = turn
    else:
        obj.rotation_euler = turn
    obj.scale = (size,)*3 if isinstance(size, (int, float)) else size
    return obj


class Shape:
    def __init__(self):
        self.points = []
        self.faces = []
        self.colors = []
        self.uvs = []

    def add(self, p, color, uv=(0, 0)):
        self.points.append(p)
        self.colors.append(tint(color) if isinstance(color, int) else color)
        self.uvs.append(uv)

    def bridge(self, first, n, closed=True):
        for i in range(n if closed else n-1):
            j = first + i
            k = first + ((i+1) % n)
            self.faces.append((j, k, k+n, j+n))

    def grid(self, w, h, sample):
        for j in range(h+1):
            for i in range(w+1):
                self.add(*sample(i/w, j/h))
            if j:
                self.bridge(len(self.points)-2*(w+1), w+1, False)

    def rings(self, at, profile, n, color, flute=0, tilt=0):
        """Turn a moulding, with optional flutes or gadrooning."""
        at = Vector(at)
        for j, (height, radius, depth, shade) in enumerate(profile):
            for i in range(n):
                a = tau * i/n + tilt
                groove = (.5+.5*cos(a*flute))**.64 if flute else 0
                p = at+xy(a, radius-depth*groove, height)
                self.add(p, tuple(c*shade*(1-.09*groove) for c in tint(color)))
            if j:
                self.bridge(len(self.points)-2*n, n)

    def block(self, at, w, d, h, color, bevel=.012, turn=0):
        """A chamfered course with sharp borders and a narrow bevel highlight."""
        rot = Matrix.Rotation(turn, 3, 'Z')
        center = Vector(at)
        a, b, c = w/2, d/2, h/2
        bevel = min(bevel, a*.48, b*.48, c*.48)
        def ring(r, z):
            x, y, s = a-r, b-r, bevel*.55
            return [center+rot@Vector((u, v, z)) for u, v in (
                (x, -y+s), (x, y-s), (x-s, y), (-x+s, y), (-x, y-s),
                (-x, -y+s), (-x+s, -y), (x-s, -y))]
        loops = [ring(bevel, -c), ring(0, -c+bevel), ring(0, c-bevel), ring(bevel, c)]
        for r, s in zip(loops, loops[1:]):
            for i in range(8):
                begin = len(self.points)
                for p in (r[i-1], r[i], s[i], s[i-1]):
                    self.add(p, color)
                self.faces.append(tuple(range(begin, begin+4)))
        for row in [loops[0][::-1], loops[-1]]:
            begin = len(self.points)
            for p in row:
                self.add(p, color)
            self.faces.append(tuple(range(begin, begin+8)))

    def tube(self, path, radii, color, n=6):
        """Parallel transported sections keep a curved vine from twisting."""
        points = [Vector(p) for p in path]
        axis = None
        for j, p in enumerate(points):
            t = (points[min(len(points)-1, j+1)] - points[max(0, j-1)]).normalized()
            if axis is None or abs(t.dot(axis)) > .99:
                axis = t.orthogonal()
            side = t.cross(axis).normalized()
            axis = side.cross(t).normalized()
            for i in range(n):
                a = i*tau/n
                self.add(p + radii[j]*(axis*cos(a)+side*sin(a)), color)
            if j:
                self.bridge(len(self.points)-2*n, n)

    def mesh(self, name, smooth=True, uv=False):
        data = bpy.data.meshes.new(name)
        data.from_pydata(self.points, [], self.faces, shade_flat=not smooth)
        data.update()
        colors = data.color_attributes.new(name='Tint', type='BYTE_COLOR', domain='POINT')
        colors.data.foreach_set('color_srgb', [v for rgb in self.colors for v in (*rgb, 1)])
        if uv:
            layer = data.uv_layers.new(name='Leaves')
            layer.uv.foreach_set('vector', [v for loop in data.loops for v in self.uvs[loop.vertex_index]])
        data.materials.append(bpy.data.materials[name.split('_')[0]])
        return data
