"""The six-winged guardian. Dimensions are metres in the plinth's local frame."""
from math import cos, exp, pi, sin, tau
from random import Random

import bpy
from mathutils import Vector, Matrix

from geometry import Shape, place, tint, mix

IVORY = 0xfff7ea
PEARL = 0xfff9f7
GOLD = 0xe2b573

# Each pair has a bent leading edge and a fan of flight feather tips.
# Positive local Y folds behind the shoulder. The long lower quills curl in.
WINGS = [
    ('Crown', [
        (.09,.13,2.03),(.33,.20,2.46),(.60,.34,2.88),(.84,.42,3.04),
        (1.11,.42,3.07),(1.36,.37,3.03),(1.56,.31,2.93)], [
        (.27,.24,1.89),(.50,.33,2.11),(.81,.48,2.32),(1.10,.56,2.45),
        (1.44,.55,2.54),(1.62,.49,2.51),(1.83,.38,2.43),(2.09,.26,2.29),
        (2.34,.16,2.31)]),
    ('Mantle', [
        (.10,.14,1.88),(.36,.29,2.04),(.64,.46,2.20),(.91,.57,2.26),
        (1.12,.61,2.25),(1.38,.59,2.20),(1.58,.53,2.10)], [
        (.35,.30,1.49),(.62,.41,1.61),(.94,.60,1.71),(1.24,.70,1.75),
        (1.44,.73,1.71),(1.69,.63,1.56),(1.94,.45,1.39),(2.20,.29,1.22),
        (2.41,.16,1.26)]),
    ('Train', [
        (.09,.15,1.72),(.35,.28,1.76),(.57,.42,1.72),(.77,.53,1.63),
        (.93,.57,1.52),(1.10,.58,1.41),(1.26,.54,1.28)], [
        (.42,.35,1.13),(.59,.46,1.08),(.78,.63,.98),(.96,.76,.89),
        (1.06,.73,.76),(1.14,.66,.65),(1.24,.48,.45),(1.41,.34,.31),
        (1.62,.21,.55)]),
]


def curve(knots, t):
    u = min(1, max(0, t)) * (len(knots)-1)
    i = min(int(u), len(knots)-2)
    s = u-i
    a, b, c, d = [knots[max(0, min(len(knots)-1, j))] for j in (i-1, i, i+1, i+2)]
    return b + .5*s*((c-a) + s*((2*a-5*b+4*c-d) + s*(3*(b-c)+d-a)))


def oval(mesh, p, radii, color, steps=10, layers=7, transform=None):
    p = Vector(p)
    for j in range(layers+1):
        v = pi*(j/layers-.5)
        r = max(.004, cos(v))
        for i in range(steps):
            a = tau*i/steps
            delta = Vector((cos(a)*r*radii[0], sin(a)*r*radii[1], sin(v)*radii[2]))
            mesh.add(p+(transform @ delta if transform else delta), color)
        if j:
            mesh.bridge(len(mesh.points)-2*steps, steps)


def feather(mesh, root, bend, tip, width, shade, flight):
    """Taper a fluted, convex cross section along a curved shaft."""
    cross = [(-1, 0),(-.57,.27),(-.11,.34),(0,.44),(.12,.33),(.64,.23),
             (1,0),(.58,-.21),(0,-.31),(-.57,-.22)]
    if not flight:
        cross = [(-1,0),(-.51,.23),(0,.33),(.52,.21),(1,0),(0,-.27)]
    stations = (0,.085,.19,.34,.52,.68,.80,.88,.95,1) if flight else (0,.15,.34,.57,.75,.91,1)
    for j, u in enumerate(stations):
        pos = root*(1-u)**2+2*u*(1-u)*bend+tip*u*u
        axis = ((bend-root)*(1-u)+(tip-bend)*u).normalized()
        side = Vector((-axis.z,0,axis.x)).normalized()
        front = axis.cross(side).normalized()
        breadth = width*(.012+sin(pi*u**.76)**(.69 if flight else .46))
        for a,b in cross:
            tone = shade*(.89+.11*sin(.5*pi*u))*(1-.13*abs(a)**3)
            color = mix(tint(IVORY),tint(0xffede9),u*u)
            mesh.add(pos+breadth*(a*side+b*front), tuple(min(1,tone*c) for c in color))
        if j:
            mesh.bridge(len(mesh.points)-2*len(cross),len(cross))


def wing(shape, lead, tips, tier, hand, rng):
    def control(points):
        return [Vector((hand*x,y+.230*exp(-((x-.395)/.30)**2),z+hand*(.019*x-.018*tier*x*x)))
                for x,y,z in points]
    ridge, edge = control(lead), control(tips)
    def at(t, u):
        a, b = curve(ridge,t), curve(edge,t)
        arc = sin(pi*u)*(.072+.15*t)
        return a.lerp(b,u)+Vector((hand*arc*(1.1-t), -.042*sin(pi*u), arc*(.35+.58*t)))

    # The folded bone joins the scapula to the first row of coverts.
    for j in range(29):
        t = j/28
        center = at(t,.15)
        axis = (at(t+.01,.15)-at(t-.01,.15)).normalized()
        side = Vector((-axis.z,0,axis.x)).normalized()
        front = axis.cross(side).normalized()
        scale = (.80+.20*sin(t**.78*pi))*(.98-t**6*.94)
        for i in range(10):
            v = tau*i/10
            shape.add(center+scale*(.122*cos(v)*side+.082*sin(v)*front), 0xf5e5d8)
        if j:
            shape.bridge(len(shape.points)-20,10)
    for layer, (count,low,high,w,offset) in enumerate([
        (20,.055,1.00,.117,.00), (21,.02,.72,.099,-.042),
        (22,-.042,.48,.084,-.071), (21,-.075,.28,.071,-.078),
        (18,.015,.55,.099,.061),
    ]):
        for i in range(count):
            t = min(1,max(0,(i+rng.uniform(-.16,.16)+.3*(layer%2))/(count-1)))
            start = at(t,low)
            end = at(t+.038*layer*(1-t),high+rng.uniform(-.082,.02))
            shift = Vector((0,offset,0))
            root = start + shift*.65
            tip = end + shift + Vector((hand*rng.uniform(-.032,.032),rng.uniform(-.014,.014),rng.uniform(-.033,.027)))
            mid = at(t+.022*layer*(1-t),(low+high)*.5)
            bend = mid*2-(start+end)*.5+shift*1.4
            feather(shape,root,bend,tip,w*rng.uniform(.91,1.07)*(.84+.16*sin(pi*t)),
                    rng.uniform(.94,1.055),layer==0)


# The reference veil comes down over the eyes. Sculpt the lower face and
# turn the head gently toward the open hand, keeping the original neck.
PIVOT = Vector((0,.021,2.505))
BOW = Matrix.Rotation(.24,3,'Z') @ Matrix.Rotation(.09,3,'Y') @ Matrix.Rotation(.245,3,'X')


def head(delta):
    return PIVOT+BOW@Vector(delta)


def cameo(figure):
    for v in figure.data.vertices:
        x,y,z = v.co
        if z > 2.28 and abs(x) < .21:
            f = min(1,(z-2.28)/.065)
            v.co = (x*(1-.45*f),y*(1-.43*f)+.032*f,z-(z-2.28)*f*.32)
    figure.data.update()
    face = Shape()
    # vertical position, half-width, depth, centre of each horizontal slice
    rows = [(-.181,.002,.001,-.070),(-.173,.041,.05,-.061),
            (-.150,.074,.096,-.025),(-.107,.094,.128,-.001),
            (-.065,.112,.147,.008),(-.016,.124,.156,.012),
            (.047,.126,.160,.013),(.108,.12,.153,.018),(.168,.04,.09,.019)]
    sections = [Vector(row) for row in rows]
    for j in range(68):
        z, width, depth, cy = curve(sections, (.75*(j/67)**1.15 + .25*(j/67)**12))
        for i in range(80):
            a = tau*(i/80-.5)
            x = sin(a)*width
            y = cy-cos(a)*depth
            u = abs(x)
            def g(cx,cz,w,h):
                return exp(-((u-cx)/w)**2-((z-cz)/h)**2)
            # A continuous profile keeps the lips, ala and cheeks in one mesh.
            seam = -.107+.003*exp(-((u-.014)/.009)**2)-.003*(u/.042)**2
            color = tint(IVORY)
            if cos(a)>0:
                y -= .008*g(.066,-.045,.032,.035)+.006*g(0,-.144,.031,.014)
                y -= .036*g(0,-.041,.016,.054)+.026*g(0,-.066,.018,.016)
                y -= .012*g(.018,-.071,.011,.010)
                y += .006*g(.012,-.078,.007,.004)+.003*g(0,-.088,.005,.011)
                y -= .010*g(.012,seam+.005,.022,.006)+.012*g(.004,seam-.008,.028,.008)
                y += .004*g(.007,seam,.029,.0025)+.003*g(.041,seam,.008,.005)
                cut = .62*g(.008,seam,.030,.0025)+.31*g(.013,-.077,.007,.004)
                color = mix(color,tint(0x765044),cut)
            face.add(head((x,y,z)),color)
        if j:
            face.bridge(len(face.points)-160,80)
    return face


def daisy(sh, p, n, r, rng, petals=8):
    axis = n.orthogonal().normalized()
    tangent = n.cross(axis).normalized()
    offset = rng.uniform(0,tau)
    for i in range(petals):
        a = offset+(i+rng.uniform(-.08,.08))*tau/petals
        u = cos(a)*axis+sin(a)*tangent
        v = n.cross(u)
        frame = Matrix((u+n*.18,v,n)).transposed()
        oval(sh,p+u*(r*.57)+n*(.08*r),(.47*r,.225*r,.13*r),
             rng.choice([PEARL,IVORY,0xffede7]),6,4,frame)
    oval(sh,p+n*(r*.22),(r*.23,)*3,GOLD,8,5)


def veil(rng):
    silk, wreath = Shape(), Shape()
    color = 0xfff7f2
    # A pleated hood, a scalloped embroidered brow and a falling train.
    def hood(a, t):
        b = t*(1.51+.142*cos(a)+.04*cos(a*14))
        drape = .006*t*t*cos(18*a)+.006*sin(9*a+t)*t
        return head((sin(a)*(.192+drape)*sin(b),.022-cos(a)*(.235+drape)*sin(b),
                     .268*cos(b)+.018))
    silk.grid(100,18,lambda u,v:(hood(tau*u,max(.001,v)),color))
    def seam(a):
        return hood(a,1)
    # Leave the face open below the circlet. Fullness follows the shoulders.
    def fall(t,h):
        angle = 1.02+.59*min(1,max(0,(h-.21)/.29))**1.5
        a = (2*t-1)*(pi-angle)+pi
        x0 = sin(a)
        y0 = -cos(a)
        b = curve(train,h)
        wave = sin(19*a+4*h+3*sin(4*h))+.42*cos(32*a-6*h)
        x = x0*(b.x+.034*wave)+.07*sin(5*h+a*2)*h
        y = .078+y0*(b.y+.028*wave)+.038*h+.037*wave+.075*h*h
        z = b.z+h*h*(.302*abs(x0)+.073*sin(5*a)+.062*cos(7*a+4))
        if h<.21:
            return seam(a).lerp(Vector((x,y,z)),h/.21)
        return Vector((x,y,z))
    train = [Vector(p) for p in ((.189,.208,2.48),(.218,.212,2.37),
             (.372,.273,2.19),(.437,.31,2.06),(.505,.346,1.79),(.478,.377,1.54),
             (.530,.454,1.17),(.510,.586,.85),(.567,.659,.33))]
    silk.grid(104,50,lambda t,h:(fall(t,h),color))
    border = [seam((i/56-.5)*2.04) for i in range(57)]
    wreath.tube(border,[.006]*len(border),GOLD)
    for idx,t in enumerate((0,1)):
        trim = [fall(t,i/50) for i in range(51)]
        wreath.tube(trim,[.008]*len(trim),0xf4d49d)
        for j in range(1,14):
            p=fall(t,j/36)
            if j in (4,9,12):
                daisy(wreath,p,Vector((.4-idx*.8,-1,.16)).normalized(),rng.uniform(.022,.04),rng)
        # A pair of loose locks beside each cheek.
        for lock in range(3):
            path=[]
            for j in range(32):
                h=j/31
                p=fall(t,h*.41)
                p.x+=(1-idx*2)*(.014*lock-.04-.07*h+.018*sin(13*h+lock))
                p.y-=.013+lock*.012+.105*h
                p.z+=lock*.017
                path.append(p)
            wreath.tube(path,[.015*(1.01-(j/31)**4) for j in range(32)],0xe7d2b8,7)
    hem=[fall(j/104,1) for j in range(105)]
    wreath.tube(hem,[.009]*len(hem),0xeed9bd)
    for j in range(-8,9):
        a=j*.172
        p=hood(a,.87+.044*cos(a*4))
        n=BOW@Vector((sin(a),-cos(a),.32)).normalized()
        daisy(wreath,p,n,.047 if j%3==0 else rng.uniform(.024,.035),rng)
    for i in range(-16,17):
        a=i*.068
        p=seam(a)
        oval(wreath,p-Vector((0,0,.005)),(.005,)*3,PEARL,6,4)
    return silk,wreath


def seal(at):
    """The six-feather emblem in shallow relief on the front of the plinth."""
    relief = Shape()
    for sign in (-1,1):
        for z,angle in ((.17,1),(.01,0),(-.17,-1)):
            for i in range(4):
                reach = (.128 if angle else .224)-.021*i
                root = Vector((sign*.036,-.575,.526+.023*angle))
                bend = Vector((sign*(.18-.022*i),-.596,.526+angle*.075-.035))
                tip = Vector((sign*reach,-.569,.526+z-.018*i))
                feather(relief,root,bend,tip,.027, .76+.06*i,False)
    oval(relief,(0,-.575,.526),(.039,.022,.039),GOLD,20,12)
    place(relief.mesh('Marble_Seal'),at)


def jewel(at):
    mat = bpy.data.materials.new('Pearl')
    if not mat.node_tree:
        mat.use_nodes = True
    bsdf = mat.node_tree.nodes['Principled BSDF']
    bsdf.inputs['Base Color'].default_value = (.97,.78,.72,1)
    bsdf.inputs['Roughness'].default_value = .19
    bsdf.inputs['Metallic'].default_value = .35
    bsdf.inputs['Coat Weight'].default_value = .54
    bsdf.inputs['Emission Color'].default_value = (1,.74,.53,1)
    bsdf.inputs['Emission Strength'].default_value = .57
    pearl = Shape()
    oval(pearl,(0,0,0),(.103,)*3,PEARL,32,22)
    place(pearl.mesh('Pearl_Heart'),at)


def build(figure):
    rng = Random(613)
    at = figure.matrix_world.translation
    face = cameo(figure)
    silk, wreath = veil(rng)
    for name,part in [('Face',face),('Veil',silk),('Blossoms',wreath)]:
        place(part.mesh('Marble_'+name),at,figure.rotation_euler)
    for i,(name,bone,tips) in enumerate(WINGS):
        for direction,label in [(-1,'L'),(1,'R')]:
            shape = Shape()
            wing(shape,bone,tips,i,direction,rng)
            place(shape.mesh('Marble_Wing'+name+label),at)
    seal((at.x,at.y,0))
    jewel(figure.matrix_world @ Vector((.405,-.572,2.306)))
