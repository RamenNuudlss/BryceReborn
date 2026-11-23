"""Python mirror of the Rust .br3 container reader (with chained tables)."""
import struct
def be32(d,o): return struct.unpack_from('>I',d,o)[0]
class Comp:
    def __init__(s,path_or_bytes):
        d=s.d=open(path_or_bytes,'rb').read() if isinstance(path_or_bytes,str) else path_or_bytes
        assert d[:4]==b'CCmF'
        s.blocks={}; t=0x290; nxt=1; g=0
        while t and t+12<=len(d) and g<4096:
            size=be32(d,t+4); link=be32(d,t+8); base=t+12
            if base+size>len(d): break
            for j in range(size//12):
                o=base+12*j; sz=be32(d,o+4); of=be32(d,o+8)
                if sz and of+12+sz<=len(d): s.blocks[nxt+j]=(of,sz)
            nxt+=size//12; t=link; g+=1
        s.ntab=nxt
    def get(s,k):
        if k not in s.blocks: return b''
        o,z=s.blocks[k]; return s.d[o+12:o+12+z]
    def classes(s):
        b=s.get(17); out=[]
        for i in range(0,len(b)-31,32):
            n=b[i:i+16].split(b'\0')[0]
            if n: out.append((n.decode('latin1'),be32(b,i+16),be32(b,i+20)))
        return out
    def objects(s):
        for c,a,l in s.classes():
            lb=s.get(l)
            for i in range(0,len(lb)-59,60):
                e=lb[i:i+60]; ia,ib=be32(e,4),be32(e,8)
                if (ia==0 and ib==0) or ia>=s.ntab or ib>=s.ntab: continue
                raw=e[12:44].split(b'\0')[0]
                if not raw or any(ch<32 or ch>126 for ch in raw): continue
                yield c,raw.decode('latin1'),s.get(ia),s.get(ib)
def endian(objs):
    for c,n,m,d in objs:
        if len(d)>0x118:
            if d[0x114:0x118]==b'esab': return '<'
            if d[0x114:0x118]==b'base': return '>'
    return '<'
