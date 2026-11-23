import sys,struct,glob,collections; sys.path.insert(0,'/home/claude/re')
from br3py import Comp
from hier import slots
SUP={0,1,2,4,5,6,7,9,10,11,12,15,16,17,19,24,25,26}; ACC={0,1,2,3,4,5,6,9,10}
need=collections.Counter(); tot=0; ok=0; cls=collections.Counter()
for f in sorted(glob.glob('/home/claude/wineprefix/drive_c/scenes/*.br3')):
    c=Comp(f); byptr,byid=slots(c)
    for i,(cl,p,nm,d) in byid.items():
        if cl!='C3dBaseMaterial' or len(d)<300: continue
        blk=272; tag=d[blk:blk+4]
        if tag not in (b'brtx',b'xtrb'): continue
        le=tag==b'xtrb'; rd=lambda o: struct.unpack_from('<I' if le else '>I',d,o)[0]
        sel=rd(blk+24); slot=2 if sel&4 else 1 if sel&2 else 0
        t=byptr.get(rd(blk+4+8*slot))
        if not t: need['unresolved']+=1; continue
        cls[t[0]]+=1
        if t[0]!='C3dTexture': continue
        td=t[3]; en='<' if td[0]==1 else '>'; o=td[0x1f8:]
        I=lambda off: struct.unpack_from(en+'i',o,off)[0]; F=lambda off: struct.unpack_from(en+'f',o,off)[0]
        nc=I(0); tot+=1; why=set()
        for k in range(nc):
            cc=0x50+0x110*k; w=I(cc+8); ty=(w>>2)&63; a=(w>>8)//10
            if ty not in SUP: why.add(f'noise{ty}')
            if a not in ACC: why.add(f'acc{a}')
            if F(cc+0x24)!=0:
                tw=I(cc+0x20); tt=(tw>>2)&63; ta=(tw>>8)//10
                if tt and tt not in SUP: why.add(f'tnoise{tt}')
                if tt and ta not in ACC: why.add(f'tacc{ta}')
            if I(cc)&2 and I(cc+0x4c) not in (0,4,5,6): why.add(f'cmap{I(cc+0x4c)}')
        for k in range(nc-1):
            if I(0x400+4*k)!=0: why.add(f'op{I(0x400+4*k)}')
            if I(8+4*k)==14: why.add('blend14')
        if I(0x3c) not in (0,4,5,6): why.add(f'tcmap{I(0x3c)}')
        ok+= not why
        for w in why: need[w]+=1
print('slot classes',dict(cls)); print('material textures',tot,'supported',ok); print(need.most_common())
