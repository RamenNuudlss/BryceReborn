import sys,struct,glob,random; sys.path.insert(0,'/home/claude/re')
from texemu import Bryce, load_record, evaluate, TEX, be_to_le
from br3py import Comp
from texmodel import Tex, value
from nmodel import VNoise
b=Bryce(); vs=VNoise(b.table()); vl=VNoise(b.table(),linear=True)
import texmodel
rd=lambda a: list(struct.unpack('<6d',b.uc.mem_read(a,48)))
texmodel.CENTRES=(rd(0x6372c8),rd(0x6372f8),rd(0x637328))
seen=set(); tested=ok=0; worst=0; skipped=0; shown=0
for f in sorted(glob.glob('/home/claude/wineprefix/drive_c/scenes/*.br3')):
    for cl,n,m,d in Comp(f).objects():
        if cl!='C3dTexture' or d in seen: continue
        if d[0]!=1: d=be_to_le(d)
        seen.add(d); t=Tex(d)
        random.seed(len(seen)); pts=[tuple(random.uniform(-3,3) for _ in range(3)) for _ in range(6)]; Gs=[tuple(random.uniform(0,1) for _ in range(3)) for _ in range(6)]
        if value(t,pts[0],vs,vl) is None: skipped+=1; continue
        load_record(b,d); e=0
        for p,G in zip(pts,Gs):
            for addr,gv in zip((0x637358,0x637500,0x637388),G): b.uc.mem_write(addr,struct.pack('<d',gv))
            evaluate(b,*p); g=struct.unpack('<d',b.uc.mem_read(TEX+0x3a0,8))[0]
            e=max(e,abs(g-value(t,p,vs,vl,G)))
        tested+=1; ok+=e<1e-9; worst=max(worst,e)
        if e>=1e-9 and shown<6: shown+=1; print('MISMATCH',n,f'{e:.3g}','ncomp',t.ncomp,'blend',t.blend,[(c['ntype'],c['acc'],c['filt'][0]) for c in t.comps[:t.ncomp]],t.gfilter_on,t.gfilter)
print('tested',tested,'exact',ok,'skipped',skipped,'worst',worst)
