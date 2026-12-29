//! Gives the Windows program its icon and its version details: a .res file written by hand, which
//! the MSVC linker takes as it is. Elsewhere there is nothing to do.

use std::{env, fs, path::Path};

const NAMED: u16 = 0xffff;
const ICON: u16 = 3;
const GROUP_ICON: u16 = 14;
const VERSION: u16 = 16;

fn main() {
    println!("cargo:rerun-if-changed=icon/bryce-reborn.ico");
    println!("cargo:rerun-if-changed=build.rs");
    let var = |n: &str| env::var(n).unwrap_or_default();
    if var("CARGO_CFG_TARGET_OS") != "windows" || var("CARGO_CFG_TARGET_ENV") != "msvc" {
        return;
    }
    let ico = fs::read("icon/bryce-reborn.ico").expect("icon/bryce-reborn.ico");
    let mut res = Vec::new();
    put(&mut res, 0, 0, &[]);
    // An icon file's directory: 6 bytes, then 16 for each picture, the last 4 where it lies. The
    // resource has the picture's number there instead.
    let n = u16::from_le_bytes([ico[4], ico[5]]);
    let mut group = ico[..6].to_vec();
    for k in 0..n {
        let e = &ico[6 + 16 * k as usize..][..16];
        let at = |o: usize| u32::from_le_bytes(e[o..o + 4].try_into().unwrap()) as usize;
        put(&mut res, ICON, k + 1, &ico[at(12)..][..at(8)]);
        group.extend(&e[..12]);
        group.extend((k + 1).to_le_bytes());
    }
    put(&mut res, GROUP_ICON, 1, &group);
    let v: Vec<u16> = var("CARGO_PKG_VERSION").split('.').map(|p| p.parse().unwrap_or(0)).chain([0; 4]).take(4).collect();
    put(&mut res, VERSION, 1, &version([v[0], v[1], v[2], v[3]]));
    let out = Path::new(&var("OUT_DIR")).join("bryce-reborn.res");
    fs::write(&out, res).expect("the resource file");
    println!("cargo:rustc-link-arg-bins={}", out.display());
    // Windows gives a program's first thread 1 MB of stack, and Duplicate in statue needed more: 64,
    // of which only what is used takes memory. Elsewhere it has 8 or more.
    println!("cargo:rustc-link-arg-bins=/STACK:67108864");
}

fn put(res: &mut Vec<u8>, kind: u16, name: u16, data: &[u8]) {
    res.extend((data.len() as u32).to_le_bytes());
    res.extend(32u32.to_le_bytes());
    for w in [NAMED, kind, NAMED, name] {
        res.extend(w.to_le_bytes());
    }
    res.extend(0u32.to_le_bytes());
    // Moveable, pure, discardable; US English (the empty one that opens the file has neither).
    let (flags, lang) = if kind == 0 { (0u16, 0u16) } else { (0x1030, 0x409) };
    res.extend(flags.to_le_bytes());
    res.extend(lang.to_le_bytes());
    res.extend([0; 8]);
    res.extend(data);
    pad(res);
}

fn pad(v: &mut Vec<u8>) {
    v.resize(v.len().next_multiple_of(4), 0);
}

fn wide(s: &str) -> Vec<u8> {
    s.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect()
}

/// One block of a version resource: its length, its value's, 1 for text, its name, value, children.
fn block(name: &str, text: bool, value: &[u8], kids: &[Vec<u8>]) -> Vec<u8> {
    let mut b = vec![0, 0];
    let len = if text { value.len() / 2 } else { value.len() };
    b.extend((len as u16).to_le_bytes());
    b.extend((text as u16).to_le_bytes());
    b.extend(wide(name));
    pad(&mut b);
    b.extend(value);
    for k in kids {
        pad(&mut b);
        b.extend(k);
    }
    let n = b.len() as u16;
    b[..2].copy_from_slice(&n.to_le_bytes());
    b
}

fn version(v: [u16; 4]) -> Vec<u8> {
    let (hi, lo) = ((v[0] as u32) << 16 | v[1] as u32, (v[2] as u32) << 16 | v[3] as u32);
    // Signature, structure version, the file's and the product's, no flags, Windows NT, a program.
    let fixed: Vec<u8> = [0xfeef04bd, 0x10000, hi, lo, hi, lo, 0x3f, 0, 0x40004, 1, 0, 0, 0].iter().flat_map(|w: &u32| w.to_le_bytes()).collect();
    let dots = format!("{}.{}.{}", v[0], v[1], v[2]);
    let texts = [
        ("FileDescription", "Bryce Reborn"),
        ("ProductName", "Bryce Reborn"),
        ("LegalCopyright", "Copyright \u{a9} 2026 Landon Musgrave. All rights reserved."),
        ("OriginalFilename", "bryce-reborn.exe"),
        ("InternalName", "bryce-reborn"),
        ("Comments", "An unofficial fan project, not affiliated with or endorsed by Daz 3D."),
        ("FileVersion", &dots),
        ("ProductVersion", &dots),
    ]
    .map(|(n, t)| block(n, true, &wide(t), &[]));
    let strings = block("StringFileInfo", true, &[], &[block("040904b0", true, &[], &texts)]);
    let vars = block("VarFileInfo", true, &[], &[block("Translation", false, &[9, 4, 0xb0, 4], &[])]);
    block("VS_VERSION_INFO", false, &fixed, &[strings, vars])
}
