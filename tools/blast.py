"""PKWARE Data Compression Library (implode) decompressor.

This is an altered version: a port to Python of blast.c from zlib's contrib/blast, whose notice is:

  Copyright (C) 2003, 2012, 2013 Mark Adler

  This software is provided 'as-is', without any express or implied warranty. In no event will the
  author be held liable for any damages arising from the use of this software.

  Permission is granted to anyone to use this software for any purpose, including commercial
  applications, and to alter it and redistribute it freely, subject to the following restrictions:

  1. The origin of this software must not be misrepresented; you must not claim that you wrote the
     original software. If you use this software in a product, an acknowledgment in the product
     documentation would be appreciated but is not required.
  2. Altered source versions must be plainly marked as such, and must not be misrepresented as being
     the original software.
  3. This notice may not be removed or altered from any source distribution.

  Mark Adler    madler@alumni.caltech.edu
"""

MAXBITS = 13

class _Huff:
    def __init__(self, rep):
        # rep: compact run-length description of code lengths
        lengths = []
        for b in rep:
            l = (b & 15)
            n = (b >> 4) + 1
            lengths += [l] * n
        self.count = [0] * (MAXBITS + 1)
        for l in lengths:
            self.count[l] += 1
        offs = [0] * (MAXBITS + 1)
        for i in range(1, MAXBITS):
            offs[i + 1] = offs[i] + self.count[i]
        self.symbol = [0] * len(lengths)
        for sym, l in enumerate(lengths):
            if l:
                self.symbol[offs[l]] = sym
                offs[l] += 1


_LITLEN = [11, 124, 8, 7, 28, 7, 188, 13, 76, 4, 10, 8, 12, 10, 12, 10, 8, 23, 8, 9, 7, 6, 7, 8, 7, 6, 55, 8, 23, 24, 12, 11, 7, 9, 11, 12, 6, 7, 22, 5, 7, 24, 6, 11, 9, 6, 7, 22, 7, 11, 38, 7, 9, 8, 25, 11, 8, 11, 9, 12, 8, 12, 5, 38, 5, 38, 5, 11, 7, 5, 6, 21, 6, 10, 53, 8, 7, 24, 10, 27, 44, 253, 253, 253, 252, 252, 252, 13, 12, 45, 12, 45, 12, 61, 12, 45, 44, 173]
_LENLEN = [2, 35, 36, 53, 38, 23]
_DISTLEN = [2, 20, 53, 230, 247, 151, 248]
_BASE = [3, 2, 4, 5, 6, 7, 8, 9, 10, 12, 16, 24, 40, 72, 136, 264]
_EXTRA = [0, 0, 0, 0, 0, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8]

LITCODE = _Huff(_LITLEN)
LENCODE = _Huff(_LENLEN)
DISTCODE = _Huff(_DISTLEN)


class _State:
    def __init__(self, data):
        self.data = data
        self.pos = 0
        self.bitbuf = 0
        self.bitcnt = 0

    def bits(self, need):
        val = self.bitbuf
        while self.bitcnt < need:
            if self.pos >= len(self.data):
                raise EOFError("blast: out of input")
            val |= self.data[self.pos] << self.bitcnt
            self.pos += 1
            self.bitcnt += 8
        self.bitbuf = val >> need
        self.bitcnt -= need
        return val & ((1 << need) - 1)

    def decode(self, h):
        # Codes are stored bit-reversed (MSB first within the code).
        code = first = index = 0
        bitbuf = self.bitbuf
        left = self.bitcnt
        length = 1
        nextc = 1
        while True:
            while left:
                code |= (bitbuf & 1) ^ 1
                bitbuf >>= 1
                count = h.count[length]
                if code < first + count:
                    self.bitbuf = bitbuf
                    self.bitcnt = (self.bitcnt - length) & 7
                    return h.symbol[index + (code - first)]
                index += count
                first += count
                first <<= 1
                code <<= 1
                length += 1
                left -= 1
            left = (MAXBITS + 1) - length
            if left == 0:
                raise ValueError("blast: bad code")
            if self.pos >= len(self.data):
                raise EOFError("blast: out of input")
            bitbuf = self.data[self.pos]
            self.pos += 1
            if left > 8:
                left = 8


def explode(data: bytes) -> bytes:
    s = _State(data)
    lit = s.bits(8)
    if lit > 1:
        raise ValueError("blast: bad literal flag")
    dictbits = s.bits(8)
    if dictbits < 4 or dictbits > 6:
        raise ValueError("blast: bad dictionary size")
    out = bytearray()
    while True:
        if s.bits(1):
            sym = s.decode(LENCODE)
            length = _BASE[sym] + s.bits(_EXTRA[sym])
            if length == 519:
                break
            symbits = 2 if length == 2 else dictbits
            dist = s.decode(DISTCODE) << symbits
            dist += s.bits(symbits)
            dist += 1
            if dist > len(out):
                raise ValueError("blast: distance too far back")
            start = len(out) - dist
            for i in range(length):
                out.append(out[start + i])
        else:
            sym = s.decode(LITCODE) if lit else s.bits(8)
            out.append(sym)
    return bytes(out)
