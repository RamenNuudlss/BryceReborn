"""Run Bryce's own texture evaluator on a .br3 texture record (local ground truth)."""
import sys, struct
sys.path.insert(0, '/home/claude/re')
from emu import Bryce, SCRATCH
from br3py import Comp

TEX = SCRATCH + 0x10000
BASE = 0x1f8          # file offset of runtime offset 0
COMPS = (0x50, 0x160, 0x270)

def load_record(b, rec):
    obj = bytearray(rec[BASE:]) + bytearray(0x200)
    for c in COMPS:
        for k in list(range(5)) + list(range(7, 12)):   # angles/scales (main at +0xc, turbulence at +0x28): ints in the file
            o = c + 0xc + 4 * k
            v = struct.unpack_from('<i', obj, o)[0]
            struct.pack_into('<f', obj, o, float(v))
    b.uc.mem_write(TEX, bytes(obj))
    for c in COMPS:
        b.call(0x5b06e0, (TEX + c,))
        b.call(0x5b07e0, (TEX + c,))
    return TEX

def comp_matrix(b, c):
    return struct.unpack('<9d', b.uc.mem_read(TEX + c + 0x60, 72))

def evaluate(b, x, y, z):
    args = struct.unpack('<6I', struct.pack('<3d', x, y, z)) + (TEX,)
    b.call(0x5a8170, args)
    return bytes(b.uc.mem_read(TEX + 0x380, 0x40))

def find(scene, name):
    for cl, n, m, d in Comp(scene).objects():
        if cl == 'C3dTexture' and n == name and d[:4] == b'\x01\0\0\0':
            return d

if __name__ == '__main__':
    rec = find('/home/claude/wineprefix/drive_c/scenes/animatecamera.br3', sys.argv[1] if len(sys.argv) > 1 else 'Fire')
    b = Bryce()
    load_record(b, rec)
    for i, c in enumerate(COMPS):
        print('comp', i, 'runtime matrix', [round(v, 3) for v in comp_matrix(b, c)])
        print('        file matrix', [round(v, 3) for v in struct.unpack_from('<9d', rec, BASE + c + 0x60)])
    out = evaluate(b, 0.3, 0.2, 0.1)
    print(out.hex())

def be_to_le(rec):
    """Byte-swap a big-endian (Mac) C3dTexture record into the PC layout."""
    out = bytearray(rec)
    dbl = set()
    for c in COMPS:
        for k in range(9):
            dbl.add(BASE + c + 0x60 + 8 * k); dbl.add(BASE + c + 0xb8 + 8 * k)
    for o in range(0x388, 0x3a8, 8): dbl.add(BASE + o)
    o = 0
    while o + 4 <= len(rec):
        if o in dbl:
            out[o:o + 8] = rec[o:o + 8][::-1]; o += 8; continue
        out[o:o + 4] = rec[o:o + 4][::-1]; o += 4
    return bytes(out)
