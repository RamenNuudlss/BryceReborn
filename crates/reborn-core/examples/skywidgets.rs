//! skywidgets [<scene.br3> <capture.png> <palette x> <palette y> <out prefix or ->]...
//! Renders the Sky & Fog palette's "cloud freq & amp" graph (element rect left 326, top 28,
//! 76 x 43) and "sun light control" ball (left 413, top 11, 60 x 60) for each scene and reports
//! the per-pixel difference against a real-Bryce capture whose sky palette origin is at the given
//! screen position: mean absolute difference per channel and % of pixels off by more than 16 levels
//! in any channel (over the pixels the widget draws). With no arguments it runs the two reference
//! captures (oldcanyon in %TEMP%/ui/real/s1.png, earth in workdata/ui/st-tab-sky.png).
//! Set REBORN_BRYCE to the Bryce 3D folder (the cloud texture needs the noise tables).
use reborn_core::skywidgets;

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

/// (mean abs diff, % pixels > 16, compared pixel count)
fn compare(cap: &(usize, usize, Vec<[u8; 3]>), ox: usize, oy: usize, px: &[[u8; 4]], w: usize, h: usize) -> (f64, f64, usize) {
    let (cw, _, cpx) = cap;
    let (mut sum, mut big, mut n) = (0.0, 0usize, 0usize);
    for y in 0..h {
        for x in 0..w {
            let p = px[y * w + x];
            if p[3] == 0 {
                continue;
            }
            let c = cpx[(oy + y) * cw + ox + x];
            let d: Vec<i32> = (0..3).map(|k| (p[k] as i32 - c[k] as i32).abs()).collect();
            sum += d.iter().sum::<i32>() as f64 / 3.0;
            big += (d.iter().max().unwrap() > &16) as usize;
            n += 1;
        }
    }
    (sum / n.max(1) as f64, 100.0 * big as f64 / n.max(1) as f64, n)
}

fn run(scene: &str, cap: &str, px0: usize, py0: usize, out: Option<&str>) {
    let imp = match reborn_core::br3::import(std::fs::read(scene).expect("scene")) {
        Ok(i) => i,
        Err(e) => return eprintln!("{scene}: {e}"),
    };
    let Some(inp) = imp.sky_widgets.as_ref() else { return eprintln!("{scene}: no sky widget inputs (REBORN_NOSKYWIDGETS set or no sky record)") };
    let Some(capture) = load_png(cap) else { return eprintln!("{cap}: cannot read") };
    let (h188, freq, amp) = skywidgets::cloud_ints(inp.level, inp.amp, inp.freq);
    println!("{scene}: level {} amp {} freq {} -> ints {h188} / {freq} / {amp}; cloud texture {}; sun {:?} colour {:?}",
        inp.level, inp.amp, inp.freq, if inp.cloud_tex.is_some() && inp.perm.is_some() { "found" } else { "MISSING" }, inp.sun_vector, inp.sun_color);
    let widgets: [(&str, usize, usize, usize, usize, Vec<[u8; 4]>); 2] = [
        ("cloud freq & amp", 326, 28, 76, 43, skywidgets::cloud_graph(inp, 76, 43)),
        ("sun light control", 413, 11, 60, 60, skywidgets::sun_ball(inp.sun_vector, inp.sun_color, 60, 60)),
    ];
    for (name, l, t, w, h, px) in &widgets {
        let (mean, pct, n) = compare(&capture, px0 + l, py0 + t, px, *w, *h);
        println!("  {name:18} {w}x{h}: {n} px compared, mean abs diff {mean:.3}, {pct:.2}% > 16 levels");
        if let Some(o) = out {
            // left: ours over the capture; right: the capture
            let mut img = vec![[0u8; 3]; (2 * w + 2) * h];
            for y in 0..*h {
                for x in 0..*w {
                    let c = capture.2[(py0 + t + y) * capture.0 + px0 + l + x];
                    let p = px[y * w + x];
                    img[y * (2 * w + 2) + x] = if p[3] == 0 { c } else { [p[0], p[1], p[2]] };
                    img[y * (2 * w + 2) + w + 2 + x] = c;
                }
            }
            save_png(&format!("{o}-{}.png", name.split(' ').next().unwrap()), 2 * w + 2, *h, &img);
        }
    }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a.is_empty() {
        let tmp = std::env::var("TEMP").unwrap_or_default();
        run("workdata/scenes/oldcanyon.br3", &format!("{tmp}/ui/real/s1.png"), 460, 292, None);
        run("workdata/scenes/earth.br3", "workdata/ui/st-tab-sky.png", 332, 164, None);
        return;
    }
    for c in a.chunks(5) {
        if c.len() < 5 {
            eprintln!("usage: skywidgets [<scene.br3> <capture.png> <palette x> <palette y> <out prefix | ->]...");
            return;
        }
        let out = c.get(4).map(|s| s.as_str()).filter(|s| *s != "-");
        run(&c[0], &c[1], c[2].parse().unwrap(), c[3].parse().unwrap(), out);
    }
}
