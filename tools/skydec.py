import struct
SKY={'level':(272,'d'),'cumulusC':(280,'3f'),'cirrusC':(292,'3f'),'cover':(320,'d'),'amp':(328,'d'),'freq':(336,'d'),
 'baseC':(368,'3f'),'horizC':(380,'3f'),'domeC':(392,'3f'),'defaultC':(404,'3f'),'shadow':(416,'d'),'ambC':(424,'3f'),'ambInt':(436,'d'),
 'hazeC':(444,'3f'),'haze':(456,'d'),'fogC':(464,'3f'),'fogThick':(476,'d'),'fog':(484,'d')}
def sky_endian(d):
    best=None
    for en in '<>':
        s=0
        for k,(o,f) in SKY.items():
            v=struct.unpack_from(en+f,d,o)
            if f=='3f': s+=all(0<=x<=1.0001 for x in v)
            else: s+= -10<=v[0]<=1000
        if best is None or s>best[0]: best=(s,en)
    return best[1]
def sky(d):
    en=sky_endian(d)
    return en,{k:(struct.unpack_from(en+f,d,o) if f=='3f' else struct.unpack_from(en+f,d,o)[0]) for k,(o,f) in SKY.items()}
def sun(d):
    best=None
    for en in '<>':
        v=struct.unpack_from(en+'3d',d,860)
        l=sum(x*x for x in v)**.5
        sc=abs(l-1)
        if best is None or sc<best[0]: best=(sc,en,v)
    en=best[1]
    return en,{'vec':best[2],'disc':struct.unpack_from(en+'3f',d,644),'halo':struct.unpack_from(en+'3f',d,848)}
