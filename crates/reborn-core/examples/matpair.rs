//! matpair <lib.mat> <material block id> <saved.br3> <object name> <outdir>: writes the library's
//! material record and its first texture (lib_mat.bin, lib_tex.bin) and the saved object's
//! material and its first texture (sav_mat.bin, sav_tex.bin), to compare byte orders field by field.
use reborn_core::br3write::Writer;

fn texs(w: &Writer, m: &[u8]) -> Vec<Vec<u8>> {
    let inst = w.instances();
    let mut out = Vec::new();
    for k in (0..m.len().saturating_sub(7)).step_by(4) {
        let tag = &m[k..k + 4];
        if tag == b"xtrb" || tag == b"brtx" {
            let le = tag == b"xtrb";
            let b: [u8; 4] = m[k + 4..k + 8].try_into().unwrap();
            let p = if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) };
            if let Some(t) = inst.get("C3dTexture").and_then(|v| v.iter().find(|i| i.ptr == p)) {
                out.push(w.block(t.ib).to_vec());
            }
        }
    }
    out
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let lib = Writer::new(std::fs::read(&a[1]).unwrap()).unwrap();
    let id: u32 = a[2].parse().unwrap();
    let sav = Writer::new(std::fs::read(&a[3]).unwrap()).unwrap();
    let out = std::path::Path::new(&a[5]);
    let lm = lib.block(id).to_vec();
    std::fs::write(out.join("lib_mat.bin"), &lm).unwrap();
    for (k, t) in texs(&lib, &lm).iter().enumerate() {
        std::fs::write(out.join(format!("lib_tex{k}.bin")), t).unwrap();
    }
    let si = sav.instances();
    let names = |c: &str| si.get(c).cloned().unwrap_or_default();
    for c in ["C3dPlane", "C3dSphere", "C3dTriMeshType2"] {
        for i in names(c) {
            let rec = sav.block(i.ib).to_vec();
            let entry = &sav.block(i.list)[i.at..i.at + 60];
            let name: String = entry.iter().skip(8).take_while(|b| **b != 0).map(|b| *b as char).collect();
            if !name.contains(&a[4]) && !String::from_utf8_lossy(entry).contains(&a[4]) {
                continue;
            }
            let le = reborn_core::br3::record_endian(&rec).unwrap_or(false);
            let b: [u8; 4] = rec[0x118..0x11c].try_into().unwrap();
            let p = if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) };
            if let Some(mi) = si.get("C3dBaseMaterial").and_then(|v| v.iter().find(|x| x.ptr == p)) {
                let m = sav.block(mi.ib).to_vec();
                std::fs::write(out.join("sav_mat.bin"), &m).unwrap();
                for (k, t) in texs(&sav, &m).iter().enumerate() {
                    std::fs::write(out.join(format!("sav_tex{k}.bin")), t).unwrap();
                }
                println!("found {c} material {} bytes", m.len());
            }
        }
    }
}
