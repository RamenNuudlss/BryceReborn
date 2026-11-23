import sys,random
sys.path.insert(0,'/home/claude/re')
from emu import Bryce, noise_call
import nmodel
def check(b, fn, model, n=600, span=6.0, modes=(0,1,2)):
    random.seed(7); worst=0; bad=None
    for k in range(n):
        x,y,z=(random.uniform(-span,span) for _ in range(3)); m=modes[k%len(modes)]
        g=noise_call(b,fn,x,y,z,m); h=model(x,y,z,m)
        if abs(g-h)>worst: worst=abs(g-h); bad=(x,y,z,m,g,h)
    return worst,bad
if __name__=='__main__':
    b=Bryce()
    for name,fn in [('t1',0x5aa880),('t2',0x5aa910),('t25',0x5aa7d0)]:
        print(name, *check(b,fn,getattr(nmodel,name)))
