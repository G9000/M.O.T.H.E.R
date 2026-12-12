"""An open limestone loggia, hand-profiled archivolts, capitals and garden urns."""
from math import sin, cos, pi, tau, hypot
from random import Random

import bpy
from mathutils import Vector, Matrix

from geometry import Shape, LAYOUT, xy, place, tint

CREAM = 0xfff4e1
TRIM = 0xeee0ca
SHADE = 0xc6ac88
GOLD = 0xb39054
BAY = 3.5
SPRING = 3.88


def column():
    base, turns, carving = Shape(), Shape(), Shape()
    for low, high, w, color in [
        (-.14, .082, .968, TRIM), (.083, .155, .912, CREAM),
        (.156, .195, .864, TRIM), (.196, .625, .796, CREAM),
        (.626, .658, .844, SHADE), (.658, .714, .892, TRIM),
        (.715, .76, .938, CREAM), (3.692, 3.738, .724, TRIM),
        (3.739, 3.817, .818, CREAM), (3.818, SPRING, .864, TRIM)
    ]:
        base.block((0, 0, (low+high)/2), w, w, high-low, color)
    for i in range(4):
        a = i*pi/2
        u, v = xy(a), xy(a+pi/2)
        # Inset border, bosses and diamond relief on the dado.
        for z in (.238, .582):
            base.block(.403*u+Vector((0,0,z)),
                       .023, .717, .024, TRIM, .005, a)
        for d in (-.346, .346):
            base.block(.403*u+d*v+Vector((0, 0, .41)), .023, .024, .35, TRIM, .005, a)
        for scale, offset in [(.126, .402), (.092, .409)]:
            def relief(s, t):
                ang = tau*s
                r = (1-t)*scale / (abs(sin(ang))+abs(cos(ang)))
                return (offset+.02*t)*u + r*sin(ang)*v + Vector((0,0,.41+r*cos(ang))), TRIM
            carving.grid(8, 1, relief)
    turns.rings((0, 0, 0), [
        (.755, .36, 0, .8), (.765, .382, 0, 1), (.802, .382, 0, 1),
        (.812, .348, 0, .86), (.824, .359, 0, .95), (.854, .362, 0, 1),
        (.885, .345, 0, 1), (.896, .307, 0, .91), (.92, .289, 0, .85),
        (.948, .291, 0, .91), (.958, .307, 0, 1), (.98, .305, 0, 1),
        (.99, .268, 0, .9), (1.016, .268, 0, .99), (1.038, .247, 0, .91),
        (1.07, .238, 0, 1), (1.1, .236, .013, 1), (1.15, .235, .018, 1),
        (1.87, .236, .018, 1), (3.18, .207, .016, 1), (3.272, .208, .014, 1),
        (3.289, .21, 0, .96), (3.308, .222, 0, .83), (3.321, .245, 0, 1),
        (3.348, .245, 0, .98), (3.362, .224, 0, .87), (3.41, .24, 0, .87),
        (3.54, .268, .015, .91), (3.663, .334, .008, .97), (3.694, .375, 0, 1),
    ], 120, CREAM, 20)
    # Two crowns of curling acanthus, alternating between the volutes.
    for row in range(2):
        for i in range(12):
            a = (i + row*.5)*tau/12
            def leaf(u, v):
                s = 2*u-1
                h = 3.362+row*.093+.21*v-.058*v**6
                w = .29*s*(.84+.16*sin(20*v))*(1-.61*v**4)
                r = .229 + row*.026 + .062*v + .069*v**4
                r += (.014*cos(s*9)+.012*(1-s*s))*sin(pi*v)
                return xy(a+w, r, h), tuple(t*(.73+.24*v+.035*cos(s*9)) for t in tint(CREAM))
            carving.grid(6, 7, leaf)
    for i in range(4):
        a = pi/4+i*pi/2
        for side in (-1, 1):
            path = []
            for k in range(19):
                t = k/18
                r, b = .114*(1-.84*t), 4.06-2*pi*t
                path.append(xy(a, .364+r*cos(b), 3.62+r*sin(b))+xy(a+pi/2, .059*side))
            carving.tube(path, [.038-.018*k/18 for k in range(19)], TRIM, 7)
    return [base.mesh('Lime_Dado', False), turns.mesh('Lime_FlutedShaft'), carving.mesh('Lime_Acanthus')]


def arch():
    """Individual voussoirs with recessed joints, a keystone and inset soffit."""
    stone, trim = Shape(), Shape()
    colors = (0xe8d8be, 0xeedec6, 0xf4e8d6, 0xf6e7d0, 0xf0ddc5)
    def band(b, a0, a1, sections, count, col):
        for (r0, z0), (r1, z1) in zip(sections, sections[1:]):
            def surface(u, v):
                a = a0+(a1-a0)*u
                r = r0+(r1-r0)*v
                return (cos(a)*r, z0+(z1-z0)*v, SPRING+sin(a)*r), col
            b.grid(count, 1, surface)
    for i in range(17):
        start, end = i*pi/17+.001, (i+1)*pi/17-.001
        key = i == 8
        low, high, d = (1.405, 2.122, .315) if key else (1.516, 1.994, .24)
        profile = [(low, -d+.01), (low+.013, -d), (high-.012, -d),
                   (high, -d+.011), (high, d-.011), (high-.012, d),
                   (low+.013, d), (low, d-.01), (low, -d+.01)]
        band(stone, start, end, profile, 5, CREAM if key else colors[i*3 % 5])
        for a in (start, end):
            first = len(stone.points)
            for r, z in profile[:-1]:
                stone.add((cos(a)*r, z, SPRING+sin(a)*r), TRIM)
            stone.faces.append(tuple(range(first, first+8)))
        for side in (-1, 1):
            # Recessed face between projecting strings of carved stone.
            profile = [(1.495, .232), (1.502, .268), (1.528, .276), (1.567, .256),
                       (1.573, .247), (1.587, .247), (1.593, .262), (1.618, .26),
                       (1.625, .228)]
            band(trim, start, end, [(r, side*z) for r, z in profile], 5, CREAM)
            band(trim, start, end, [(r, side*z) for r,z in [
                (1.854,.235), (1.863,.261), (1.89,.262), (1.914,.251), (1.927,.291),
                (1.979,.298), (2.01,.25), (2.01,.207)]], 5, CREAM)
            band(trim, start, end, [(1.525,.153*side), (1.488,.143*side),
                 (1.489,.121*side), (1.53,.105*side)], 5, TRIM)
    return [stone.mesh('Lime_Voussoirs', False), trim.mesh('Lime_Archivolt')]


def urn():
    vessel = Shape()
    vessel.rings((0, 0, 0), [
        (-.04,.31,0,.84),(.04,.31,0,.92),(.086,.265,0,.92),(.133,.262,0,.98),
        (.145,.208,0,.88),(.173,.181,0,1),(.207,.163,0,.9),(.31,.121,0,.9),
        (.38,.132,0,.99),(.408,.174,0,1),(.42,.157,0,.82),(.46,.222,.011,.9),
        (.55,.354,.031,1),(.663,.432,.028,1),(.727,.436,.013,.91),(.74,.437,0,.9),
        (.75,.46,0,1),(.793,.46,0,1),(.807,.435,0,.86),(.93,.344,0,.95),
        (.981,.345,0,1),(1.03,.38,0,.9),(1.06,.43,0,1),(1.115,.448,0,1),
        (1.139,.43,0,1),(1.139,.347,0,.92),(.91,.301,0,.48),(.848,.001,0,.31),
    ], 96, CREAM, 24)
    for side in (-1, 1):
        handle = [Vector((side*(.381+.213*sin(pi*i/14)), 0, .694+.354*i/14+.108*sin(pi*i/14)))
                  for i in range(15)]
        vessel.tube(handle, [.037+.014*cos(i*pi/7) for i in range(15)], CREAM, 9)
    return vessel.mesh('Lime_Campana')


def basin():
    """A flared, reeded bowl set into the leading edge of each bed."""
    bowl, soil = Shape(), Shape()
    bowl.rings((0,0,0),[
        (-.038,.38,0,.9),(.055,.38,0,1),(.064,.36,0,.84),(.09,.35,0,.98),
        (.122,.37,.01,.9),(.21,.445,.017,1),(.255,.46,.014,1),(.261,.46,0,.84),
        (.267,.467,0,.97),(.276,.488,0,1),(.318,.488,0,1),(.339,.475,0,1),
        (.341,.418,0,1),(.315,.409,0,.89),(.23,.375,0,.64)
    ], 112, CREAM, 28)
    soil.grid(36,1,lambda u,v: (xy(u*tau,.422*v,.32-.02*v),0xa78d6e))
    return bowl.mesh('Lime_Offering'), soil.mesh('Earth_Potting')


def statue(source):
    import angel
    base = Shape()
    x, z = LAYOUT['statue']
    for low, high, width in [(-.05,.078,1.65),(.078,.155,1.48),(.155,.205,1.34),
                              (.205,.245,1.184),(.245,.807,1.12),(.807,.846,1.18),
                              (.846,.882,1.24),(.882,.945,1.37),(.945,.975,1.31)]:
        base.block((0,0,(low+high)*.5), width, width, high-low, CREAM)
    place(base.mesh('Lime_Plinth',False),(x,-z,0))
    bpy.ops.import_scene.gltf(filepath=str(source))
    figure = next(o for o in bpy.context.selected_objects if o.type == 'MESH')
    data = figure.data
    data.transform(figure.matrix_world)
    zs = [v.co.z for v in data.vertices]
    factor = 2.76/(max(zs)-min(zs))
    data.transform(Matrix.Scale(factor,4) @ Matrix.Translation((0,0,-min(zs))))
    data.materials.clear()
    data.materials.append(bpy.data.materials['Marble'])
    data.name = 'Marble_Mother'
    color = data.color_attributes.new(name='Tint', type='BYTE_COLOR', domain='POINT')
    color.data.foreach_set('color_srgb', [1, .969, .915, 1] * len(data.vertices))
    figure.matrix_world = Matrix.Translation((x, -z, .967)) @ Matrix.Rotation(-.17, 4, 'Z')
    figure.name = data.name
    angel.build(figure)


def balustrade():
    """A low, continuous stone edge behind the five memory beds."""
    radius, count = LAYOUT['outerBed']+.61, 40
    half = radius * sin(pi/count)
    panel, urn, pier = Shape(), Shape(), Shape()
    for bottom, top, depth, color in [
        (-.13,.16,.315,SHADE), (.16,.215,.34,TRIM), (.215,.245,.294,CREAM),
        (.798,.834,.258,SHADE), (.834,.913,.339,TRIM), (.913,.928,.285,CREAM),
    ]:
        panel.block((0,0,(bottom+top)/2),2*half,depth,top-bottom,color,.008)
    for bottom, top, width, color in [
        (-.13,.17,.49,TRIM),(.17,.231,.435,SHADE),(.231,.866,.378,CREAM),
        (.866,.927,.423,TRIM),(.927,1.01,.493,CREAM),(1.01,1.033,.41,TRIM),
    ]:
        pier.block((0,0,(bottom+top)*.5),width,width,top-bottom,color,.009)
    urn.rings((0,0,0),[
        (.24,.102,0,.85),(.289,.106,0,1),(.302,.072,0,.84),
        (.34,.061,0,.8),(.373,.09,0,1),(.43,.088,0,.95),
        (.55,.057,0,.93),(.611,.044,0,.87),(.667,.046,0,.85),
        (.697,.071,0,.91),(.729,.081,0,1),(.746,.067,0,.85),
        (.755,.103,0,.92),(.807,.105,0,1)
    ], 12, TRIM)
    rail = panel.mesh('Lime_Parapet',False)
    spindle = urn.mesh('Lime_Baluster')
    post = pier.mesh('Lime_Pier',False)
    for i in range(count):
        a = tau*i/count
        p = xy(a,radius*cos(pi/count))
        place(rail,p,a+pi/2)
        place(post,xy(a-pi/count,radius),a-pi/count)
        for j in range(7):
            place(spindle,p+xy(a+pi/2,(j-3)*.296))


def paving():
    rng = Random(413)
    # The slabs in the centre are individually bevelled. The fine gold fillets
    # mark thresholds and the circular pavement of the statue court.
    widths = [1.08, 1.54, .78, 1.29]
    slabs = []
    for i, color in enumerate([0xf5e4c9, 0xdbcbb5, 0xeadbc6, 0xe2ceb3]):
        s = Shape()
        s.block((0,0,-.056), 1, 1, .112, color, .009)
        slabs.append(s.mesh('Paving_Slab'+str(i), False))
    for j in range(-12, 13):
        x = -11.5+rng.random()
        while x < 11.2:
            w = rng.choice(widths)
            u = x + w*.5
            if hypot(u, j*.86)<10.92:
                place(rng.choice(slabs), (u,j*.86,rng.uniform(-.004,-.001)), 0, (w-.003,.856,1))
            x += w
    rim = Shape()
    for side in (-1, 1):
        for i in range(12):
            y = -9.5+i
            rim.block((1.26*side,y,.001), .171,.996,.031,TRIM,.005)
            rim.block((1.151*side,y,.001), .038,.996,.027,SHADE,.003)
    x, z = LAYOUT['statue']
    for i in range(40):
        a = i*tau/40
        for r, width, col in [(1.83,.027,SHADE),(1.935,.16,TRIM),(2.04,.024,SHADE),(1.46,.015,GOLD)]:
            rim.grid(3, 1, lambda u, v: (xy(a+(.003+.994*u)*tau/40, r+width*(v-.5), .021)
                                         +Vector((x,-z,0)), col))
        rim.block(xy(a, 1.66, .009)+Vector((x,-z,0)),.14,.14,.016,TRIM if i%2 else SHADE,turn=.785+a)
    place(rim.mesh('Paving_Inlay',False))
    ground = Shape()
    ground.grid(1, 1, lambda u, v: (((u-.5)*100,(v-.5)*100,-.064),0x938264))
    place(ground.mesh('Earth_Subsoil'))
    soil = Shape()
    def slope(u, v):
        a = u*tau
        radius = 10.24 + 18*v
        rise = min(1,max(0,(radius-15.5)/5))
        hill = 1.47+.41*sin(a*11)+.28*cos(a*7)+.11*sin(a*37+v*8)
        y = .016-.081*max(0,1-36*v)+hill*rise
        return xy(a,radius,y), 0x506541 if rise else 0xe2d6b6
    soil.grid(160, 36, slope)
    for a, z, w, h in LAYOUT['islands']:
        soil.grid(56, 3, lambda u, v: ((a+w*cos(tau*u)*v,-z+h*sin(tau*u)*v,.13-.096*v**4),0xc5b190))
    place(soil.mesh('Earth_Beds'))


def build(source):
    col, arches, pot = column(), arch(), urn()
    crossing = LAYOUT['crossing']
    for x in LAYOUT['gate']:
        for part in col:
            place(part,(x, -crossing, 0))
    for x in LAYOUT['gate'][:-1]:
        for part in arches:
            place(part,(x+BAY/2, -crossing, 0))
    for x in LAYOUT['wings']:
        for z in LAYOUT['bays']:
            if z != crossing:
                for part in col:
                    place(part,(x,-z,0))
        for z in LAYOUT['bays'][:-1]:
            for part in arches:
                place(part,(x, -z-BAY/2,0),pi/2)
    for x,z in LAYOUT['urns']:
        place(pot,(x,-z,.014),.24 if x>0 else -.24)
    for part in basin():
        for x,z in LAYOUT['cuttings']:
            place(part,(x,-z,0))
    statue(source)
    paving()
    balustrade()
