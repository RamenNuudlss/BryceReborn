import struct, math
def rd3f(e,a): return list(struct.unpack('<3f',e.rd(a,12)))
def rd3d(e,a): return list(struct.unpack('<3d',e.rd(a,24)))
def rdd(e,a): return struct.unpack('<d',e.rd(a,8))[0]
def params(e,S):
    P={}
    P['flags']=struct.unpack('<I',e.rd(S+0x160,4))[0]
    for k in (0x324,0x330,0x36c,0x360,0x3dc): P[k]=rd3f(e,S+k)
    for k in (0x348,0x3b8): P[k]=rd3d(e,S+k)
    for k in (0x378,0x380,0x3e8,0x3f0,0x4c0,0x418,0x4c8): P[k]=rdd(e,S+k)
    return P
def dot(a,b): return a[0]*b[0]+a[1]*b[1]+a[2]*b[2]
def lerp(a,b,t): return [x+(y-x)*t for x,y in zip(a,b)]
def dome(P,d):
    s=dot(d,P[0x348]); u=(s+1)*0.5; u2=u*u
    w=(1-abs(d[1]))**2
    k1=min(P[0x4c0]*w,1.0)
    col=lerp(P[0x324],P[0x330],k1)
    g=(u**P[0x378] if u>0 else 0.0)*P[0x380]
    col=lerp(col,P[0x36c],g)
    D1=P[0x418]
    thr=min(math.cos(math.radians(D1*1.22)),0.999402948355)
    if s<thr:
        p=(u2**85)*P[0x380]
        col=lerp(col,P[0x360],p)
    else:
        col=lerp(col,P[0x360],P[0x380])  # sun disc (approx; +0.305 case not handled)
    m=0.7+0.5*u
    col=[c*m for c in col]
    s2=dot(d,P[0x3b8]); v=(s2+1)*0.5
    q=(v**P[0x3e8] if v>0 else 0.0)
    col=lerp(col,P[0x3dc],q*q*P[0x3f0])
    r=(v**120)*P[0x3f0]
    C=P[0x3dc]
    col=[col[0]+(C[0]+0.05468833447776)*r, col[1]+(C[1]+0.06640726329442)*r, col[2]+(C[2]+0.12500190737777)*r]
    return col
def params2(e,S,P):
    for k in (0x250,0x238,0x558,0x560): P[k]=rdd(e,S+k)
    for k in (0x568,0x574): P[k]=rd3f(e,S+k)
    return P
def haze(P,d,col):
    f=P['flags']
    if not (f&0x80) or f&0x400 or f&0x800 or d[1]==0: return col
    t=abs(P[0x4c8]/(2*d[1]))
    if P[0x250]>0: return None  # other path not transcribed
    if P[0x238]<=0: return col
    x=t-P[0x558]
    if x<=0: return col
    x=min(x,1e9)/P[0x560]
    fr=[1-math.exp(-P[0x574][i]*x) for i in range(3)]
    return [c+(h-c)*k for c,h,k in zip(col,P[0x568],fr)]
def params3(e,S,P):
    for k in (0x258,0x580,0x588): P[k]=rdd(e,S+k)
    P[0x590]=rd3f(e,S+0x590)
    return P
FOGK=None
def haze_all(P,d,col,oy=0.0,k70=10.0):
    f=P['flags']
    if not (f&0x80) or f&0x400 or f&0x800 or d[1]==0: return col
    t=abs(P[0x4c8]/(2*d[1]))
    if P[0x250]>0 and P[0x258]>0:
        x=t-P[0x580]
        if x>0:
            h0=1-(P[0x580]*d[1]+oy)/P[0x250]
            h1=1-(t*d[1]+oy)/P[0x250]
            h1=max(h1,0.0)
            lo,hi=(h1,h0) if h1<h0 else (h0,h1)
            D=x*(hi+lo)*0.5
            e=(1-P[0x588])*P[0x258]+P[0x588]
            if P[0x258]<0.1: D*=P[0x258]*k70
            if D>0:
                fr=min(D/e,1.0)
                col=[c+(h-c)*fr for c,h in zip(col,P[0x590])]
    if P[0x238]<=0: return col
    x=t-P[0x558]
    if x<=0: return col
    x=min(x,1e9)/P[0x560]
    fr=[1-math.exp(-P[0x574][i]*x) for i in range(3)]
    return [c+(h-c)*k for c,h,k in zip(col,P[0x568],fr)]
import colorsys
def params4(e,S,P):
    for k in (0x420,0x438,0x440,0x448): P[k]=rdd(e,S+k)
    return P
def dome2(P,d):
    f=P['flags']
    s=dot(d,P[0x348]); u=(s+1)*0.5; u2=u*u
    w=(1-abs(d[1]))**2
    D1=P[0x418]; Dsun=Dmoon=D1
    if f&0x100000:
        Dsun=D1+(P[0x420]-D1)*(1-abs(P[0x348][1]))**3
        Dmoon=D1+(P[0x420]-D1)*(1-abs(P[0x3b8][1]))**3
    col=lerp(P[0x324],P[0x330],min(P[0x4c0]*w,1.0))
    col=lerp(col,P[0x36c],(u**P[0x378] if u>0 else 0)*P[0x380])
    B=P[0x36c]
    for flag,R,W,k in ((0x10000,22.0,P[0x440],0.9),(0x2000000,46.0,P[0x448],0.06)):
        if not f&flag: continue
        c30=math.cos(math.radians(R-0.2*W)); c48=math.cos(math.radians(R)); c38=math.cos(math.radians(0.8*W+R))
        if c38<s<c30:
            hc=colorsys.hls_to_rgb(((s-c38)/(c30-c38))%1.0,0.5,0.5)
            H=lerp(list(hc),B,0.95)
            fr=(1-(c48-s)/(c48-c38)) if s<c48 else (1-(s-c48)/(c30-c48))
            fr*=P[0x438]*k*P[0x380]
            col=lerp(col,H,fr)
    thr=min(math.cos(math.radians(Dsun*1.22)),0.999402948355)
    if s<thr: col=lerp(col,P[0x360],(u2**85)*P[0x380])
    else: col=lerp(col,P[0x360],P[0x380])
    col=[c*(0.7+0.5*u) for c in col]
    s2=dot(d,P[0x3b8]); v=(s2+1)*0.5
    q=(v**P[0x3e8] if v>0 else 0.0)
    col=lerp(col,P[0x3dc],q*q*P[0x3f0])
    r=(v**120)*P[0x3f0]; C=P[0x3dc]
    col=[col[0]+(C[0]+0.05468833447776)*r, col[1]+(C[1]+0.06640726329442)*r, col[2]+(C[2]+0.12500190737777)*r]
    return col
