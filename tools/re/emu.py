"""Run Bryce 3D.exe routines in a CPU emulator to get ground-truth values (local test harness only)."""
import struct, pefile
from unicorn import Uc, UC_ARCH_X86, UC_MODE_32, UC_HOOK_MEM_UNMAPPED
from unicorn.x86_const import UC_X86_REG_ESP, UC_X86_REG_EIP, UC_X86_REG_EAX

EXE = '/home/claude/wineprefix/drive_c/Bryce3D/Bryce 3D.exe'
BASE = 0x400000
STACK, STACK_SZ = 0x10000000, 0x100000
SCRATCH = 0x20000000
STUB = 0x30000000

class Bryce:
    def __init__(self):
        pe = pefile.PE(EXE)
        img = pe.get_memory_mapped_image()
        size = (len(img) + 0xfff) & ~0xfff
        self.uc = uc = Uc(UC_ARCH_X86, UC_MODE_32)
        uc.mem_map(BASE, size + 0x100000)
        uc.mem_write(BASE, img)
        uc.mem_map(STACK, STACK_SZ)
        uc.mem_map(SCRATCH, 0x100000)
        uc.mem_map(STUB, 0x1000)
        from keystone import Ks, KS_ARCH_X86, KS_MODE_32
        ks = Ks(KS_ARCH_X86, KS_MODE_32)
        # msvcrt _ftol: truncate st0 to int64 in edx:eax and pop it.
        ftol = ks.asm('sub esp,12; fnstcw word ptr [esp]; mov ax, word ptr [esp]; or ax,0x0c00; '
                      'mov word ptr [esp+2],ax; fldcw word ptr [esp+2]; fistp qword ptr [esp+4]; '
                      'fldcw word ptr [esp]; mov eax,[esp+4]; mov edx,[esp+8]; add esp,12; ret')[0]
        # Every import gets a trap address so unexpected calls are reported by name.
        TRAPS = 0x31000000
        uc.mem_map(TRAPS, 0x10000)
        uc.mem_write(TRAPS, b'\xf4' * 0x10000)
        self.imports = {}
        k = 0
        for imp in pe.DIRECTORY_ENTRY_IMPORT:
            for it in imp.imports:
                name = (it.name or b'ord%d' % it.ordinal).decode()
                uc.mem_write(it.address, struct.pack('<I', TRAPS + 4 * k))
                self.imports[TRAPS + 4 * k] = imp.dll.decode() + '!' + name
                k += 1
        self.FTOL = STUB + 0x800
        uc.mem_write(self.FTOL, bytes(ftol))
        uc.mem_write(0x63cb88, struct.pack('<I', self.FTOL))
        sq = ks.asm('fld qword ptr [esp+4]; fsqrt; ret')[0]
        uc.mem_write(STUB + 0x900, bytes(sq))
        uc.mem_write(0x63c5d8, struct.pack('<I', STUB + 0x900))   # Axiom CMath::sqrt_
        # Axiom CImVector (packed 0x00RRGGBB): copy constructor and Set(r, g, b)
        cp = ks.asm('mov eax,ecx; mov ecx,[esp+4]; mov edx,[ecx]; mov [eax],edx; ret 4')[0]
        st = ks.asm('mov edx,[esp+0xc]; and edx,0xff; xor eax,eax; mov ah,[esp+4]; mov al,[esp+8]; shl eax,8; or eax,edx; mov [ecx],eax; ret 0xc')[0]
        uc.mem_write(STUB + 0x940, bytes(cp)); uc.mem_write(0x63c3c4, struct.pack('<I', STUB + 0x940))
        uc.mem_write(STUB + 0x980, bytes(st)); uc.mem_write(0x63c080, struct.pack('<I', STUB + 0x980))
        self.call(0x5a87c0)  # permutation table init

    def call(self, fn, args=(), fpu_result=False):
        uc = self.uc
        # stub: call fn ; [fstp qword [SCRATCH]] ; hlt
        # Fixed stub (Unicorn caches translated code): fninit; fldcw [cw]; call [target]; fstp qword [SCRATCH]; hlt
        uc.mem_write(STUB + 0xf00, struct.pack('<HxxI', 0x027f, fn))
        code = (b'\xdb\xe3' + b'\xd9\x2d' + struct.pack('<I', STUB + 0xf00)
                + b'\xff\x15' + struct.pack('<I', STUB + 0xf04))
        end_int = STUB + len(code)
        code += b'\xdd\x1d' + struct.pack('<I', SCRATCH)
        end_fpu = STUB + len(code)
        code += b'\xf4'
        if not getattr(self, '_stub', False):
            uc.mem_write(STUB, code)
            self._stub = True
        end = end_fpu if fpu_result else end_int
        sp = STACK + STACK_SZ - 0x1000
        for a in reversed(args):
            sp -= 4
            uc.mem_write(sp, struct.pack('<I', a & 0xffffffff))
        uc.reg_write(UC_X86_REG_ESP, sp)
        try:
            uc.emu_start(STUB, end, count=50_000_000)
        except Exception as e:
            eip = uc.reg_read(UC_X86_REG_EIP)
            raise RuntimeError(f'emulation stopped at {eip:#x} ({self.imports.get(eip, "?")}): {e}')
        eip = uc.reg_read(UC_X86_REG_EIP)
        if eip != end:
            raise RuntimeError(f'emulation did not finish: stopped at {eip:#x} ({self.imports.get(eip, "in code")})')
        if fpu_result:
            return struct.unpack('<d', uc.mem_read(SCRATCH, 8))[0]
        return uc.reg_read(UC_X86_REG_EAX)

    def put_doubles(self, off, *vals):
        self.uc.mem_write(SCRATCH + off, struct.pack('<%dd' % len(vals), *vals))
        return SCRATCH + off

    def table(self):
        return struct.unpack('<256i', self.uc.mem_read(0x637508, 1024))

if __name__ == '__main__':
    b = Bryce()
    t = b.table()
    print('perm distinct', len(set(t)), t[:8])
    for x in (0.0, 0.25, 0.5, 1.0, 3.7, 100.3, -2.5):
        p = b.put_doubles(0x100, x)
        print(x, b.call(0x5aa540, (p,), fpu_result=True))

def noise_call(b, fn, x, y, z, mode):
    px = b.put_doubles(0x200, x); py = b.put_doubles(0x208, y); pz = b.put_doubles(0x210, z)
    return b.call(fn, (px, py, pz, mode), fpu_result=True)
