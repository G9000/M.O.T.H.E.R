"""Reusable ramblers. Geometry curls the petals and folds the leaves along the midrib."""
from math import sin, cos, pi, tau, sqrt
from random import Random
from mathutils import Vector, Euler

from geometry import Shape, Z, xy, tint, mix, place


def rose(rng, index, distant=False):
    mesh = Shape()
    edge = tint([0xffcee0, 0xffe9db, 0xffaaba, 0xffddd6][index])
    heart = tint([0xaf3051, 0xbf6e58, 0xab1f4a, 0xbb4a67][index])
    for tier, (count, reach, rise, spread) in enumerate([
        (6, .98, .34, .89), (5, .8, .57, .97), (4, .53, .73, 1.25),
        (4, .32, .79, 1.41), (3, .18, .71, 1.65)
    ]):
        for i in range(count):
            angle = tau*(i+.22*rng.random())/count + tier*.87
            length = reach*rng.uniform(.86, 1.16)
            height = rise*rng.uniform(.84, 1.21)
            dye = mix(edge, heart, .067*tier+.075*rng.random())
            phase = rng.random()*tau

            def petal(u, t):
                s = u*2-1
                roll = t**5
                wave = sin(8*u+phase)+.53*cos(14*u+2*phase)
                r = length*(.072+.856*t+.15*sin(pi*t)) + roll*(.057+.057*s+.026*wave-.094*s*s)
                h = height*(.68*t+.32*t*t) - roll*(.108+.035*wave) - .14*t*s*s
                a = angle + (.66+.21*sin(phase))*t + spread*s*(.7+.43*sin(2.6*t)) + .021*wave
                return xy(a, r*.091, (.1+h)*.1), mix(heart, dye, min(1, .17+.84*t+.06*s))
            if not distant:
                mesh.grid(4 if tier < 3 else 3, 3, petal)
            elif tier < 2:
                mesh.grid(2, 1, petal)
    for i in range(5):
        mesh.grid(2, 1, lambda u, v: (xy(i*tau/5+(u-.5)*.7, .004+.061*v, .016*v),0x445725))
    return mesh.mesh('Rose_Rambler'+str(index))


def spray(rng, index, distant=False):
    """Five wands radiate from the same node. Branches are also visible edge on."""
    leaves = Shape()
    for k in range(5):
        a = tau*k/5+.17*rng.random()
        axis = xy(a, rng.uniform(.16,.32), rng.uniform(-.12,.225))
        stem = lambda t: axis*t + Z*(.039*sin(pi*t))
        # A thin rachis on the brown strip of the atlas.
        leaves.grid(1, 3, lambda u, v: (stem(v)+xy(a+pi/2, (u-.5)*.006),
                                         0x969355, (.41+u*.08,.015+v*.02)))
        for i in range(7):
            t = .16+.134*i
            p = stem(t)
            side = (-1 if i%2 else 1)
            b = a+(0 if i == 6 else side*rng.uniform(.58,1.25))
            size = rng.uniform(.085,.155)*(1.13-.21*t)
            along = (xy(b, .92,rng.uniform(-.46,.81))).normalized()
            across = (xy(b+pi/2,1,rng.uniform(-.81,.81))).normalized()
            tone = mix(tint([0x879b7f,0xb2c4aa,0x9eafa5][index]),tint(0xfff6cb),.19*t+.22*rng.random())
            def leaflet(u, v):
                pos = p + size*(v*along + (.56*(u-.5))*across +
                                Z*(.18*sin(pi*v)-.083*abs(2*u-1)+.03*sin(b+u*2)))
                return pos, tone, (.439+.246*u, .606+.369*v)
            leaves.grid(1 if distant else 2,1 if distant else 2,leaflet)
    return leaves.mesh('Leaf_Spray'+str(index), uv=True)


def fallen():
    b = Shape()
    rng = Random(95)
    for i in range(32):
        a = rng.random()*tau
        p = xy(a, rng.random()**1.91*.67, rng.uniform(0,.009))
        u = xy(rng.random()*tau, rng.uniform(.023,.046))
        v = xy(rng.random()*tau, rng.uniform(.028,.059))
        col = tint(rng.choice([0xffc1cc,0xffb2c6,0xe3889e,0xffd5d8,0xc27470]))
        def petal(s, t):
            x = s*2-1
            h = .006*x*x+.005*sin(pi*t)
            return p+u*(x*(.35+.48*sin(t*pi*.79)))+v*(t-.4)+Z*h, mix(col,tint(0xffeee2),.29*t)
        b.grid(2, 2, petal)
    return b.mesh('Rose_Fallen')


class Ramblers:
    def __init__(self):
        self.rng = Random(557)
        self.flowers = [rose(self.rng, i) for i in range(4)]
        self.leaves = [spray(self.rng, i) for i in range(3)]
        self.canes = Shape()

    def spray(self, p, size, up=Z):
        rng = self.rng
        normal = (up+xy(rng.random()*tau, .32)).normalized()
        rot = normal.to_track_quat('Z','Y') @ Euler((0,0,rng.random()*tau)).to_quaternion()
        place(rng.choice(self.leaves),p,rot.to_euler(),size)

    def cluster(self, p, up, size, n):
        rng = self.rng
        color = rng.randrange(4)
        for j in range(n):
            a = rng.random()*tau
            outward = (up+xy(a, rng.uniform(.28,1.2),rng.uniform(.18,.71))).normalized()
            length = rng.uniform(.078,.193)*size
            q = p+length*outward
            self.canes.tube([p,q], [.0031,.0022], 0x5c6126, 3)
            rot = outward.to_track_quat('Z','Y') @ Euler((0,0,rng.random()*tau)).to_quaternion()
            place(self.flowers[color if j%3 else rng.randrange(4)], q, rot.to_euler(),
                  size*rng.uniform(.54,1.12))

    def trail(self, path, normals, radius=.019, density=.47):
        rng = self.rng
        self.canes.tube(path,[radius*(1-.86*i/len(path)) for i in range(len(path))],0xaf986d)
        for j, p in enumerate(path):
            if rng.random() > density:
                continue
            n = normals[j]
            q = p+n*rng.uniform(.04,.2)
            self.canes.tube([p,q], [.007,.003],0x8f8d52,4)
            self.spray(q,rng.uniform(.77,1.34),n)
            if rng.random() < .47:
                self.cluster(q, n, rng.uniform(.63,1.09), rng.randint(1,5))

    def column(self, x, y):
        rng = self.rng
        p = Vector((x,y,0))
        for layer in range(3):
            twist = rng.uniform(4.6, 10.9)
            start = rng.random()*tau
            maximum = (3.87 if layer==0 else rng.uniform(1.48,4.3))
            points, directions = [], []
            for j in range(1+int(maximum/.125)):
                t = j*.125
                a = start + twist*(t/4+.043*sin(t*2.6))
                r = .28+.027*sin(t*6+start)+.32*max(0,min(1,(1.02-t)*4))+.19*max(0,min(1,(t-3.32)*2.1))
                points.append(p+xy(a,r,t))
                directions.append(xy(a,1,.062))
            self.trail(points, directions, .026 if layer==0 else .015, .45 if layer==0 else .32)

    def arch(self, x, y, turn):
        rng = self.rng
        axis, cross = xy(turn), xy(turn+pi/2)
        for side in [-1,1]:
            for layer in range(2):
                points, directions = [], []
                for j in range(39):
                    a = pi*j/38
                    b = 2.3*a+3*layer+side
                    r = 1.824+.235*sin(b)+.061*sin(11*a+side)
                    p = Vector((x,y,3.87)) + (axis*cos(a)+Z*sin(a))*r
                    p += cross*side*(.31+.047*sin(8*a+layer))
                    points.append(p)
                    directions.append((cross*side + Z*(.12+.68*sin(3*b))).normalized())
                self.trail(points,directions,.032,.56 if layer==0 else .44)
                for j in rng.sample(range(4,34),2):
                    top = points[j]
                    end = rng.randint(3,9)
                    self.trail([top+xy(a, .07*sin(i*.68), -.145*i) for i in range(end)],
                               [directions[j]]*end,.009,.63)

    def shrub(self, p, size, flowers=True):
        rng = self.rng
        for j in range(7):
            a = 2.399*j+rng.random()*.5
            height = size*rng.uniform(.4,1.2)
            v = xy(a,size*rng.uniform(.28,.69),height)
            q = p+v
            self.canes.tube([p,p+v*.41+Z*.124,q],[.012,.009,.004],0x82764d,4)
            self.spray(q,rng.uniform(.78,1.45),v.normalized())
            if j%2==1:
                self.spray(p+v*.59,.98)
            if flowers and rng.random()<.56:
                self.cluster(q,xy(a,.87,.42),rng.uniform(.76,1.2), rng.randint(2,5))
