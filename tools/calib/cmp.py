import sys,numpy as np
from PIL import Image, ImageFilter
def load(p,mode): return np.asarray(Image.open(p).convert(mode).resize((64,48)).filter(ImageFilter.GaussianBlur(1)),float)
def corr(a,b):
    a=a-a.mean(); b=b-b.mean(); return (a*b).sum()/np.sqrt((a*a).sum()*(b*b).sum()+1e-9)
ds=sys.argv[1:]; tot=[0.0]*len(ds); col=[0.0]*len(ds)
rows=[]
for n in open('/home/claude/bryce-reborn/tools/calib/scenes.txt').read().split():
    r=load('/home/claude/refs2/%s.png'%n,'L'); rc=load('/home/claude/refs2/%s.png'%n,'RGB')
    s=[corr(r,load('%s/%s.png'%(d,n),'L')) for d in ds]
    e=[np.abs(rc-load('%s/%s.png'%(d,n),'RGB')).mean() for d in ds]
    tot=[a+b for a,b in zip(tot,s)]; col=[a+b for a,b in zip(col,e)]
    if max(s)-min(s)>0.03 or max(e)-min(e)>5: rows.append(f"{n:28} "+'  '.join(f"{x:6.3f}/{y:5.1f}" for x,y in zip(s,e)))
print('\n'.join(rows)); print('structure (higher better):',[round(x,2) for x in tot]); print('mean colour error (lower better):',[round(x/54,1) for x in col])
