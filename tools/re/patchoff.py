import struct,sys
sys.path.insert(0,'/home/claude/re')
from br3py import Comp
src,dst,dx=sys.argv[1],sys.argv[2],float(sys.argv[3])
c=Comp(src); d=bytearray(c.d)
for cls,a,l in c.classes():
    if cls!='C3dTexture': continue
    lb=c.get(l)
    for i in range(0,len(lb)-59,60):
        e=lb[i:i+60]; ib=struct.unpack_from('>I',e,8)[0]
        if ib not in c.blocks: continue
        o,z=c.blocks[ib]; base=o+12; rec=c.d[base:base+z]
        if len(rec)<0x160: continue
        en='<' if rec[0]==1 else '>'
        mode=struct.unpack_from(en+'i',rec,0x10c)[0]
        if mode==1:
            old=struct.unpack_from(en+'d',rec,0x12c)[0]
            struct.pack_into(en+'d',d,base+0x12c,old+dx)
            print('patched',e[12:44].split(b'\0')[0])
open(dst,'wb').write(d)
