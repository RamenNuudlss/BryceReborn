import sys
d=open(sys.argv[1],'rb').read(); a=int(sys.argv[2],0); n=int(sys.argv[3],0)
for i in range(a,min(a+n,len(d)),16):
    c=d[i:i+16]; print(f"{i:08x}  "+' '.join(f'{b:02x}' for b in c).ljust(48)+'  '+''.join(chr(b) if 32<=b<127 else '.' for b in c))
