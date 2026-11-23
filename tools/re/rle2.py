"""Decode Axiom 'rle2' images (C3dCImage records): 64-byte header, then 4 channel planes,
each RLE coded as (n<0x80: n copies of next byte | 0x80+n: n literal bytes). Plane k fills byte
3-k of each little-endian dword; then bytes 0 and 1 are stored as offsets from byte 2."""
import numpy as np
def decode(d, npix):
    px=np.zeros((npix,4),np.uint8); o=0x40
    for ch in range(4):
        col=3-ch; left=npix; i=0; buf=bytearray()
        while left>0:
            k=d[o]
            if k&0x80:
                k&=0x7f; buf+=d[o+1:o+1+k]; o+=1+k
            else:
                buf+=bytes([d[o+1]])*k; o+=2
            left-=k
        px[:,col]=np.frombuffer(bytes(buf[:npix]),np.uint8)
    b2=px[:,2].astype(np.uint16)
    px[:,0]=((px[:,0]+b2)&255).astype(np.uint8); px[:,1]=((px[:,1]+b2)&255).astype(np.uint8)
    return px
