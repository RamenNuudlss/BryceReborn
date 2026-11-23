import struct
from br3py import be32
def slots(c):
    """ptr -> (class, data_id, name, data)"""
    out={}; byid={}
    for cl,a,l in c.classes():
        lb=c.get(l)
        for i in range(0,len(lb)-59,60):
            e=lb[i:i+60]; ptr,ia,ib=be32(e,0),be32(e,4),be32(e,8)
            if ptr and ib and ib<c.ntab and c.get(ib):
                d=c.get(ib); nm=d[8:40].split(b'\0')[0].decode('latin1','replace') if len(d)>40 else ''
                out[ptr]=(cl,ib,nm,d); byid[ib]=(cl,ptr,nm,d)
    return out,byid
def objlist(d):
    n=be32(d,8); ents=[]
    for k in range(n):
        o=12+16*k
        if o+16>len(d): break
        ents.append((d[o:o+8].decode('latin1','replace'), be32(d,o+8)))
    return ents
