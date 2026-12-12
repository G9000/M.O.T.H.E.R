"""Planting plan. The outer meadow is kept low for the runtime's memory flowers."""
import json
from math import cos, sin, pi, tau, sqrt, hypot
from random import Random
import struct

import numpy as np
from mathutils import Vector, Matrix

from geometry import ART, LAYOUT, Shape, place, xy, Z, tint, mix
from flowers import Ramblers, fallen


def groundcover(file, name, variant=0):
    """Read just position and UVs from the existing packed Poly Haven cuttings."""
    data = (ART / (file+'.glb')).read_bytes()
    end = 20+struct.unpack_from('<I', data, 12)[0]
    doc = json.loads(data[20:end])
    prim = doc['meshes'][variant]['primitives'][0]
    def attribute(index, width):
        attr = doc['accessors'][index]
        view = doc['bufferViews'][attr['bufferView']]
        start = end+8+view['byteOffset']+attr.get('byteOffset',0)
        return np.frombuffer(data, dtype={5123:'<u2',5126:'<f4'}[attr['componentType']],
                             count=attr['count']*width, offset=start).reshape(-1,width)
    mesh = Shape()
    for (x,y,z), (u,v) in zip(attribute(prim['attributes']['POSITION'],3),
                               attribute(prim['attributes']['TEXCOORD_0'],2)):
        mesh.add((x,-z,y),0xf1f8d2,(u,1-v))
    mesh.faces = attribute(prim['indices'],1).reshape(-1,3).tolist()
    return mesh.mesh(name,uv=True)


def crown(rng, index):
    # Leaf sprays on the canopies form discontinuous clouds. Pale tips on
    # the outer branches and deep green interiors keep the silhouette open.
    shape = Shape()
    low = tint([0x263c24,0x27371f,0x1b3529][index])
    high = tint([0x839348,0x9d9e49,0x5e8449][index])
    for j in range(26):
        root = xy(rng.random()*tau, sqrt(rng.random())*.78, rng.uniform(-.46,.46))
        branch = xy(rng.random()*tau,.39,rng.uniform(-.27,.36))
        for i in range(10):
            t = i/10
            a = rng.random()*tau
            p = root+branch*t + xy(a,rng.random()*.16,rng.uniform(-.13,.13))
            u = xy(a, rng.uniform(.049,.123),rng.uniform(-.058,.103))
            v = xy(a+pi/2, rng.uniform(.026,.064), rng.uniform(-.043,.05))
            color = mix(low,high, min(1,max(0,.27+.29*p.z+.23*t+rng.uniform(-.27,.31))))
            k = len(shape.points)
            for loc in (p-u*.43,p-v,p+u*.62-v*.68,p+u,p+u*.55+v*.73,p+v):
                shape.add(loc,color)
            shape.faces.append(tuple(range(k,k+6)))
    return shape.mesh('Grove_Crown'+str(index),False)


def tree(rng, variant, crowns):
    s = Shape()
    twigs = Random(83+variant)
    def limb(path,radii,n):
        # Catmull-Rom sections with tapering, asymmetric forks. Use a
        # separate stream for twigs so editing a branch keeps the grove fixed.
        pts, widths = [], []
        for j in range(len(path)-1):
            a,b,c,d = path[max(0,j-1)],path[j],path[j+1],path[min(len(path)-1,j+2)]
            for k in range(4):
                t = k/4
                p = b+.5*t*((c-a)+t*((2*a-5*b+4*c-d)+t*(3*b-a-3*c+d)))
                pts.append(p+xy(twigs.random()*tau, .05*radii[j]))
                widths.append((1-t)*radii[j]+t*radii[j+1])
        s.tube([*pts,path[-1]],[*widths,radii[-1]],color,n)
    main = [xy(.32*variant+.63*i,.096*i,1.09*i-.21) for i in range(8)]
    color = [0xddd1bd,0xdac1a4,0xb4af98][variant]
    limb(main,[.65,.41,.331,.289,.232,.185,.084,.019],12)
    for j in range(7):
        a = j*2.399
        s.tube([main[1],xy(a,.47,.16),xy(a,1.1,-.19)],[.22,.22,.067],color,7)
    blocks = []
    for j in range(13):
        h = 2+j%5
        base = main[h]
        a = 2.399*j+variant*1.27
        l = rng.uniform(2.1,4.65)
        tip = xy(a,l,rng.uniform(4.21,6.32)+.56*h)
        middle = .54*(tip-base)+base+xy(a+pi/2,rng.uniform(-.57,.57),-.31)
        path = [base,base*.47+middle*.53+Z*.19+xy(a+pi/2,.21),middle,
                tip*.63+middle*.37-Z*.28+xy(a-pi/2,.19),tip]
        limb(path,[.147,.109,.071,.044,.011],7)
        for side in (-1,1):
            k = rng.choice([1,2,3])
            shoot = path[k]+xy(a+side*.85,rng.uniform(.8,2.3),rng.uniform(.93,2.05))
            elbow = .62*shoot+.38*path[k]-Z*.32
            limb([path[k],elbow,shoot],[.066,.036,.009],5)
            tail = elbow.lerp(shoot,.38)
            for fork in (-1,1):
                branch = shoot+xy(a+fork*1.27,twigs.uniform(.42,.85),-.27)
                s.tube([tail,tail.lerp(branch,.67)+Z*.14,branch],[.023,.014,.003],color,4)
            blocks.append((shoot,rng.choice(crowns),rng.uniform(1.07,1.67)))
        blocks.append((tip,rng.choice(crowns),rng.uniform(1.32,2.17)))
    return s.mesh('Wood_Oak'+str(variant)),blocks


def groves(rng):
    crowns = [crown(rng, i) for i in range(3)]
    trees = [tree(rng,i,crowns) for i in range(3)]
    def oak(p, angle, size):
        rotation = Matrix.Rotation(angle,3,'Z')
        trunk, tufts = rng.choice(trees)
        place(trunk,p,angle,size)
        for point, leaves, r in tufts:
            at = p+size*(rotation@point)
            yaw = rng.random()*tau
            shaft = Vector((at.x+.68*at.z,at.y+.24*at.z))
            if at.xy.length < 15.2 and min((shaft-Vector(center)).length for center in
                    [(0,3.35),(.15,-5.8),(2.8,-.35),(-4.23,-3.6)]) < 2.5:
                continue
            place(leaves,at,yaw,size*r*(.85 if at.xy.length < 15.2 else 1.0))
    for i in range(24):
        a = (i+rng.uniform(-.25,.25))*tau/24
        if i==6:
            a+=.188
        p = xy(a,rng.uniform(15.55,17.83))
        oak(p,rng.random()*tau,rng.uniform(.94,1.67))
        for k in range(16):
            bush = xy(a+rng.uniform(-.11,.11),rng.uniform(15.6,18.1),rng.uniform(.2,2.78))
            place(rng.choice(crowns),bush,rng.random()*tau,rng.uniform(.87,2.16))
    # The inner trees shelter both walks. Leave a gap in the western canopy
    # for a shaft of sunlight to fall on the statue.
    for x,y,s in [(-3.35,-6.9,1.21),(3.66,-6.62,1.32),(-7.36,-1.17,1.24),
                  (7.19,1.28,1.28),(-3.92,6.85,.73),(3.92,6.91,.74)]:
        oak(Vector((x,y,0)),rng.random()*tau,s)
    for i in range(36):
        a = rng.random()*tau
        pos = xy(a,rng.uniform(4.8,12.3),rng.uniform(6.25,9.94))
        if pos.x < -1.8:
            continue
        place(rng.choice(crowns),pos,rng.random()*tau,rng.uniform(1.65,3.03))
    # The staggered understory hides the edge of the distant ground plane.
    shrubs = Random(115)
    for i in range(174):
        a = tau*(i+shrubs.random()*.74)/174
        p = xy(a,shrubs.uniform(17.1,20.4),shrubs.uniform(.84,1.63))
        place(shrubs.choice(crowns),p,shrubs.random()*tau,shrubs.uniform(1.34,2.42))


def meadow():
    # Fine, low leaves between the planted specimens. Keep their roots on
    # the soil, including where the path falls away from the terraced edge.
    rng = Random(846)
    drift = Shape()
    for i in range(46):
        point = xy(rng.random()*tau, rng.random()*.38)
        for j in range(4):
            a = 2.399*j+2*i
            length, height = rng.uniform(.053,.19),rng.uniform(.073,.195)
            color = tint(rng.choice([0x66712e,0x487439,0x485930,0x8e913e,0x526638]))
            def blade(u,v):
                s = (u-.5)*(.004+.029*sin(v*pi))
                offset = xy(a,length*v*v,height*(v+.36*sin(v*pi)))
                return point+offset+xy(a+pi/2,s),mix(tint(0x24341d),color,v**.69)
            drift.grid(1,2,blade)
    grass = drift.mesh('Grove_Meadow')
    flowers = Shape()
    for i in range(8):
        a = i*2.399
        p = xy(a,.058*sqrt(i))
        q = p+xy(a,.085,rng.uniform(.115,.33))
        flowers.tube([p,q],[.003,.0018],0x535c2b,3)
        for j in range(7):
            angle = j*tau/7
            def ray(u,v):
                center = q+xy(angle,.037*v,.009*v)
                return center+xy(angle+pi/2,(u-.5)*.019*v), 0xfff4dc if v else 0xe49b27
            flowers.grid(1,1,ray)
    aster = flowers.mesh('Rose_Asters')
    for i in range(950):
        a = rng.random()*tau
        at = xy(a,rng.uniform(10.57,15.53),.014)
        place(grass,at,rng.random()*tau,rng.uniform(.93,1.91))
        if i%7==0:
            place(aster,at,rng.random()*tau,rng.uniform(.78,1.39))
    for x,z,w,h in LAYOUT['islands']:
        for i in range(66):
            a = tau*rng.random()
            at = Vector((x+w*cos(a),-z+h*sin(a),.042))
            if any(hypot(at.x-u,at.y+v)<.46 for u,v in LAYOUT['cuttings']):
                continue
            place(grass,at,rng.random()*tau,rng.uniform(.57,1.46))
            if i%4==0:
                place(aster,at,rng.random()*tau,rng.uniform(.73,1.31))
    for x,z in LAYOUT['cuttings']:
        for i in range(8):
            p = xy(i*tau/8,.227,.312)+Vector((x,-z,0))
            place(grass,p,rng.random()*tau,rng.uniform(.38,.62))
            if i%2==1:
                place(aster,p,rng.random()*tau,rng.uniform(.31,.53))


def build():
    rng = Random(6127)
    groves(rng)
    meadow()
    roses = Ramblers()
    crossing = LAYOUT['crossing']
    for x in LAYOUT['gate']:
        roses.column(x,-crossing)
    for x in LAYOUT['gate'][:-1]:
        roses.arch(x+1.75,-crossing,0)
    for x in LAYOUT['wings']:
        for z in LAYOUT['bays']:
            if z != crossing:
                roses.column(x,-z)
        for z in LAYOUT['bays'][:-1]:
            roses.arch(x,-z-1.75,pi/2)
    print('Arcade planted',flush=True)
    fern = groundcover('fern_02','Fern_Bracken',1)
    grass = groundcover('grass_medium_01','Grass_Sedge')
    petals = fallen()
    def ground(p, large=False):
        place(fern if large else grass, p,rng.random()*tau,
              rng.uniform(.85,2.15) if large else rng.uniform(.49,1.18))
    for x,z in LAYOUT['urns']:
        roses.shrub(Vector((x,-z,.98)),.51)
        for j in range(7):
            a = j*2.39
            p = Vector((x,-z,1.15))
            path = [p+xy(a,.11+i*.074,.11*sin(i*.65)-.013*i*i) for i in range(9)]
            roses.trail(path,[xy(a)]*len(path),.012,.55)
    for x,z,w,h in LAYOUT['islands']:
        for j in range(round(w*h*9)):
            a, r = rng.random()*tau, rng.uniform(.07,.93)
            p = Vector((x+w*r*cos(a), -z+h*r*sin(a),.033))
            if any(hypot(p.x-u,p.y+v)<1.45 for u,v in LAYOUT['cuttings']):
                continue
            if any(hypot(p.x-u,p.y+v)<.52 for u,v in LAYOUT['urns']):
                continue
            roses.shrub(p,rng.uniform(.43,1.61)*(1.17-.46*r),j%5!=0)
        for j in range(round(w*h*38)):
            a, r = rng.random()*tau, rng.uniform(.45,1.067)
            p = Vector((x+w*r*cos(a),-z+h*r*sin(a),.044))
            if any(hypot(p.x-u,p.y+v)<.64 for u,v in LAYOUT['cuttings']):
                continue
            ground(p,j%3==0)
    for x in LAYOUT['gate']:
        for side in (-1,1):
            p = Vector((x+side*.59,-crossing,0))
            roses.shrub(p,.57)
            for i in range(9):
                ground(p+xy(rng.random()*tau,.28), i%3==0)
    for side in (-1,1):
        for i in range(7):
            a = rng.uniform(-.6,1.86)*side
            roses.shrub(Vector((0,3.35,0))+xy(pi/2+a,1),rng.uniform(.52,1.06))
        for i in range(16):
            ground(Vector((0,3.35,0))+xy(side*1.29+i*.159,1.04),True)
    for i in range(54):
        a = (i+rng.random())*tau/54
        roses.shrub(xy(a,rng.uniform(14.76,15.28)),rng.uniform(.68,1.68),i%3!=0)
    for i in range(690):
        ground(xy(rng.random()*tau,rng.uniform(10.35,15.19),.014), i%7==0)
    for i in range(172):
        p = xy(rng.random()*tau,rng.uniform(.42,10.23),.008)
        if i<40:
            p = Vector((rng.uniform(-1.21,1.21),rng.uniform(-9.4,-2.16),.009))
        place(petals,p,rng.random()*tau,rng.uniform(.49,1.25))
    # Small, pale sprays follow the archivolts. A few continue down the
    # jambs, with gaps left between them so the stone flutes remain visible.
    for side in (-1, 1):
        for i in range(13):
            angle = .22+i*.109
            p = Vector((side*1.83*cos(angle),-crossing-.38,3.88+1.83*sin(angle)))
            direction = xy(-pi/2+.32*sin(5*angle),1,.12)
            q = p+direction*rng.uniform(.01,.19)
            roses.canes.tube([p,q],[.014,.005],0x76613a,4)
            roses.cluster(q,direction,rng.uniform(.91,1.23),rng.randint(3,7))
        for j in range(22):
            t = j/21
            a = t*6.48+side*1.23
            anchor = Vector((1.75*side,-crossing, .79+t*3.07))
            p = anchor+xy(a,.36 if t<.87 else .47)
            direction = xy(a,.94,.33)
            roses.spray(p,.83,direction)
            if sin(a)<.19:
                roses.cluster(p,direction,rng.uniform(.69,1.05),rng.randint(2,6))
        # Smaller blooms below the opening. Leave the central aisle and
        # the sightline from the two entrance pots clear.
        for j in range(13):
            a = pi*(.15+.69*j/12)
            root = Vector((side*(2.1+.36*cos(a)), -crossing-.53, .06))
            length = rng.uniform(.41,1.33)
            direction = Vector((side*.45*cos(a),-.64,.53)).normalized()
            tip = root+length*Z+.37*direction
            shoot = root+.69*length*Z+xy(2.399*j,.14)
            roses.canes.tube([root,shoot,tip],[.008,.005,.0035],0x928847,5)
            roses.spray(root.lerp(shoot,.48),.75,direction)
            roses.spray(tip,.76,direction)
            roses.cluster(tip,direction,rng.uniform(.57,.83),rng.randint(4,8))
            roses.cluster(shoot,direction,.58,4)
            ground(root+.18*direction,j%3==0)
    # Tuck small wild roses into the joints of the perimeter stonework.
    for i in range(40):
        angle = (i-.5)*tau/40
        p = xy(angle,LAYOUT['outerBed']+.61,1.035)
        for j in range(rng.randint(1,3)):
            a = angle+pi+rng.uniform(-1.32,1.32)
            path = [p+xy(a,.08+.069*k,.14*sin(k*.63)-.012*k*k) for k in range(9)]
            roses.trail(path,[xy(a)]*len(path),.009,.58)
        for j in range(6):
            ground(xy(angle+rng.uniform(-.068,.068),rng.uniform(14.97,15.25),.02),j%3==0)
    place(roses.canes.mesh('Wood_Canes'))
