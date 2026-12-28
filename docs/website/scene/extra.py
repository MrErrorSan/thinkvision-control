# usage: extra.py keys|cable <shots> <width> <spp>
from pathlib import Path
_s=(Path(__file__).parent/'scene.py').read_text(encoding='utf8')
def cut(a,b):return _s[_s.index(a):_s.index(b)]
exec(_s[:_s.index('# room')].replace("cams=a[0].split(',')","which=a[0]"))
T=.74 if which=='keys' else 0
exec(cut('# screens',"monitor('hp'"));exec(cut('def lamp(','sun=lamp'))
def on(n,v=1):EM[n][0].inputs[1].default_value=v
def laptop(n,img,x,y,rz):
    e=bpy.data.objects.new(n,None);C.objects.link(e);e.location=(x,y,T);e.rotation_euler=(0,0,rz)
    box('b',(.314,.222,.014),(0,0,.008),alu,.005,e);box('k',(.274,.098,.002),(0,.036,.0155),black,.001,e);box('t',(.115,.07,.001),(0,-.062,.0153),dark,.001,e)
    for r in range(5):
        for c in range(14):box('k',(.0165,.0155,.002),(-.1275+c*.0196,.0725-r*.0185,.0172),dark,.001,e,seg=2)
    p=bpy.data.objects.new(n+'p',None);C.objects.link(p);p.parent=e;p.location=(0,.112,.014);p.rotation_euler=(math.radians(-17),0,0)
    box('l',(.314,.006,.19),(0,.003,.095),alu,.003,p);box('z',(.308,.001,.184),(0,-.0004,.095),black,.001,p);s=screen(n,img,.297,.167,p,-.0012);s.location=(0,0,.097);on(n);return e
S.world=bpy.data.worlds.new('w');S.world.use_nodes=True;bg=S.world.node_tree.nodes['Background'];bg.inputs[1].default_value=0
k=bpy.data.cameras.new('c');co=link(bpy.data.objects.new('c',k));S.camera=co
if which=='keys':
    box('wall',(9,.1,4),(0,.62,1.6),wall,0);box('top',(4,1.6,.036),(0,-.2,T-.018),wood,.012)
    monitor('p32','ot.png',.697,.392,0,.3,.1,0);on('p32')
    laptop('la','ot.png',-.62,.12,math.radians(20));laptop('lb','ed.png',.62,.12,math.radians(-20))
    box('pad',(.56,.2,.03),(0,-.36,T+.016),dark,.012)
    kw=mat('kw','dcded8',.75);ko=mat('ko','e8571c',.75)
    ink0=mat('ink','101212',1)
    for q in(kw,ko,ink0):q.node_tree.nodes['Principled BSDF'].inputs['Specular IOR Level'].default_value=.12 if q!=ink0 else 0
    font=bpy.data.fonts.load('C:/Windows/Fonts/segoeuib.ttf');KEYS=[]
    for x,w,t,m,ink in[(-.185,.16,'Ctrl',kw,ink0),(-.01,.16,'Alt',kw,ink0),(.165,.16,'M',ko,ink0)]:
        o=box('key',(w,.16,.07),(x+.01,-.36,T+.068),m,.018,seg=8)
        c=bpy.data.curves.new('t','FONT');c.body=t;c.font=font;c.size=.07;c.align_x='CENTER';c.align_y='CENTER';c.extrude=.0004
        link(bpy.data.objects.new('t',c),ink,o).location=(0,0,.0353);KEYS.append(o)
    sun=lamp('sun','SUN',(-3,-2.2,3),4.6,(1,.86,.68),angle=.02);aim(sun,(.15,.42,.75))
    sky=lamp('sky','AREA',(-3.2,-2.4,2.6),190,(.78,.89,1),shape='RECTANGLE',size=1.6,size_y=1.8);aim(sky,(0,.2,1))
    fill=lamp('fill','AREA',(1.5,-3.6,3.2),130,(1,.95,.88),size=3.5);aim(fill,(0,0,.9))
    gob=mat('gob','222222');d=(Vector((.15,.42,.75))-Vector((-3,-2.2,3))).normalized();c=Vector((-.1,.3,.95))-d*2.6
    fr=bpy.data.objects.new('fr',None);C.objects.link(fr);fr.location=c;fr.rotation_mode='QUATERNION';fr.rotation_quaternion=d.to_track_quat('-Z','Y')
    for x,y,w,h in[(-3,0,4.6,8),(3,0,4.6,8),(0,2.9,8,4.6),(0,-2.95,8,4.4),(0,0,.05,3)]:
        o=box('gb',(w,h,.02),(x,y,0),gob,0,fr);o.visible_camera=False;o.visible_diffuse=False;o.visible_glossy=False
    co.location=(0,-2.15,T+1.0);aim(co,(0,.0,T+.235));k.lens=45;asp=16/9
else:
    g=mat('ground','cfd8ce',.95);box('floor',(30,30,.1),(0,0,-.05),g,0)
    monitor('m1','yes.png',.527,.296,-.4,.12,.13,math.radians(-8));monitor('m2','no.png',.527,.296,1.14,.12,.13,math.radians(-8));on('m1');on('m2')
    laptop('l1','lt.png',-1.2,-.08,math.radians(12));laptop('l2','lt.png',.28,-.08,math.radians(12))
    box('dock',(.15,.09,.035),(.74,-.1,.0185),black,.008,rot=(0,0,.1))
    for i in range(3):box('p',(.016,.002,.008),(.70+i*.032,-.1465+i*.0032,.018),alu,.001,rot=(0,0,.1))
    def cable(pts,m,r=.0085):
        c=bpy.data.curves.new('c','CURVE');c.dimensions='3D';c.bevel_depth=r;c.bevel_resolution=6;c.resolution_u=24;s=c.splines.new('BEZIER');s.bezier_points.add(len(pts)-1)
        for b,p in zip(s.bezier_points,pts):b.co=p;b.handle_left_type=b.handle_right_type='AUTO'
        link(bpy.data.objects.new('c',c),m)
    grey=mat('grey','8d9690',.6)
    cable([(-1.045,-.06,.012),(-.93,-.08,.009),(-.78,-.22,.009),(-.62,-.12,.009),(-.5,.08,.012),(-.42,.2,.05),(-.4,.19,.2)],orange)
    cable([(.435,-.06,.012),(.51,-.1,.009),(.59,-.17,.009),(.665,-.11,.016)],orange)
    cable([(.815,-.09,.016),(.9,-.13,.009),(1.0,-.05,.009),(1.06,.1,.012),(1.12,.2,.05),(1.14,.19,.2)],grey)
    sun=lamp('sun','SUN',(-3,-2.2,3),2.6,(1,.93,.84),angle=.06);aim(sun,(.4,.6,0))
    a1=lamp('a','AREA',(1,-3,3.5),75,(.9,.95,1),size=4);aim(a1,(0,0,0));bg.inputs[0].default_value=(.8,.88,.85,1);bg.inputs[1].default_value=.32
    co.location=(.0,-3.6,2.35);aim(co,(0,.12,.13));k.lens=50;asp=21/8
exec(_s[_s.index("S.render.engine="):_s.index('for cn in cams:')])
S.render.resolution_x=width;S.render.resolution_y=round(width/asp)
for sh in layers:
    if which=='keys':
        st,im=sh.split('-');EM['p32'][1].image=bpy.data.images.load(str(W/(im+'.png')),check_existing=True)
        for o in KEYS:o.location.z=T+(.068 if st=='up' else .046)
    if sh=='off':  # before the signal: grey cables, dark monitors
        on('m1',0);on('m2',0);orange.node_tree.nodes['Principled BSDF'].inputs['Base Color'].default_value=srgb('8d9690')
    S.render.filepath=str(OUT/f'{which}-{sh}.png');bpy.ops.render.render(write_still=True);print('DONE',which,sh,flush=True)
