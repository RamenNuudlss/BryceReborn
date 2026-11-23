"""InstallShield 3 'Z' archive extractor (data.1 / _SETUP.LIB style, magic 13 5D 65 8C)."""
import struct, sys, os
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from blast import explode


def entries(d):
    assert d[:4] == bytes.fromhex('135d658c'), 'not an IS3 archive'
    file_count = struct.unpack_from('<H', d, 0x0c)[0]
    dir_table, = struct.unpack_from('<I', d, 41)
    dir_count, = struct.unpack_from('<H', d, 49)
    p = dir_table
    dirs = []
    for _ in range(dir_count):
        fc, chunk, nlen = struct.unpack_from('<HHH', d, p)
        name = d[p + 6:p + 6 + nlen].decode('latin1')
        dirs.append((name, fc))
        p += chunk
    out = []
    for dname, fc in dirs:
        for _ in range(fc):
            # Each file record is self-sized: u8 ?, u16 chunk size, ...
            usize, csize, off = struct.unpack_from('<III', d, p + 3)
            nlen = d[p + 0x1d]
            name = d[p + 0x1e:p + 0x1e + nlen].split(b'\0')[0].decode('latin1')
            chunk, = struct.unpack_from('<H', d, p + 0x17)
            out.append((dname, name, off, csize, usize))
            p += chunk
    return file_count, out


if __name__ == '__main__':
    src, dst = sys.argv[1], sys.argv[2]
    d = open(src, 'rb').read()
    n, es = entries(d)
    print(f'{n} files declared, {len(es)} found')
    for dname, name, off, csize, usize in es:
        path = os.path.join(dst, dname.replace('\\', '/'), name)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        try:
            data = explode(d[off:off + csize])
            ok = 'ok' if len(data) == usize else f'SIZE {len(data)}!={usize}'
        except Exception as e:
            data = b''
            ok = f'FAIL {e}'
        open(path, 'wb').write(data)
        print(f'{usize:>10} {dname}\\{name} {ok}')
