import struct,sys
from br3py import Comp
src,dst,t=sys.argv[1],sys.argv[2],float(sys.argv[3])
c=Comp(src); d=bytearray(c.d)
for k,(o,sz) in c.blocks.items():
    if sz==416:
        for e in '<>':
            if struct.unpack_from(e+'I',d,o+12)[0]==0x1e0:
                struct.pack_into(e+'f',d,o+12+0x3c+8,t); print('set',k,e)
open(dst,'wb').write(d)
