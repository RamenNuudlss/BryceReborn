"""Patch Bryce scene materials/sky for lighting calibration.
usage: patchmat.py src dst spec.json
spec: {"materials": {"<object name>": {"DiffC": [r,g,b], "Diff": v, ... , "notex": true}}, "sky": {"mode": 0}}
Writes both the material record and its Mat_e* track key-0 values (tracks override records)."""
import sys,struct,json
sys.path.insert(0,'/home/claude/re')
from br3py import Comp
BLK={'DiffC':272,'AmbC':328,'SpecC':384,'SpecExp':440,'TransC':496,'Diff':552,'Amb':592,'Spec':632,'Trans':672,'Refl':712,'Bump':752,'Metal':792,'HTDens':832}
TRK={'DiffC':'Mat_eDiffuseC','AmbC':'Mat_eAmbientC','SpecC':'Mat_eSpecularC','SpecExp':'Mat_eSpecExp','TransC':'Mat_eTransC','Diff':'Mat_eDiffuse','Amb':'Mat_eAmbient','Spec':'Mat_eSpecular','Trans':'Mat_eTrans','Refl':'Mat_eReflect','Bump':'Mat_eBump','Metal':'Mat_eMetallic','HTDens':'Mat_eHTDensity'}
src,dst,spec=sys.argv[1],sys.argv[2],json.load(open(sys.argv[3]))
c=Comp(src); d=bytearray(c.d)
recs=[]  # (ib, class, name, base offset, size)
for cl,a,l in c.classes():
    lb=c.get(l)
    for i in range(0,len(lb)-59,60):
        ia,ib=struct.unpack_from('>II',lb,i+4)
        if ib in c.blocks:
            o,z=c.blocks[ib]; recs.append((ib,cl,lb[i+12:i+44].split(b'\0')[0].decode('latin1'),o+12,z))
recs.sort()
def put_block(base,off,size,fields,en,notex):
    if notex:
        for k in range(3): d[base+off+8*k:base+off+8*k+8]=bytes(8)
        d[base+off+24:base+off+28]=bytes(4)
    v=fields
    if isinstance(v,list): struct.pack_into(en+'3f',d,base+off+28,*v)
    elif v is not None: struct.pack_into(en+'f',d,base+off+28,v)
# map each object to the material record that follows it (material comes right after its object)
for idx,(ib,cl,nm,base,z) in enumerate(recs):
    if nm not in spec.get('materials',{}): continue
    if cl.startswith('Mat_') or cl in('C3dBaseMaterial',): continue
    s=spec['materials'][nm]
    # material: next C3dBaseMaterial after this object
    # the object's material is the nearest C3dBaseMaterial before it; its tracks precede it
    mi=max(j for j in range(0,idx) if recs[j][1]=='C3dBaseMaterial')
    mib,_,_,mbase,mz=recs[mi]
    en='<' if d[mbase]==1 else '>'
    trk={}
    j=mi-1
    while j>=0 and recs[j][1].startswith('Mat_e'):
        trk[recs[j][1]]=recs[j]; j-=1
    names=set(BLK) if s.get('notex') else set()
    names|=set(k for k in s if k in BLK)
    for k in names:
        val=s.get(k)
        size=56 if BLK[k]<552 else 40
        put_block(mbase,BLK[k],size,val,en,s.get('notex',False))
        t=trk.get(TRK[k])
        if t:
            tb=t[3]
            # key-0 value holds the whole channel block (same byte order as the scene)
            d[tb+192:tb+192+size]=d[mbase+BLK[k]:mbase+BLK[k]+size]
    if 'flags' in s: struct.pack_into(en+'I',d,mbase+268,s['flags'])
    print('patched material of',nm,'tracks',sorted(trk))
def track_before(owner_idx, cls):
    j=owner_idx-1
    while j>=0 and ('_e' in recs[j][1] or recs[j][1].startswith('Light_')):
        if recs[j][1]==cls: return recs[j]
        j-=1
    return None
sun=spec.get('sun')
if sun:
    for idx,(ib,cl,nm,base,z) in enumerate(recs):
        if cl=='C3dSunLight':
            en='<' if d[base]==1 else '>'
            if 'color' in sun:
                struct.pack_into(en+'3f',d,base+644,*sun['color'])
                t=track_before(idx,'SunL_eDiscClr')
                if t: struct.pack_into(en+'3f',d,t[3]+192,*sun['color'])
            if 'light' in sun:
                struct.pack_into(en+'3f',d,base+836,*sun['light'])
            if 'vec' in sun:
                struct.pack_into(en+'3d',d,base+860,*sun['vec'])
                t=track_before(idx,'SunL_eSunVctr')
                if t: struct.pack_into(en+'3d',d,t[3]+192,*sun['vec'])
            print('patched sun')
skyc=spec.get('skycol')
if skyc:
    for idx,(ib,cl,nm,base,z) in enumerate(recs):
        if cl=='C3dBaseSky':
            en='<' if d[base]==1 else '>'
            for key,(off,trk) in {'ambient':(424,'Sky_eAmbientC'),'haze':(444,'Sky_eHazeC'),'sky':(280,'Sky_eSkyC'),'horizon':(380,'Sky_eHorizC'),'fog':(464,'Sky_eFogC')}.items():
                if key in skyc:
                    struct.pack_into(en+'3f',d,base+off,*skyc[key])
                    t=track_before(idx,trk)
                    if t: struct.pack_into(en+'3f',d,t[3]+192,*skyc[key])
            if 'ambint' in skyc: struct.pack_into(en+'d',d,base+436,skyc['ambint'])
            print('patched sky colours')
sky=spec.get('sky')
if sky:
    for ib,cl,nm,base,z in recs:
        if cl=='C3dBaseSky':
            en='<' if d[base]==1 else '>'
            if 'mode' in sky:
                fl=struct.unpack_from(en+'I',d,base+268)[0]; struct.pack_into(en+'I',d,base+268,(fl&~0xf)|sky['mode'])
            if 'clear' in sky:
                fl=struct.unpack_from(en+'I',d,base+268)[0]; struct.pack_into(en+'I',d,base+268,fl&~sky['clear'])
            for key,off in (('haze',456),('fog',484),('shadow',416)):
                if key in sky: struct.pack_into(en+'d',d,base+off,sky[key])
            print('patched sky')
open(dst,'wb').write(d)
