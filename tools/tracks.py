import struct
from br3py import be32
TRACK_PREFIXES=('Sky_e','SunL_e','Light_','Cam_e','Obj_e','Mat_e','Btx_e','HF_e','Tor_e','3dTxt')
def tracks(c):
    out={}
    for cl,a,l in c.classes():
        if not cl.startswith(TRACK_PREFIXES): continue
        lb=c.get(l)
        for i in range(0,len(lb)-59,60):
            e=lb[i:i+60]; ia,ib=be32(e,4),be32(e,8)
            if ib and ib<c.ntab and c.get(ib): out.setdefault(cl,[]).append((e,c.get(ib)))
    return out
