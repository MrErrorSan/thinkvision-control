# the desk from above, cut into four times of day
import sys,numpy as np;from PIL import Image
L={k:np.asarray(Image.open(f'{sys.argv[1]}/iso-{k}.png').convert('RGB'),float)/255 for k in('day','night','hp','p32','lap')}
def lit(day,night,v):
    a=L['day']*np.array(day)+L['night']*night
    for k,x in zip(('hp','p32','lap'),v):a=a+L[k]*(.06+x*.0094)
    return np.clip(a,0,1)
D,N=(90,65,93),(34,22,40)
T=[lit((1,1,1),0,D),lit((.86,.8,.7),0,D),lit((.5,.33,.24),.45,N),lit((0,0,0),1,N)]
def cut(x0,x1,y0,y1,name):
    o=np.zeros((y1-y0,x1-x0,3));w=(x1-x0)/4
    for i,t in enumerate(T):
        a,b=round(i*w),round((i+1)*w);o[:,a:b]=t[y0:y1,x0+a:x0+b]
        if i:o[:,a-2:a+2]=.93
    Image.fromarray((o*255+.5).astype('uint8')).save(f'{sys.argv[2]}/{name}.webp',quality=90)
cut(0,1920,60,960,'day-strip');cut(190,1190,60,1010,'day-strip-s')
# the low sun, as one more light for the page
Image.fromarray((np.clip(L['day']*np.array([.8,.47,.27]),0,1)*255+.5).astype('uint8')).save(f'{sys.argv[2]}/iso-dusk.webp',quality=90)
