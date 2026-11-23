"""Make a copy of a scene with every multi-key track's first key replaced by key `idx` (default last)."""
import sys,struct
sys.path.insert(0,'/home/claude/re')
from br3py import Comp
src,dst=sys.argv[1],sys.argv[2]; want=int(sys.argv[3]) if len(sys.argv)>3 else -1
c=Comp(src); d=bytearray(c.d); n_p=0
for cl,a,l in c.classes():
    if '_e' not in cl and not cl.startswith('Light_'): continue
    lb=c.get(l)
    for i in range(0,len(lb)-59,60):
        ib=struct.unpack_from('>I',lb,i+8)[0]
        if ib not in c.blocks: continue
        o,z=c.blocks[ib]; base=o+12; rec=bytes(c.d[base:base+z])
        if len(rec)<240: continue
        for en in '<>':
            n=struct.unpack_from(en+'I',rec,8)[0]
            if 1<=n<1000: break
        else: continue
        if n<2: continue
        marks=[p for p in range(196,len(rec)-3,4) if struct.unpack_from(en+'I',rec,p)[0]==2 and struct.unpack_from(en+'d',rec,p-8)[0]>0]
        if len(marks)<2: continue
        stride=marks[1]-marks[0]; vlen=marks[0]-8-192
        if vlen<=0 or stride<=vlen: continue
        k=want if want>=0 else n-1
        src_off=192+k*stride
        if src_off+vlen>len(rec): continue
        d[base+192:base+192+vlen]=rec[src_off:src_off+vlen]; n_p+=1
        times=[round(struct.unpack_from(en+'d',rec,m-8)[0],3) for m in marks]
        print(cl,'n',n,'vlen',vlen,'stride',stride,'times',times)
open(dst,'wb').write(d); print('patched',n_p)
