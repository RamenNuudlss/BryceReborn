import sys,struct; sys.path.insert(0,'/home/claude/re')
from emu import Bryce, STUB, SCRATCH
from keystone import Ks, KS_ARCH_X86, KS_MODE_32
TBL = SCRATCH + 0x5000; IDX = SCRATCH + 0x4ff0
def install(b):
    ks = Ks(KS_ARCH_X86, KS_MODE_32)
    code = ks.asm(f'mov eax,[{IDX:#x}]; fld qword ptr [eax*8+{TBL:#x}]; inc eax; mov [{IDX:#x}],eax; ret', STUB + 0xa00)[0]
    b.uc.mem_write(STUB + 0xa00, bytes(code)); return STUB + 0xa00
def run(b, fn, stub, vals, n, P=(1.0,2.0,3.0), mode=2):
    b.uc.mem_write(IDX, struct.pack('<I', 0)); b.uc.mem_write(TBL, struct.pack('<%dd' % len(vals), *vals))
    return b.call(fn, (stub, b.put_doubles(0x900, *P), mode, n), fpu_result=True)
