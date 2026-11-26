"""noisecheck.py core type [mode...]: Bryce's noise routine (table 0x5af120) vs Reborn's noise()."""
import sys, struct, random, subprocess, os
sys.path.insert(0, os.path.dirname(__file__))
from coreemu import CoreEmu
from skymodel import cdecl
from unicorn.x86_const import UC_X86_REG_FP0
import pefile
e = CoreEmu(sys.argv[1]); t = int(sys.argv[2])
modes = [int(m) for m in sys.argv[3:]] or [0, 1, 2]
pe = pefile.PE('/home/claude/wineprefix2/drive_c/Bryce3D/Bryce 3D.exe'); base = pe.OPTIONAL_HEADER.ImageBase
stub = pe.get_data(0x5af120 - base + 4 * t, 4); entry = struct.unpack('<I', stub)[0]
fn = struct.unpack('<I', pe.get_data(entry + 1 - base, 4))[0]   # mov eax, imm32
def st0():
    m, ex = e.uc.reg_read(UC_X86_REG_FP0); sign = -1 if ex & 0x8000 else 1; ex &= 0x7fff
    return 0.0 if m == 0 else sign * m * 2.0 ** (ex - 16383 - 63)
def call_st0(fn, args):
    """cdecl call returning st0. The stub is written once and reads fn/args from memory: Unicorn
    caches translated code, so a stub rewritten in place would keep running the old one."""
    S = e.SCR + 0x200; A = e.SCR + 0x380; OUT = e.SCR + 0x400
    n = len(args)
    if getattr(call_st0, 'n', None) != n:
        assert getattr(call_st0, 'n', None) is None, 'one arity per process'
        code = b''.join(b'\xff\x35' + struct.pack('<I', A + 4 * i) for i in reversed(range(n)))
        code += b'\xff\x15' + struct.pack('<I', A + 0x40) + b'\x83\xc4' + bytes([4 * n])
        code += b'\xdd\x1d' + struct.pack('<I', OUT) + b'\xf4'
        e.wr(S, code); call_st0.n = n; call_st0.end = S + len(code) - 1
    e.wr(A, struct.pack('<%dI' % n, *args)); e.wr(A + 0x40, struct.pack('<I', fn))
    from unicorn.x86_const import UC_X86_REG_ESP
    e.uc.reg_write(UC_X86_REG_ESP, e.STACK + 0x1f0000)
    e.uc.emu_start(S, call_st0.end, count=50_000_000)
    return struct.unpack('<d', e.rd(OUT, 8))[0]
random.seed(11)
P = e.SCR + 0x800
for mode in modes:
    pts = [(random.uniform(-40, 40), random.uniform(-40, 40), random.uniform(-40, 40)) for _ in range(int(os.environ.get('NPTS', 12)))]
    br = []
    for p in pts:
        e.wr(P, struct.pack('<3d', *p))
        br.append(call_st0(fn, [P, P + 8, P + 16, mode & 0xffffffff]))
    out = subprocess.run(['/home/claude/bryce-reborn/target/release/examples/noisetest', str(t), str(mode)] + [str(v) for p in pts for v in p],
                         capture_output=True, text=True, env=dict(os.environ, REBORN_BRYCE='/home/claude/wineprefix/drive_c/Bryce3D')).stdout.split()
    ours = [float(x) for x in out]
    d = max(abs(a - b) for a, b in zip(br, ours))
    if os.environ.get('SHOWBAD'):
        for p, a, b in zip(pts, br, ours):
            if abs(a - b) > 1e-6: print('  bad', [round(v, 3) for v in p], a, b)
    print(f'type {t} mode {mode} fn {fn:#x} maxdiff {d:.2e}', '' if d < 1e-6 else f'bryce {[round(x,4) for x in br[:4]]} ours {[round(x,4) for x in ours[:4]]}')
if os.environ.get('DET'):
    for p in [(1.3, 2.7, 0.4), (5.5, -3.2, 8.1), (1.3, 2.7, 0.4)]:
        e.wr(P, struct.pack('<3d', *p)); print(p, call_st0(fn, [P, P + 8, P + 16, 1]))
