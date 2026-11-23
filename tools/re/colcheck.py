import sys,struct,glob,random,collections; sys.path.insert(0,'/home/claude/re')
from texemu import Bryce, load_record, evaluate, TEX, be_to_le
from br3py import Comp
import texmodel
from texmodel import Tex, colour, ColourState
from nmodel import VNoise
b=Bryce(); vs=VNoise(b.table()); vl=VNoise(b.table(),linear=True)
texmodel.JITTER_VS=vs
rd=lambda a: list(struct.unpack('<6d',b.uc.mem_read(a,48))); texmodel.CENTRES=(rd(0x6372c8),rd(0x6372f8),rd(0x637328))
seen=set(); tested=ok=skipped=0; shown=0; bad=collections.Counter(); good_c=collections.Counter()
for f in sorted(glob.glob('/home/claude/wineprefix/drive_c/scenes/*.br3')):
    for cl,n,m,d in Comp(f).objects():
        if cl!='C3dTexture' or d in seen: continue
        if d[0]!=1: d=be_to_le(d)
        seen.add(d); t=Tex(d); st=ColourState(t)
        random.seed(len(seen)); pts=[tuple(random.uniform(-3,3) for _ in range(3)) for _ in range(5)]
        load_record(b,d); good=True
        for p in pts:
            try: mc=colour(t,st,p,vs,vl)
            except Exception: mc=None
            if mc is None: good=None; break
            evaluate(b,*p); gc=tuple(b.uc.mem_read(TEX+0x380,3))
            if gc!=mc: good=False; break
        if good is None: skipped+=1; continue
        tested+=1; ok+=good
        key=(struct.unpack_from('<i',t.o,0x400)[0] if t.ncomp>1 else 0, struct.unpack_from('<i',t.o,0x50+0x4c)[0] if t.o[0x50]&2 else 0, struct.unpack_from('<i',t.o,0x3c)[0], t.outputs)
        (good_c if good else bad)[key]+=1
        if not good and shown<3: shown+=1; print('MISMATCH',n,gc,mc,'outputs',t.outputs,'ncomp',t.ncomp)
print('colour tested',tested,'exact',ok,'skipped',skipped)
print('bad (op, compmap, texmap, outputs):',bad.most_common(15))
print('good:',good_c.most_common(15))
