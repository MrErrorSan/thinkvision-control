import bpy,sys,math,random,time
from mathutils import Vector
from pathlib import Path
random.seed(4)
W=Path(__file__).parent; OUT=W/'out'; OUT.mkdir(exist_ok=True)
a=sys.argv[1:]; cams=a[0].split(','); layers=a[1].split(','); width=int(a[2]); spp=int(a[3])
bpy.ops.wm.read_factory_settings(use_empty=True)
S=bpy.context.scene; C=S.collection
def srgb(h):
    v=[int(h[i:i+2],16)/255 for i in(0,2,4)]; return tuple(c/12.92 if c<=.04045 else ((c+.055)/1.055)**2.4 for c in v)+(1,)
def mat(n,col,rough=.5,metal=0,coat=0):
    m=bpy.data.materials.new(n);m.use_nodes=True;b=m.node_tree.nodes['Principled BSDF']
    b.inputs['Base Color'].default_value=srgb(col);b.inputs['Roughness'].default_value=rough;b.inputs['Metallic'].default_value=metal;b.inputs['Coat Weight'].default_value=coat;return m
def link(o,m=None,parent=None):
    C.objects.link(o)
    if m:o.data.materials.append(m)
    if parent:o.parent=parent
    return o
def box(n,sz,loc,m,bev=.004,parent=None,rot=(0,0,0),seg=4):
    x,y,z=[s/2 for s in sz]
    v=[(i*x,j*y,k*z) for i in(-1,1) for j in(-1,1) for k in(-1,1)]
    f=[(0,1,3,2),(4,6,7,5),(0,4,5,1),(2,3,7,6),(0,2,6,4),(1,5,7,3)]
    me=bpy.data.meshes.new(n);me.from_pydata(v,[],f);me.update();o=link(bpy.data.objects.new(n,me),m,parent);o.location=loc;o.rotation_euler=rot
    if bev:
        b=o.modifiers.new('b','BEVEL');b.width=bev;b.segments=seg
        for p in me.polygons:p.use_smooth=True
        b.harden_normals=True
    return o
def lathe(n,prof,loc,m,steps=72,parent=None,rot=(0,0,0)):
    v=[];f=[];k=len(prof)
    for s in range(steps):
        t=2*math.pi*s/steps
        v+=[(r*math.cos(t),r*math.sin(t),z) for r,z in prof]
    for s in range(steps):
        for i in range(k-1):
            q=(s+1)%steps;f.append((s*k+i,q*k+i,q*k+i+1,s*k+i+1))
    me=bpy.data.meshes.new(n);me.from_pydata(v,[],f);me.update()
    for p in me.polygons:p.use_smooth=True
    o=link(bpy.data.objects.new(n,me),m,parent);o.location=loc;o.rotation_euler=rot
    return o
def rod(p,q,r,m):
    p,q=Vector(p),Vector(q);d=q-p;o=lathe('rod',[(0,0),(r,0),(r,d.length),(0,d.length)],p,m,24);o.rotation_mode='QUATERNION';o.rotation_quaternion=d.to_track_quat('Z','Y');return o
# materials
wall=mat('wall','3a4f43',.9);nt=wall.node_tree;nz=nt.nodes.new('ShaderNodeTexNoise');nz.inputs['Scale'].default_value=55;bp=nt.nodes.new('ShaderNodeBump');bp.inputs['Strength'].default_value=.12;bp.inputs['Distance'].default_value=.004
nt.links.new(nz.outputs[0],bp.inputs['Height']);nt.links.new(bp.outputs[0],nt.nodes['Principled BSDF'].inputs['Normal'])
wood=mat('wood','8a5a35',.42,coat=.15);nt=wood.node_tree;b=nt.nodes['Principled BSDF'];tc=nt.nodes.new('ShaderNodeTexCoord');mp=nt.nodes.new('ShaderNodeMapping');mp.inputs['Scale'].default_value=(1.1,17,17);nz=nt.nodes.new('ShaderNodeTexNoise');nz.inputs['Scale'].default_value=3.2;nz.inputs['Detail'].default_value=9;nz.inputs['Distortion'].default_value=.7
cr=nt.nodes.new('ShaderNodeValToRGB');cr.color_ramp.elements[0].position=.3;cr.color_ramp.elements[0].color=srgb('5f3a20');cr.color_ramp.elements[1].position=.72;cr.color_ramp.elements[1].color=srgb('a8733f')
nt.links.new(tc.outputs['Object'],mp.inputs[0]);nt.links.new(mp.outputs[0],nz.inputs['Vector']);nt.links.new(nz.outputs[0],cr.inputs[0]);nt.links.new(cr.outputs[0],b.inputs['Base Color'])
black=mat('black','17191a',.38);dark=mat('dark','2a2d2e',.5);alu=mat('alu','aeb2b3',.32,.9);white=mat('white','e9e9e4',.35,coat=.4);orange=mat('orange','e8571c',.4);keyc=mat('key','d5d7d2',.5);felt=mat('felt','2c3335',.95);leaf=mat('leaf','4f7a3c',.5);soil=mat('soil','2a1c14',.9);floor=mat('floor','4a3325',.5);brass=mat('brass','b58a45',.28,1);trim=mat('trim','d9dad4',.5)
paper=[mat('bk%d'%i,c,.7) for i,c in enumerate(['b8442a','e6e2d6','24474f','d6a24a'])]
# room
box('wall',(9,.1,4),(0,.47,1.6),wall,0);box('floor',(9,6,.1),(0,-2.4,-.05),floor,0);box('skirt',(9,.02,.13),(0,.41,.065),trim,.004)
T=.74
box('top',(2.3,.78,.036),(0,0,T-.018),wood,.012,seg=6)
for x in(-1.02,1.02):
    for y in(-.3,.3):box('leg',(.05,.05,T-.036),(x,y,(T-.036)/2),black,.006)
    box('bar',(.05,.6,.05),(x,0,.12),black,.006)
box('rail',(2.0,.03,.06),(0,.3,T-.07),black,.004)
# screens
EM={}
def screen(n,img,w,h,parent,y):
    v=[(-w/2,y,-h/2),(w/2,y,-h/2),(w/2,y,h/2),(-w/2,y,h/2)];me=bpy.data.meshes.new(n);me.from_pydata(v,[],[(0,1,2,3)]);u=me.uv_layers.new()
    for i,c in enumerate([(0,0),(1,0),(1,1),(0,1)]):u.data[i].uv=c
    m=mat(n,'050606',.22);nt=m.node_tree;b=nt.nodes['Principled BSDF'];t=nt.nodes.new('ShaderNodeTexImage');lp=nt.nodes.new('ShaderNodeLightPath');mx=nt.nodes.new('ShaderNodeMix');mu=nt.nodes.new('ShaderNodeMath');mu.operation='MULTIPLY'
    nt.links.new(t.outputs[0],b.inputs['Emission Color']);nt.links.new(lp.outputs['Is Camera Ray'],mx.inputs[0]);mx.inputs[2].default_value=9;mx.inputs[3].default_value=.96
    nt.links.new(mx.outputs[0],mu.inputs[0]);mu.inputs[1].default_value=0;nt.links.new(mu.outputs[0],b.inputs['Emission Strength'])
    EM[n]=(mu,t);t.image=bpy.data.images.load(str(W/img));return link(bpy.data.objects.new(n,me),m,parent)
def monitor(n,img,w,h,x,y,lift,rz,body=black,chin=.016):
    e=bpy.data.objects.new(n+'_e',None);C.objects.link(e);e.location=(x,y,T);e.rotation_euler=(0,0,rz)
    z=lift+h/2;p=bpy.data.objects.new(n+'_p',None);C.objects.link(p);p.parent=e;p.location=(0,0,z);p.rotation_euler=(math.radians(-3),0,0)
    box(n+'b',(w+.014,.018,h+.007+chin),(0,.0,-(chin-.007)/2),body,.004,p);box(n+'k',(w*.55,.035,h*.55),(0,.022,-.01),body,.014,p)
    screen(n,img,w,h,p,-.0094)
    box(n+'n',(.055,.022,lift+h*.5),(0,.05,(lift+h*.5)/2),body,.006,e);box(n+'f',(w*.36,.2,.012),(0,.03,.006),body,.005,e)
    box(n+'l',(.006,.001,.003),(w/2-.02,-.0095,-h/2-chin/2),orange,0,p)
monitor('hp','hp.png',.527,.296,-.66,.1,.135,math.radians(14))
monitor('p32','ed.png',.697,.392,.015,.15,.12,0)
IMG={k:bpy.data.images.load(str(W/k)) for k in('ot.png','ed.png')}
e=bpy.data.objects.new('lt',None);C.objects.link(e);e.location=(.67,.0,T);e.rotation_euler=(0,0,math.radians(-15))
box('ltb',(.314,.222,.014),(0,0,.008),alu,.005,e);box('ltk',(.274,.098,.002),(0,.036,.0155),black,.001,e);box('ltt',(.115,.07,.001),(0,-.062,.0153),mat('tp','9fa3a4',.3,.7),.001,e)
for r in range(5):
    for c in range(14):box('k',(.0165,.0155,.002),(-.1275+c*.0196,.0725-r*.0185,.0172),dark,.001,e,seg=2)
p=bpy.data.objects.new('lp',None);C.objects.link(p);p.parent=e;p.location=(0,.112,.014);p.rotation_euler=(math.radians(-17),0,0)
box('ltl',(.314,.006,.208),(0,.003,.104),alu,.003,p);box('ltz',(.308,.001,.202),(0,-.0004,.104),black,.001,p);s=screen('lap','lt.png',.297,.1856,p,-.0012);s.location=(0,0,.107)
# keyboard, mat, mouse
box('mat',(.78,.31,.003),(-.02,-.21,T+.0015),felt,.001)
kb=bpy.data.objects.new('kb',None);C.objects.link(kb);kb.location=(-.07,-.19,T+.003);kb.rotation_euler=(math.radians(3),0,math.radians(1.5))
box('kbb',(.325,.125,.02),(0,0,.012),dark,.006,kb)
for r,row in enumerate([15,14,13,12]):
    u=.305/15;x=-.1525
    ws=[1]*row; ws[-1]+=15-row-(.5*r if r else 0); ws[0]+=.5*r if r else 0
    for i,wd in enumerate(ws):
        box('kc',(wd*u-.0022,.0178,.012),(x+wd*u/2,.047-r*.0202,.026),orange if (r==0 and i==0) or (r==2 and i==row-1) else (keyc if 0<i<row-1 else dark),.0025,kb,seg=3);x+=wd*u
for x,wd,m in[(-.1375,.028,dark),(-.106,.028,dark),(-.075,.028,dark),(.0,.118,orange),(.077,.028,dark),(.108,.028,dark),(.1385,.028,dark)]:box('kc',(wd,.0178,.012),(x,-.034,.026),m,.0025,kb,seg=3)
box('mouse',(.062,.108,.036),(.225,-.2,T+.02),dark,.017,seg=8,rot=(0,0,-.12));box('wheel',(.008,.02,.01),(.2285,-.171,T+.037),orange,.003,rot=(0,0,-.12))
# mug, plant, books, lamp
lathe('mug',[(0,0),(.036,0),(.04,.006),(.041,.09),(.0385,.0915),(.036,.089),(.035,.012),(0,.01)],(-.5,-.2,T),white);lathe('tea',[(0,.078),(.0365,.078)],(-.5,-.2,T),mat('tea','4a2411',.15))
bpy.ops.mesh.primitive_torus_add(major_radius=.025,minor_radius=.0055,location=(-.5475,-.205,T+.047),rotation=(math.radians(90),0,.1));bpy.context.object.data.materials.append(white)
z=T
for i,(w,d,h) in enumerate([(.23,.165,.03),(.215,.15,.022),(.2,.145,.026)]):box('bk',(w,d,h),(.985,.2,z+h/2),paper[i],.003,rot=(0,0,[.08,-.05,.12][i]));z+=h
lathe('pot',[(0,0),(.04,0),(.052,.085),(.055,.09),(.05,.09),(.047,.075),(0,.072)],(.985,.2,z),white);lathe('soil',[(0,.076),(.047,.076)],(.985,.2,z),soil)
for i in range(26):
    t=i*2.4;ln=random.uniform(.11,.2);tl=random.uniform(.25,1.05);pts=[];fs=[]
    for s in range(9):
        q=s/8;w=.019*math.sin(math.pi*min(1,q*.93+.05))**.8;ang=tl*q*1.25;r=ln*(math.sin(ang)/max(ang,.01))*q if False else ln*q*math.sin(ang*.8);h=ln*q*math.cos(ang*.75)
        for side in(-1,0,1):pts.append((r*math.cos(t)-side*w*math.sin(t),r*math.sin(t)+side*w*math.cos(t),h+abs(side)*w*.28))
        if s:
            k=3*(s-1);fs+=[(k,k+1,k+4,k+3),(k+1,k+2,k+5,k+4)]
    me=bpy.data.meshes.new('lf');me.from_pydata(pts,[],fs);me.update();[setattr(p,'use_smooth',True) for p in me.polygons];o=link(bpy.data.objects.new('lf',me),leaf);o.location=(.985,.2,z+.075);o.modifiers.new('s','SUBSURF').render_levels=1
LX,LY=-1.0,.16
lathe('lb',[(0,0),(.075,0),(.075,.012),(.07,.016),(0,.016)],(LX,LY,T),black);rod((LX,LY,T+.01),(LX-.03,LY,T+.36),.006,brass);rod((LX-.03,LY,T+.36),(LX+.12,LY-.05,T+.56),.006,brass)
tilt=Vector((.25,-.15,-1)).normalized();sh=lathe('sh',[(.018,0),(.03,.004),(.036,.03),(.078,.115),(.0765,.115),(.034,.031),(.02,.01)],(LX+.12,LY-.05,T+.575),orange);sh.rotation_mode='QUATERNION';sh.rotation_quaternion=tilt.to_track_quat('Z','Y')
# lights
def lamp(n,kind,loc,en,col,**k):
    l=bpy.data.lights.new(n,kind);l.energy=en;l.color=col
    for a_,v in k.items():setattr(l,a_,v)
    o=link(bpy.data.objects.new(n,l));o.location=loc;return o
def aim(o,t):o.rotation_mode='QUATERNION';o.rotation_quaternion=(Vector(t)-o.location).to_track_quat('-Z','Y')
sun=lamp('sun','SUN',(-3,-2.2,3),5.6,(1,.86,.68),angle=.012);aim(sun,(.15,.42,.75))
sky=lamp('sky','AREA',(-3.2,-2.4,2.2),230,(.78,.89,1),shape='RECTANGLE',size=1.6,size_y=1.8);aim(sky,(0,.2,1))
fill=lamp('fill','AREA',(1.5,-3.6,3.2),190,(1,.95,.88),size=3.5);aim(fill,(0,0,.9))
# window bars: only the sun is shaped by them
gob=mat('gob','222222');d=(Vector((.15,.42,.75))-Vector((-3,-2.2,3))).normalized();c=Vector((-.35,.42,1.62))-d*2.6
fr=bpy.data.objects.new('fr',None);C.objects.link(fr);fr.location=c;fr.rotation_mode='QUATERNION';fr.rotation_quaternion=d.to_track_quat('-Z','Y')
for x,y,w,h in[(-3,0,4.7,8),(3,0,4.7,8),(0,2.9,8,4.6),(0,-2.95,8,4.4),(0,0,.05,3),(0,.08,3,.05)]:
    o=box('gb',(w,h,.02),(x,y,0),gob,0,fr);o.visible_camera=False;o.visible_diffuse=False;o.visible_glossy=False
blk=lamp('bulb','SPOT',(LX+.12+tilt.x*.04,LY-.05+tilt.y*.04,T+.575+tilt.z*.04),13,(1,.66,.34),spot_size=math.radians(125),spot_blend=.5,shadow_soft_size=.03);aim(blk,Vector(blk.location)+tilt)
moon=lamp('moon','AREA',(1.5,-3.2,3.2),46,(.5,.62,1),size=4);aim(moon,(0,0,1))
SP={}
for n,x,y,z,w_,h_,en,col in[('hp',-.7,.24,1.02,.42,.2,1.35,(1,.95,.92)),('p32',.015,.24,1.06,.58,.28,2.1,(1,.95,.92)),('lap',.69,.2,.9,.24,.14,.5,(.9,.95,.9))]:
    l=lamp('sp_'+n,'AREA',(x,y,z),en,col,shape='RECTANGLE',size=w_,size_y=h_);l.rotation_euler=(math.radians(90),0,0);l.visible_camera=False;l.visible_glossy=False;SP[n]=l
S.world=bpy.data.worlds.new('w');S.world.use_nodes=True;bg=S.world.node_tree.nodes['Background'];bg.inputs[1].default_value=0
ALL={'day':[sun,sky,fill],'night':[blk,moon]}
# cameras
def cam(n,loc,tgt,lens,sx=0,sy=0):
    k=bpy.data.cameras.new(n);k.lens=lens;k.shift_x=sx;k.shift_y=sy;o=link(bpy.data.objects.new(n,k));o.location=loc;aim(o,tgt);return o
CAM={'front':(cam('front',(0,-3.05,1.42),(0,.1,1.13),45,0,.075),16/9),'tall':(cam('tall',(0,-3.05,1.42),(0,.1,1.13),45,0,.294),1),'iso':(cam('iso',(-2.5,-3.35,3.0),(.02,.02,.9),58,0,0),16/9)}
# render
S.render.engine='CYCLES';pr=bpy.context.preferences.addons['cycles'].preferences;pr.compute_device_type='OPTIX';pr.get_devices()
for dv in pr.devices:dv.use=dv.type=='OPTIX'
S.cycles.device='GPU';S.cycles.samples=spp;S.cycles.use_denoising=True;S.cycles.denoiser='OPENIMAGEDENOISE';S.cycles.max_bounces=7;S.cycles.sample_clamp_indirect=4;S.cycles.caustics_reflective=False
S.view_settings.view_transform='Standard';S.view_settings.look='None';S.render.image_settings.file_format='PNG'
S.render.use_persistent_data=True
for cn in cams:
    o,asp=CAM[cn];S.camera=o;S.render.resolution_x=width;S.render.resolution_y=round(width/asp)
    for ly in layers:
        t0=time.time();prev=ly=='all'
        for g,ls in ALL.items():
            for l in ls:l.hide_render=not(ly==g or(prev and g=='day'))
        for n,(mu,_) in EM.items():mu.inputs[1].default_value=1 if(prev or ly==n or(ly=='p32b' and n=='p32')) else 0
        for n,l in SP.items():l.hide_render=not(prev or ly==n or(ly=='p32b' and n=='p32'));l.data.energy*=1
        SP['p32'].data.energy=0.8 if ly=='p32b' else 2.1;SP['p32'].data.color=(.5,.75,.85) if ly=='p32b' else (1,.95,.92)
        EM['p32'][1].image=IMG['ed.png' if ly=='p32b' else 'ot.png']
        S.render.filepath=str(OUT/f'{cn}-{ly}.png');bpy.ops.render.render(write_still=True);print('DONE',cn,ly,round(time.time()-t0,1),flush=True)
