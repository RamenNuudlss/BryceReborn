//! labthumbs [<scene.br3> <texture name> <capture.png> <x0> <y0> [out prefix]]
//! Renders a texture's three Materials Lab tray thumbnails (reborn_core::labthumbs) and compares
//! them with a real-Bryce capture whose first thumbnail's top-left pixel is at (x0, y0); the other
//! two sit 48 and 97 pixels to the right (tray x 17 / 65 / 114). Prints the mean absolute
//! difference per channel and the % of pixels off by more than 16 in any channel, per thumbnail.
//! With no arguments: oldcanyon's "WAVE60" against %TEMP%/ui/real/ocmat/s2.png at (795, 337).
//! Every record with that name is reported (each object's material holds its own copy); the first
//! is the one the importer's by-name lookup takes.
//! With an out prefix, writes <prefix>{0,1,2}.png (ours) and <prefix>cap{0,1,2}.png (capture).
use reborn_core::labthumbs::{tray_thumbnails, SIZE};

fn load_png(path: &str) -> Option<(usize, usize, Vec<[u8; 3]>)> {
    let mut dec = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(path).ok()?));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut rd = dec.read_info().ok()?;
    let mut buf = vec![0; rd.output_buffer_size()?];
    let info = rd.next_frame(&mut buf).ok()?;
    let (w, h) = (info.width as usize, info.height as usize);
    let ch = info.color_type.samples();
    let mut px = Vec::with_capacity(w * h);
    for y in 0..h {
        for x in 0..w {
            let o = y * info.line_size + x * ch;
            px.push(if ch >= 3 { [buf[o], buf[o + 1], buf[o + 2]] } else { [buf[o]; 3] });
        }
    }
    Some((w, h, px))
}

fn save_png(path: &str, w: usize, h: usize, rgb: &[[u8; 3]]) {
    let f = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
    let mut e = png::Encoder::new(f, w as u32, h as u32);
    e.set_color(png::ColorType::Rgb);
    let mut wr = e.write_header().unwrap();
    wr.write_image_data(&rgb.concat()).unwrap();
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let tmp = std::env::var("TEMP").unwrap_or_default();
    let def_cap = format!("{tmp}/ui/real/ocmat/s2.png");
    let (scene, name, cap_path, x0, y0) = if a.len() >= 6 {
        (a[1].clone(), a[2].clone(), a[3].clone(), a[4].parse().unwrap(), a[5].parse().unwrap())
    } else {
        ("workdata/scenes/oldcanyon.br3".to_string(), "WAVE60".to_string(), def_cap, 795usize, 337usize)
    };
    let out = a.get(6).cloned().or_else(|| std::env::var("LABTHUMBS_OUT").ok());
    let c = reborn_core::br3::Composite::parse(std::fs::read(&scene).expect("scene")).expect("parse scene");
    let perm = reborn_core::bnoise::Perm::locate().expect("Bryce noise tables (set REBORN_BRYCE)");
    let cap = load_png(&cap_path).expect("capture");
    let xs = [x0, x0 + 48, x0 + 97];
    let mut found = false;
    for o in c.objects().into_iter().filter(|o| o.class == "C3dTexture" && o.name == name) {
        let le = o.data[0] == 1;
        let Some(mut t) = reborn_core::btexture::Texture::parse(&o.data, le) else { continue };
        t.name = o.name.clone();
        found = true;
        let th = tray_thumbnails(&t, &perm);
        println!("texture {:?} (record {:#x}):", t.name, o.ptr);
        for k in 0..3 {
            let (mut sum, mut big, mut same) = (0.0f64, 0usize, 0usize);
            let mut capk = Vec::with_capacity(SIZE * SIZE);
            for y in 0..SIZE {
                for x in 0..SIZE {
                    let cp = cap.2[(y0 + y) * cap.0 + xs[k] + x];
                    let ours = th[k][y * SIZE + x];
                    let d: Vec<i32> = (0..3).map(|i| (cp[i] as i32 - ours[i] as i32).abs()).collect();
                    sum += d.iter().sum::<i32>() as f64 / 3.0;
                    if d.iter().any(|&v| v > 16) {
                        big += 1;
                    }
                    if d.iter().all(|&v| v == 0) {
                        same += 1;
                    }
                    capk.push(cp);
                }
            }
            let n = (SIZE * SIZE) as f64;
            println!(
                "  thumb {k} ({}): mean abs diff {:.2}, {:.1} % pixels off by > 16, {:.1} % identical",
                ["colour", "value", "bump"][k],
                sum / n,
                100.0 * big as f64 / n,
                100.0 * same as f64 / n
            );
            if let Some(p) = &out {
                let rgb: Vec<[u8; 3]> = th[k].iter().map(|c| [c[0], c[1], c[2]]).collect();
                save_png(&format!("{p}{k}.png"), SIZE, SIZE, &rgb);
                save_png(&format!("{p}cap{k}.png"), SIZE, SIZE, &capk);
            }
        }
    }
    if !found {
        eprintln!("no C3dTexture named {name:?} in {scene}");
    }
}
