//! reborn-render: render a built-in demo scene or an original Bryce 3D .br3 scene to PNG.
//! Usage:
//!   reborn-render classic|checker [out.png] [width] [height] [aa]
//!   reborn-render scene.br3 [out.png] [width] [height] [aa]
//!   reborn-render --info scene.br3

use reborn_core::br3;
use reborn_core::presets;
use reborn_core::render::RenderSettings;
use std::fs::File;
use std::io::BufWriter;
use std::time::Instant;

fn main() {
    let mut args: Vec<String> = std::env::args().collect();
    if let Some(i) = args.iter().position(|a| a == "--info") {
        // Accept `--info` anywhere: `reborn-render scene.br3 --info` too.
        let flag = args.remove(i);
        args.insert(1, flag);
    }
    if args.get(1).map(String::as_str) == Some("--info") {
        let path = args.get(2).expect("usage: reborn-render --info scene.br3");
        let comp = br3::Composite::parse(std::fs::read(path).expect("read file")).expect("parse");
        for o in comp.objects() {
            println!("{:18} {:32} {:>8} bytes", o.class, o.name, o.data.len());
        }
        return;
    }
    let which = args.get(1).map(String::as_str).unwrap_or("classic");
    let stem = std::path::Path::new(which).file_stem().unwrap().to_string_lossy().to_string();
    let out = args.get(2).cloned().unwrap_or_else(|| format!("{stem}.png"));
    let is_br3 = which.to_lowercase().ends_with(".br3");
    let width: usize = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(if is_br3 { 640 } else { 1024 });
    let mut height: usize = args.get(4).and_then(|s| s.parse().ok()).unwrap_or(if is_br3 { 480 } else { 576 });
    // Render at the document's own proportions (Document Setup), keeping the requested width.
    if is_br3 && !reborn_core::envflag::flag("REBORN_KEEPSIZE") {
        if let Some((dw, dh)) = std::fs::read(which).ok().and_then(|b| br3::Composite::parse(b).ok()).and_then(|c| c.doc_size()) {
            // Truncated: real's Render to Disk of dockworld4 (document 400 x 183) at 640 wide is 292
            // rows (workdata/refs/dockworld4.png), not 292.8 rounded; at 292 ours matches it to 0
            // pixels. REBORN_DOCSIZE_ROUND: rounded, as before.
            let half = if reborn_core::envflag::flag("REBORN_DOCSIZE_ROUND") { dw as u64 / 2 } else { 0 };
            height = ((width as u64 * dh as u64 + half) / dw as u64).max(1) as usize;
        }
    }
    let aa: usize = args.get(5).and_then(|s| s.parse().ok()).unwrap_or(2);

    let t = Instant::now();
    let scene = if is_br3 {
        let at = std::env::var("REBORN_ATTIME").ok().and_then(|v| v.parse::<f64>().ok());
        let imp = br3::import_at(std::fs::read(which).expect("read .br3"), at).unwrap_or_else(|e| {
            eprintln!("{which}: {e}");
            std::process::exit(1)
        });
        for n in &imp.notes {
            eprintln!("  {n}");
        }
        // Paths render as their ribbons, as in real Bryce (`wire::path_render_objects`).
        // A document opened on its last frame renders at its saved time (Scene::for_render).
        let mut sc = imp.scene.for_render().into_owned();
        sc.objects.extend(reborn_core::wire::path_render_objects(&imp.path_lines));
        sc
    } else {
        match which {
            "checker" => presets::checker(),
            _ => presets::classic(),
        }
    };
    eprintln!("scene built in {:.2?}", t.elapsed());

    let t = Instant::now();
    let pixels = scene.render(&RenderSettings { width, height, aa, max_depth: reborn_core::render::bryce_max_depth() });
    eprintln!("rendered {width}x{height} aa={aa} in {:.2?}", t.elapsed());

    let file = File::create(&out).expect("create output");
    let mut enc = png::Encoder::new(BufWriter::new(file), width as u32, height as u32);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(&pixels).unwrap();
    eprintln!("wrote {out}");
}
