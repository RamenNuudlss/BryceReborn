//! Pictures on the Windows clipboard, as the Pictures window puts and takes them (Bryce 3D.exe
//! 0x4ce8c0): a 32-bit device-independent bitmap, bottom row first, the alpha in its fourth byte.

use reborn_core::picture::Image;

thread_local! {
    /// The clipboard of runs without a person: those never touch the system's.
    static OWN: std::cell::RefCell<Option<Image>> = const { std::cell::RefCell::new(None) };
}

/// Driven by a script (the replays and checks), not by a person.
pub fn scripted() -> bool {
    ["REBORN_SCRIPT", "REBORN_SNAPSHOT", "REBORN_ASSET_TEST"].iter().any(|k| std::env::var_os(k).is_some())
}

/// Copy, for the editors.
pub fn copy(i: Image) {
    if !scripted() {
        put(&i);
    }
    OWN.with(|c| *c.borrow_mut() = Some(i));
}

/// Paste, for the editors.
pub fn paste() -> Option<Image> {
    let own = || OWN.with(|c| c.borrow().clone());
    if scripted() || cfg!(not(windows)) { own() } else { get() }
}

/// `i` as the memory block of a CF_DIB.
#[cfg_attr(not(windows), allow(dead_code))]
fn dib(i: &Image) -> Vec<u8> {
    let mut d = Vec::with_capacity(40 + i.px.len() * 4);
    for v in [40, i.w as u32, i.h as u32, 1 | 32 << 16, 0, (i.w * i.h * 4) as u32, 0, 0, 0, 0] {
        d.extend_from_slice(&v.to_le_bytes());
    }
    for r in i.px.chunks_exact(i.w.max(1)).rev() {
        d.extend(r.iter().flat_map(|p| [p[2], p[1], p[0], p[3]]));
    }
    d
}

/// A CF_DIB block read as the bitmap file it is but for that file's first 14 bytes. In a 32-bit one
/// the fourth byte is the alpha.
#[cfg_attr(not(windows), allow(dead_code))]
fn from_dib(d: &[u8]) -> Option<Image> {
    let u = |o: usize| d.get(o..o + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let (head, bits, comp, used) = (u(0)? as usize, u(12)? >> 16, u(16)?, u(32)? as usize);
    let (w, h) = (u(4)? as usize, u(8)? as i32);
    let colours = if bits <= 8 { if used == 0 { 1usize << bits } else { used } } else { 0 };
    let masks = if comp == 3 && head == 40 { 12 } else { 0 };
    let start = head.checked_add(masks + colours.checked_mul(4)?)?;
    if bits == 32 {
        let rows = h.unsigned_abs() as usize;
        let body = d.get(start..start.checked_add(w.checked_mul(rows)?.checked_mul(4)?)?)?;
        let at = |y: usize| if h > 0 { rows - 1 - y } else { y };
        let px = (0..rows).flat_map(|y| body[at(y) * w * 4..][..w * 4].chunks_exact(4).map(|p| [p[2], p[1], p[0], p[3]])).collect();
        return Some(Image { w, h: rows, px });
    }
    let mut f = b"BM".to_vec();
    f.extend_from_slice(&((d.len() + 14) as u32).to_le_bytes());
    f.extend_from_slice(&[0; 4]);
    f.extend_from_slice(&((start + 14) as u32).to_le_bytes());
    f.extend_from_slice(d);
    reborn_core::import::decode_bmp(&f)
}

#[cfg(windows)]
mod sys {
    use std::ffi::c_void;
    #[link(name = "user32")]
    unsafe extern "system" {
        pub fn OpenClipboard(w: *mut c_void) -> i32;
        pub fn CloseClipboard() -> i32;
        pub fn EmptyClipboard() -> i32;
        pub fn SetClipboardData(f: u32, h: *mut c_void) -> *mut c_void;
        pub fn GetClipboardData(f: u32) -> *mut c_void;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        pub fn GlobalAlloc(f: u32, n: usize) -> *mut c_void;
        pub fn GlobalFree(h: *mut c_void) -> *mut c_void;
        pub fn GlobalLock(h: *mut c_void) -> *mut c_void;
        pub fn GlobalUnlock(h: *mut c_void) -> i32;
        pub fn GlobalSize(h: *mut c_void) -> usize;
    }
    pub const DIB: u32 = 8;
}

#[cfg(windows)]
pub fn put(i: &Image) {
    let d = dib(i);
    // SAFETY: the block is as large as what is copied into it, and is the clipboard's once
    // SetClipboardData has taken it.
    unsafe {
        let h = sys::GlobalAlloc(2, d.len());
        if h.is_null() {
            return;
        }
        let p = sys::GlobalLock(h);
        if p.is_null() || sys::OpenClipboard(std::ptr::null_mut()) == 0 {
            sys::GlobalFree(h);
            return;
        }
        std::ptr::copy_nonoverlapping(d.as_ptr(), p.cast::<u8>(), d.len());
        sys::GlobalUnlock(h);
        sys::EmptyClipboard();
        if sys::SetClipboardData(sys::DIB, h).is_null() {
            sys::GlobalFree(h);
        }
        sys::CloseClipboard();
    }
}

#[cfg(windows)]
pub fn get() -> Option<Image> {
    // SAFETY: the block is read only while the clipboard is open and it is locked, and no further
    // than its own size.
    unsafe {
        if sys::OpenClipboard(std::ptr::null_mut()) == 0 {
            return None;
        }
        let h = sys::GetClipboardData(sys::DIB);
        let p = if h.is_null() { h } else { sys::GlobalLock(h) };
        let d = (!p.is_null()).then(|| std::slice::from_raw_parts(p.cast::<u8>(), sys::GlobalSize(h)).to_vec());
        if d.is_some() {
            sys::GlobalUnlock(h);
        }
        sys::CloseClipboard();
        from_dib(&d?)
    }
}

#[cfg(not(windows))]
pub fn put(_: &Image) {}

#[cfg(not(windows))]
pub fn get() -> Option<Image> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_comes_back_from_its_bitmap() {
        let i = Image { w: 3, h: 2, px: (0..6u8).map(|k| [k, k * 2, k * 3, 255 - k]).collect() };
        let j = from_dib(&dib(&i)).unwrap();
        assert_eq!((j.w, j.h, j.px), (i.w, i.h, i.px));
    }
}
