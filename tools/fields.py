import struct,math
def scan(b):
    """Annotate a big-endian record: doubles that look sane, else u32/f32."""
    out=[];i=0
    while i+4<=len(b):
        if i+8<=len(b):
            dv=struct.unpack('>d',b[i:i+8])[0]
            if dv==0.0 and b[i:i+8]==bytes(8):
                out.append((i,'0',0)); i+=8; continue
            if math.isfinite(dv) and 1e-6<abs(dv)<1e7 and b[i]&0x70 in (0x30,0x40) :
                out.append((i,'d',round(dv,6))); i+=8; continue
        u=struct.unpack('>I',b[i:i+4])[0]
        f=struct.unpack('>f',b[i:i+4])[0]
        if u and math.isfinite(f) and 1e-4<abs(f)<1e6 and (b[i]&0x7f) in range(0x38,0x4a):
            out.append((i,'f',round(f,5)))
        else: out.append((i,'u',hex(u)))
        i+=4
    return out
