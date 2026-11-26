"""Run a Bryce 3D routine in Unicorn on a gdb core snapshot of the live program (local harness).
usage (library): emu = CoreEmu('/tmp/lt.core.N'); emu.thiscall(fn, this, [args]) -> eax"""
import struct, mmap
from unicorn import Uc, UC_ARCH_X86, UC_MODE_32, UC_HOOK_MEM_UNMAPPED, UcError
from unicorn.x86_const import *

class CoreEmu:
    def __init__(self, path, limit=0x7f000000):
        self.f = open(path, 'rb'); self.m = mmap.mmap(self.f.fileno(), 0, access=mmap.ACCESS_READ)
        m = self.m
        assert m[:4] == b'\x7fELF' and m[4] == 1, 'need a 32-bit core'
        phoff, = struct.unpack_from('<I', m, 28); phentsize, phnum = struct.unpack_from('<HH', m, 42)
        self.uc = uc = Uc(UC_ARCH_X86, UC_MODE_32)
        self.segs = []
        for i in range(phnum):
            p_type, off, vaddr, paddr, filesz, memsz, flags, align = struct.unpack_from('<8I', m, phoff + i * phentsize)
            if p_type != 1 or memsz == 0 or vaddr >= limit:
                continue
            lo = vaddr & ~0xfff; hi = (vaddr + memsz + 0xfff) & ~0xfff
            try:
                uc.mem_map(lo, hi - lo)
            except UcError:
                continue
            if filesz:
                uc.mem_write(vaddr, bytes(m[off:off + filesz]))
            self.segs.append((lo, hi))
        def free(size):
            spans = sorted(self.segs)
            a = 0x10000000
            for lo, hi in spans:
                if lo >= a + size and lo > a:
                    if all(not (a < h and a + size > l) for l, h in spans):
                        return a
                if hi > a:
                    a = (hi + 0xffff) & ~0xffff
            return a
        self.STACK = free(0x200000)
        uc.mem_map(self.STACK, 0x200000); self.segs.append((self.STACK, self.STACK + 0x200000))
        self.SCR = free(0x100000)
        uc.mem_map(self.SCR, 0x100000); self.segs.append((self.SCR, self.SCR + 0x100000))
        uc.mem_write(self.SCR, b'\xf4' * 16)  # hlt: return address target

    def thiscall(self, fn, this, args=(), max_insn=50_000_000):
        uc = self.uc
        sp = self.STACK + 0x1f0000
        for a in reversed(list(args)):
            sp -= 4; uc.mem_write(sp, struct.pack('<I', a))
        sp -= 4; uc.mem_write(sp, struct.pack('<I', self.SCR))
        uc.reg_write(UC_X86_REG_ESP, sp); uc.reg_write(UC_X86_REG_ECX, this)
        uc.emu_start(fn, self.SCR, count=max_insn)
        return uc.reg_read(UC_X86_REG_EAX)

    def rd(self, a, n): return bytes(self.uc.mem_read(a, n))
    def wr(self, a, b): self.uc.mem_write(a, b)
