//! reborn-ui-dump <Data/file.dat> [out.png [image name]]
//! Lists a Bryce interface resource file's elements and composes its palette from the user's
//! own install (for checking the UI decoder; nothing is redistributed).
use reborn_core::ui::UiFile;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 {
        eprintln!("usage: reborn-ui-dump <file.dat> [out.png]");
        std::process::exit(2);
    }
    if args[1].ends_with("menus.dat") {
        for m in reborn_core::ui::load_menus(std::path::Path::new(&args[1])).unwrap_or_default() {
            println!("{} {}: {:?}", m.id, m.title, m.items.iter().map(|i| format!("{} [{}]", i.name, i.command)).collect::<Vec<_>>());
        }
        return;
    }
    let ui = match UiFile::load(std::path::Path::new(&args[1])) {
        Ok(u) => u,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    };
    println!("{} elements, {} images", ui.elements.len(), ui.images.len());
    for e in &ui.elements {
        let r = e.rect;
        println!("{:5} {:40} ({:4},{:4})-({:4},{:4}) flags {:#x} kind {:#x} states {:?}", e.id, e.name, r.left, r.top, r.right, r.bottom, e.flags, e.kind, e.states);
    }
    // "--all <dir>": export every image of the file as <dir>/<name>.png and list their sizes.
    if args.get(2).map(String::as_str) == Some("--all") {
        let dir = std::path::PathBuf::from(args.get(3).expect("--all <dir>"));
        std::fs::create_dir_all(&dir).expect("mkdir");
        let mut names: Vec<&String> = ui.images.keys().collect();
        names.sort();
        for n in names {
            let i = &ui.images[n];
            println!("image {:40} {}x{}", n, i.w, i.h);
            let safe: String = n.chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' || c == '&' { c } else { '_' }).collect();
            let f = std::fs::File::create(dir.join(format!("{safe}.png"))).expect("create");
            let mut enc = png::Encoder::new(std::io::BufWriter::new(f), i.w as u32, i.h as u32);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            let mut wr = enc.write_header().expect("png");
            let data: Vec<u8> = i.px.iter().flat_map(|p| *p).collect();
            wr.write_image_data(&data).expect("png");
        }
        return;
    }
    // Third argument: export one named image instead of the composed palette.
    let img = match args.get(3) {
        Some(n) => ui.images.get(n).map(|i| reborn_core::picture::Image { w: i.w, h: i.h, px: i.px.clone() }),
        None => ui.compose(),
    };
    if let (Some(out), Some(img)) = (args.get(2), img) {
        let f = std::fs::File::create(out).expect("create");
        let mut enc = png::Encoder::new(std::io::BufWriter::new(f), img.w as u32, img.h as u32);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut wr = enc.write_header().expect("png");
        let data: Vec<u8> = img.px.iter().flat_map(|p| *p).collect();
        wr.write_image_data(&data).expect("png");
        println!("wrote {out} ({}x{})", img.w, img.h);
    }
}
