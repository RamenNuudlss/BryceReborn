//! pathdump <file.br3>: every object in file order; for C3dPath records the node positions, for
//! Obj_ePathT / Obj_ePosition tracks the key count and their doubles from offset 192.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let c = reborn_core::br3::Composite::parse(std::fs::read(&a[1]).unwrap()).unwrap();
    for o in c.objects() {
        let d = &o.data;
        // Byte order: PC records are little-endian; guess from the key count's plausibility.
        let be = |k: usize| u32::from_be_bytes([d[k], d[k + 1], d[k + 2], d[k + 3]]);
        let le = |k: usize| u32::from_le_bytes([d[k], d[k + 1], d[k + 2], d[k + 3]]);
        let f = |k: usize, l: bool| {
            let b: [u8; 8] = d[k..k + 8].try_into().unwrap();
            if l { f64::from_le_bytes(b) } else { f64::from_be_bytes(b) }
        };
        println!("{:18} {:24} ptr {:08x} len {}", o.class, o.name, o.ptr, d.len());
        if o.class == "C3dPath" && d.len() > 0x2bc {
            let l = le(0x288) < 1000;
            let n = if l { le(0x288) } else { be(0x288) } as usize;
            for k in 0..n {
                let b = 0x2bc + 0x64 * k;
                if b + 24 <= d.len() {
                    println!("    node {k}: {:.5} {:.5} {:.5}", f(b, l), f(b + 8, l), f(b + 16, l));
                }
            }
            println!("    placement t2 {:.5} {:.5} {:.5}", f(0x1c4, l), f(0x1cc, l), f(0x1d4, l));
        }
        if (o.class == "Obj_ePathT" || o.class == "Obj_ePosition" || o.class.starts_with("Sky_eWind")) && d.len() > 200 {
            let l = le(8) < 1000;
            let n = if l { le(8) } else { be(8) };
            let vals: Vec<String> = (192..d.len().saturating_sub(7)).step_by(8).take(40).map(|k| format!("{:.4}", f(k, l))).collect();
            println!("    keys {n}: {}", vals.join(" "));
            if o.class == "Obj_ePathT" {
                for row in d[156..].chunks(16).enumerate() {
                    let w: Vec<String> = row.1.chunks(4).map(|c| c.iter().map(|b| format!("{b:02x}")).collect()).collect();
                    println!("    +{:3} {}", 156 + 16 * row.0, w.join(" "));
                }
            }
        }
    }
}
