import sys,pefile
from capstone import Cs,CS_ARCH_X86,CS_MODE_32
def dis(fn,rva,n=80,stop_ret=True):
    pe=pefile.PE(fn,fast_load=True); base=pe.OPTIONAL_HEADER.ImageBase
    data=pe.get_memory_mapped_image()
    md=Cs(CS_ARCH_X86,CS_MODE_32)
    out=[]
    for i,ins in enumerate(md.disasm(data[rva:rva+4096],base+rva)):
        out.append(f'{ins.address:08x}  {ins.mnemonic:7} {ins.op_str}')
        if (stop_ret and ins.mnemonic=='ret') or i>=n: break
    return '\n'.join(out)
if __name__=='__main__':
    print(dis(sys.argv[1],int(sys.argv[2],16),int(sys.argv[3]) if len(sys.argv)>3 else 80))

def rng(fn,start,end):
    pe=pefile.PE(fn,fast_load=True); base=pe.OPTIONAL_HEADER.ImageBase; img=pe.get_memory_mapped_image()
    md=Cs(CS_ARCH_X86,CS_MODE_32)
    return '\n'.join(f'{i.address:08x}  {i.mnemonic:7} {i.op_str}' for i in md.disasm(img[start-base:end-base],start))
