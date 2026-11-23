//! hoodoo-render: render a built-in scene to PNG.
//! Usage: hoodoo-render [classic|checker] [out.png] [width] [height] [aa]

use hoodoo_core::presets;
use hoodoo_core::render::RenderSettings;
use std::fs::File;
use std::io::BufWriter;
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let which = args.get(1).map(String::as_str).unwrap_or("classic");
    let out = args.get(2).cloned().unwrap_or_else(|| format!("{which}.png"));
    let width: usize = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(1024);
    let height: usize = args.get(4).and_then(|s| s.parse().ok()).unwrap_or(576);
    let aa: usize = args.get(5).and_then(|s| s.parse().ok()).unwrap_or(2);

    let t = Instant::now();
    let scene = match which {
        "checker" => presets::checker(),
        _ => presets::classic(),
    };
    eprintln!("scene built in {:.2?}", t.elapsed());

    let t = Instant::now();
    let pixels = scene.render(&RenderSettings { width, height, aa, max_depth: 5 });
    eprintln!("rendered {width}x{height} aa={aa} in {:.2?}", t.elapsed());

    let file = File::create(&out).expect("create output");
    let mut enc = png::Encoder::new(BufWriter::new(file), width as u32, height as u32);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(&pixels).unwrap();
    eprintln!("wrote {out}");
}
