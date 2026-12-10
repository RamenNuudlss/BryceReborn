//! Bryce's session random generator, as Axiom.dll keeps it (gdb, docs/re-notes/lab-preview.md,
//! real/matrng): three state words (s, i, j) stepped as s ^= T[i & 31]; s ^= T[32 + (j & 31)];
//! i += 1; j += s, with T the 64 words of Axiom's CMath::noise32 table (read from the user's
//! Axiom.dll at run time, VA 0x1009b860). The exe seeds it with (timeGetTime(), 1, 1) at start
//! (0x509ae0 .. 0x509b03), so it depends on how long Windows has been up.

/// The generator. `None` from `from_dll` when the table cannot be read.
#[derive(Clone, Debug)]
pub struct AxiomRng {
    t: [u32; 64],
    s: u32,
    i: u32,
    j: u32,
}

/// The table's virtual address in Axiom.dll.
const TABLE_VA: u32 = 0x1009_b860;

impl AxiomRng {
    /// Read the table from `dll` and seed with (seed, 1, 1).
    pub fn from_dll(dll: &std::path::Path, seed: u32) -> Option<AxiomRng> {
        let d = std::fs::read(dll).ok()?;
        let u16_at = |o: usize| Some(u16::from_le_bytes(d.get(o..o + 2)?.try_into().ok()?));
        let u32_at = |o: usize| Some(u32::from_le_bytes(d.get(o..o + 4)?.try_into().ok()?));
        let pe = u32_at(0x3c)? as usize;
        let n = u16_at(pe + 6)? as usize;
        let opt = u16_at(pe + 20)? as usize;
        let base = u32_at(pe + 52)?;
        let sec = pe + 24 + opt;
        let rva = TABLE_VA.checked_sub(base)?;
        let off = (0..n).find_map(|k| {
            let h = sec + k * 40;
            let (vsize, va, raw) = (u32_at(h + 8)?, u32_at(h + 12)?, u32_at(h + 20)?);
            (va <= rva && rva + 256 <= va + vsize).then(|| (raw + rva - va) as usize)
        })?;
        let mut t = [0u32; 64];
        for (k, w) in t.iter_mut().enumerate() {
            *w = u32_at(off + 4 * k)?;
        }
        Some(AxiomRng { t, s: seed, i: 1, j: 1 })
    }

    /// One step; returns the new s.
    pub fn step(&mut self) -> u32 {
        self.s ^= self.t[(self.i & 31) as usize];
        self.s ^= self.t[32 + (self.j & 31) as usize];
        self.i = self.i.wrapping_add(1);
        self.j = self.j.wrapping_add(self.s);
        self.s
    }

    /// Bryce's pick from a library of `count` entries (0x41d1f0): one step, then
    /// trunc((count - 1) * s / 2^32), so the last entry is never chosen.
    pub fn pick(&mut self, count: usize) -> usize {
        let s = self.step() as f64 * (1.0 / 4_294_967_296.0);
        (((count.max(1) - 1) as f64) * s) as usize
    }
}
