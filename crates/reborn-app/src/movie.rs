//! File > Render Animation: the dialog (makemovie.dat) and the AVI it writes.
//!
//! The original's writer is its plug-in AVIExport.brm: "vids" / "DIB " (uncompressed) 24-bit
//! frames, rate = frames a second x 600 over scale 600 (0x100016ef, 0x1000171c), quality 10000,
//! every frame a key frame (AVIStreamWrite's flag 0x10, 0x1000189e), the rows bottom up and
//! padded to 4 bytes, the file's extension made ".avi" (0x10001571). An AVI already there goes.
//! Its codec choice (the Edit button, ICCompressorChoose) is Windows' own; ours writes the
//! uncompressed one it starts from.

use std::io::{Seek, SeekFrom, Write};

/// An AVI file of uncompressed frames being written.
pub struct Avi {
    f: std::io::BufWriter<std::fs::File>,
    w: usize,
    h: usize,
    /// Bytes a frame takes.
    size: u32,
    n: u32,
}

/// Up to the first frame's chunk: RIFF 12, hdrl LIST 12 + avih 64 + strl LIST 12 + strh 64 + strf 48, movi LIST 12.
const HEAD: u32 = 224;

impl Avi {
    pub fn create(path: &std::path::Path, w: usize, h: usize, fps: f64) -> std::io::Result<Avi> {
        let size = ((w * 24).div_ceil(32) * 4 * h) as u32;
        let mut a = Avi { f: std::io::BufWriter::new(std::fs::File::create(path)?), w, h, size, n: 0 };
        a.head(fps)?;
        Ok(a)
    }

    fn head(&mut self, fps: f64) -> std::io::Result<()> {
        let (w, h, n, size) = (self.w as u32, self.h as u32, self.n, self.size);
        let movi = 4 + n * (size + 8);
        let mut b: Vec<u8> = Vec::new();
        let mut word = |v: u32| b.extend(v.to_le_bytes());
        let tag = |s: &[u8; 4]| u32::from_le_bytes(*s);
        for v in [
            tag(b"RIFF"), HEAD - 8 - 4 + movi + 8 + 16 * n, tag(b"AVI "),
            tag(b"LIST"), 4 + 64 + 12 + 64 + 48, tag(b"hdrl"),
            // Has an index.
            tag(b"avih"), 56, (1e6 / fps).round() as u32, (size as f64 * fps) as u32, 0, 0x10, n, 0, 1, size, w, h, 0, 0, 0, 0,
            tag(b"LIST"), 4 + 64 + 48, tag(b"strl"),
            tag(b"strh"), 56, tag(b"vids"), tag(b"DIB "), 0, 0, 0, 600, (fps * 600.0) as u32, 0, n, size, 10000, 0, 0, w | h << 16,
            tag(b"strf"), 40, 40, w, h, 1 | 24 << 16, 0, size, 0, 0, 0, 0,
            tag(b"LIST"), movi, tag(b"movi"),
        ] {
            word(v);
        }
        debug_assert_eq!(b.len() as u32, HEAD);
        self.f.seek(SeekFrom::Start(0))?;
        self.f.write_all(&b)
    }

    /// Whether one more frame still fits the format's 32-bit sizes.
    pub fn room(&self) -> bool {
        HEAD as u64 + (self.n as u64 + 1) * (self.size as u64 + 24) < u32::MAX as u64
    }

    pub fn frame(&mut self, rgb: &[u8]) -> std::io::Result<()> {
        self.f.write_all(b"00db")?;
        self.f.write_all(&self.size.to_le_bytes())?;
        let pad = vec![0u8; self.size as usize / self.h.max(1) - self.w * 3];
        for row in rgb.chunks_exact(self.w * 3).rev() {
            let line: Vec<u8> = row.chunks_exact(3).flat_map(|p| [p[2], p[1], p[0]]).collect();
            self.f.write_all(&line)?;
            self.f.write_all(&pad)?;
        }
        self.n += 1;
        Ok(())
    }

    /// The index and the header's counts.
    pub fn finish(mut self, fps: f64) -> std::io::Result<u32> {
        self.f.write_all(b"idx1")?;
        self.f.write_all(&(16 * self.n).to_le_bytes())?;
        for k in 0..self.n {
            self.f.write_all(b"00db")?;
            for v in [0x10, 4 + k * (self.size + 8), self.size] {
                self.f.write_all(&v.to_le_bytes())?;
            }
        }
        self.head(fps)?;
        self.f.flush()?;
        Ok(self.n)
    }
}

/// An animation being rendered, a frame at a time on a thread of its own.
pub struct Movie {
    pub avi: Option<Avi>,
    pub path: std::path::PathBuf,
    pub frame: usize,
    pub last: usize,
    pub first: usize,
    pub fps: f64,
    /// The document's time before.
    pub was: f64,
    pub rx: Option<std::sync::mpsc::Receiver<Vec<u8>>>,
    pub began: std::time::Instant,
    /// Seconds from the start to the end of the last whole frame.
    pub spent: f64,
    /// The last whole frame.
    pub shown: Option<Vec<u8>>,
}

impl Movie {
    /// The panel under the document (docwindow.dat's "Elapsed Time: %s", "Remaining Time: %s",
    /// "Frame %d of %d (%d%%)"): the frames counted are the whole ones, the time left is theirs on
    /// average for each one still to come (real/th1 s8..s13: 1 of 15 (6%) 00:02 / 00:14, 8 of 15
    /// (53%) 00:12 / 00:09), before the first is done "Calculating..." (s7).
    pub fn lines(&self) -> Vec<String> {
        let clock = |s: f64| {
            let s = s.max(0.0) as u64;
            if s >= 3600 { format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{:02}:{:02}", s / 60, s % 60) }
        };
        let (n, all) = (self.frame - self.first, self.last - self.first + 1);
        let left = if n == 0 { "Calculating...".to_string() } else { clock(self.spent / n as f64 * (all - n.min(all)) as f64) };
        vec![format!("Elapsed Time: {}", clock(self.began.elapsed().as_secs_f64())), format!("Remaining Time: {left}"), format!("Frame {n} of {all} ({}%)", 100 * n / all)]
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn avi_reads_back() {
        let p = std::env::temp_dir().join(format!("reborn-avi-{}.avi", std::process::id()));
        let mut a = super::Avi::create(&p, 3, 2, 30.0).unwrap();
        a.frame(&[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18]).unwrap();
        a.frame(&[0; 18]).unwrap();
        assert_eq!(a.finish(30.0).unwrap(), 2);
        let b = std::fs::read(&p).unwrap();
        std::fs::remove_file(&p).unwrap();
        let at = |o: usize| u32::from_le_bytes(b[o..o + 4].try_into().unwrap());
        assert_eq!(at(4) as usize + 8, b.len());
        assert_eq!(&b[super::HEAD as usize - 4..super::HEAD as usize + 4], b"movi00db");
        // The bottom row first, blue first, padded to 4 bytes.
        assert_eq!(&b[232..244], &[12, 11, 10, 15, 14, 13, 18, 17, 16, 0, 0, 0]);
        assert_eq!(&b[232 + 2 * 24 + 8..][..4], b"idx1");
    }
}
