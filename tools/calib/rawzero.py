# rawzero.py src out cls lo hi : zero bytes [lo,hi) of the first record of class cls
import sys,struct
sys.path.insert(0,'/home/claude/re')
from br3py import Comp
src,out,cls,lo,hi=sys.argv[1],sys.argv[2],sys.argv[3],int(sys.argv[4]),int(sys.argv[5])
c=Comp(src); d=bytearray(c.d)
for cl,a,l in c.classes():
    lb=c.get(l)
    for i in range(0,len(lb)-59,60):
        ia,ib=struct.unpack_from('>II',lb,i+4)
        if ib in c.blocks and cl==cls:
            o,z=c.blocks[ib]; d[o+12+lo:o+12+hi]=bytes(hi-lo); print('zeroed',cls,lo,hi)
            open(out,'wb').write(d); sys.exit()
