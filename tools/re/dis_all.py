import pefile,sys,pickle
from capstone import Cs,CS_ARCH_X86,CS_MODE_32
fn=sys.argv[1]; out=sys.argv[2]
pe=pefile.PE(fn); base=pe.OPTIONAL_HEADER.ImageBase
md=Cs(CS_ARCH_X86,CS_MODE_32); md.skipdata=True
lines=[]
for s in pe.sections:
    if not s.Characteristics & 0x20000000: continue
    va=base+s.VirtualAddress
    for x in md.disasm(s.get_data(),va):
        lines.append(f'{x.address:08x}  {x.mnemonic} {x.op_str}')
open(out,'w').write('\n'.join(lines))
print(len(lines))
