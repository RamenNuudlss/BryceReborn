import struct
def track(d):
    """Return list of (time, values) from an animation track record (big-endian; little if needed)."""
    for en in '>','<':
        n=struct.unpack_from(en+'I',d,8)[0]
        if 1<=n<=10000: break
    else: return None,[]
    body=len(d)-156
    # key stride 52 for scalar (8-byte value), 68 for vec3? infer from size
    vlen=(body - (n-1)*8 - n*36)//n if n else 0
    keys=[]; o=156
    for k in range(n):
        t=0.0
        if k>0: t=struct.unpack_from(en+'d',d,o)[0]; o+=8
        o+=4+32
        if vlen==8: v=struct.unpack_from(en+'d',d,o)
        elif vlen==24: v=struct.unpack_from(en+'3d',d,o)
        elif vlen==12: v=struct.unpack_from(en+'3f',d,o)
        elif vlen==4: v=struct.unpack_from(en+'f',d,o)
        else: v=(d[o:o+vlen].hex(),)
        o+=vlen; keys.append((t,v))
    return en,keys
