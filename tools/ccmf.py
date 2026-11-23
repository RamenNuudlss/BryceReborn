import struct,sys
class CCmF:
    def __init__(s,path):
        d=s.d=open(path,'rb').read()
        assert d[:4]==b'CCmF'
        s.blocks={}
        s.ntab=0
        def add(k,size,off):
            if size and off+12+size<=len(d): s.blocks[k]=(off,size)
        for k in range(129):
            o=0x294+12*k
            add(k,s.u(o),s.u(o+4))
        # Overflow table: block 0 holds entries for ids 128.. as (flag,size,off)
        k=129
        while 0 in s.blocks:
            off,size=s.blocks[0]
            base=off+12
            for j in range(size//12):
                add(k+j,s.u(base+12*j+4),s.u(base+12*j+8))
            k+=size//12
            break
        s.ntab=k
    def u(s,o): return struct.unpack('>I',s.d[o:o+4])[0]
    def block(s,k):
        off,size=s.blocks[k]
        return s.d[off+12:off+12+size]
    def classes(s):
        b=s.block(17); out=[]
        for i in range(0,len(b),32):
            name=b[i:i+16].split(b'\0')[0].decode('latin1')
            if not name: continue
            a,c=struct.unpack('>II',b[i+16:i+24]); out.append((name,a,c))
        return out

    def get(s,k):
        return s.block(k) if k in s.blocks else b''
    def objects(s):
        """Yield (class, name, meta_bytes, data_bytes) for every stored object."""
        for cname,a,b in s.classes():
            lb=s.get(b)
            for i in range(0,len(lb)-59,60):
                e=lb[i:i+60]
                ia,ib=struct.unpack('>II',e[4:12])
                if ia==0 and ib==0: continue
                if ia>=s.ntab or ib>=s.ntab: continue
                raw=e[12:44].split(b'\0')[0]
                if not raw or any(ch<32 or ch>126 for ch in raw): continue
                nm=raw.decode('latin1')
                yield cname,nm,s.get(ia),s.get(ib)
