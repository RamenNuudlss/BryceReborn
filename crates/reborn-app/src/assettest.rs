//! REBORN_ASSET_TEST=<out dir>: load every asset through the app's own loaders and render it
//! small, headless, then exit. Covers the scenes in REBORN_SCENES (or <bryce>/../scenes), every
//! object and material preset category (objmatpresets.dat's lists), the Sky & Fog presets and
//! every texture of the Presets/*.brt files. Each item is caught on its own (a panic is a
//! failure, not the end of the run). Writes report.txt (one line per item: OK / WARN / FAIL with
//! the reason) and a picture per item (PPM) in the out dir.
use crate::{objlib, skylib};
use reborn_core::glam::{Mat3, Vec3};
use reborn_core::render::RenderSettings;
use reborn_core::scene::{Camera, Object, Scene, Shape, Xform};

const W: usize = 128;
const H: usize = 96;

fn render(sc: &Scene) -> Vec<u8> {
    sc.render(&RenderSettings { width: W, height: H, aa: 1, max_depth: 2 })
}

fn write_ppm(path: &std::path::Path, rgb: &[u8]) {
    let mut out = format!("P6\n{W} {H}\n255\n").into_bytes();
    out.extend_from_slice(rgb);
    let _ = std::fs::write(path, out);
}

/// Share of pixels differing by more than 8 levels.
fn changed(a: &[u8], b: &[u8]) -> f64 {
    let n = a.chunks_exact(3).zip(b.chunks_exact(3)).filter(|(p, q)| p.iter().zip(q.iter()).any(|(x, y)| x.abs_diff(*y) > 8)).count();
    n as f64 / (W * H) as f64
}

/// Is the picture one flat colour (nothing drawn)?
fn flat(a: &[u8]) -> bool {
    let f = &a[..3];
    a.chunks_exact(3).all(|p| p.iter().zip(f.iter()).all(|(x, y)| x.abs_diff(*y) <= 2))
}

fn safe_name(s: &str) -> String {
    s.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect()
}

/// The camera looking at a box from above and to the side, filling about half the picture.
fn frame(lo: Vec3, hi: Vec3) -> Camera {
    let c = (lo + hi) * 0.5;
    let r = ((hi - lo).length() * 0.5).max(0.05);
    let dir = Vec3::new(1.0, 0.7, -1.0).normalize();
    Camera::look(c + dir * r * 3.0, c, 40.0)
}

struct Report {
    lines: Vec<String>,
    counts: [usize; 3],
}

impl Report {
    fn put(&mut self, kind: &str, name: &str, res: std::thread::Result<Result<String, String>>, warn_if: impl Fn(&str) -> bool) {
        let (tag, msg) = match res {
            Ok(Ok(m)) if warn_if(&m) => ("WARN", m),
            Ok(Ok(m)) => ("OK", m),
            Ok(Err(e)) => ("FAIL", e),
            Err(p) => ("FAIL", format!("panic: {}", p.downcast_ref::<String>().cloned().or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default())),
        };
        self.counts[match tag { "OK" => 0, "WARN" => 1, _ => 2 }] += 1;
        let l = format!("{tag:4} {kind:8} {name}: {msg}");
        eprintln!("{l}");
        self.lines.push(l);
    }
}

pub fn run(bryce: &std::path::Path, out: &std::path::Path) {
    let _ = std::fs::create_dir_all(out);
    std::panic::set_hook(Box::new(|_| {}));
    let mut rep = Report { lines: Vec::new(), counts: [0; 3] };
    let t0 = std::time::Instant::now();
    let warn = |m: &str| m.starts_with("WARN");
    let catch = |f: &mut dyn FnMut() -> Result<String, String>| std::panic::catch_unwind(std::panic::AssertUnwindSafe(f));

    // Scenes.
    let scenes = std::env::var("REBORN_SCENES").map(std::path::PathBuf::from).unwrap_or_else(|_| bryce.join("..").join("scenes"));
    let mut files: Vec<_> = std::fs::read_dir(&scenes).map(|d| d.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("br3"))).collect()).unwrap_or_default();
    files.sort();
    for f in &files {
        let name = f.file_name().unwrap().to_string_lossy().into_owned();
        let r = catch(&mut || {
            let t = std::time::Instant::now();
            let bytes = std::fs::read(f).map_err(|e| format!("read: {e}"))?;
            let imp = reborn_core::br3::import(bytes).map_err(|e| format!("import: {e}"))?;
            let n = imp.scene.objects.len();
            let rgb = render(&imp.scene);
            write_ppm(&out.join(format!("scene_{}.ppm", safe_name(&name))), &rgb);
            let s = format!("{n} objects, {} lights, {:.1}s", imp.scene.lights.len(), t.elapsed().as_secs_f32());
            Ok(if flat(&rgb) { format!("WARN flat picture; {s}") } else { s })
        });
        rep.put("scene", &name, r, warn);
    }

    // Object and material presets.
    for kind in [objlib::Kind::Objects, objlib::Kind::Materials, objlib::Kind::Textures] {
        let Some(mut lib) = objlib::ObjLib::load(bryce, kind) else {
            rep.put("library", if kind == objlib::Kind::Objects { "objects" } else { "materials" }, Ok(Err("objmatpresets.dat not read".into())), warn);
            continue;
        };
        // The material test ball and its look with the lab's default material.
        let mut ball = reborn_core::presets::classic();
        ball.objects.clear();
        ball.objects.push(Object { csg: None, name: "ball".into(), shape: Shape::Sphere { center: Vec3::ZERO, radius: 1.0 }, material: crate::matlab::MatLab::lab_default(), xform: Xform::from_world(Mat3::IDENTITY, Vec3::new(0.0, 1.0, 0.0)), light_box: false, unrendered: false, wire: None });
        ball.camera = frame(Vec3::new(-1.0, 0.0, -1.0), Vec3::new(1.0, 2.0, 1.0));
        let ball_ref = render(&ball);
        for cat in 0..lib.files.len() {
            lib.set_category(cat);
            let file = lib.files[cat].clone();
            if lib.presets.is_empty() {
                let exists = bryce.join("Presets").join(&file).is_file();
                rep.put("category", &file, Ok(Ok(if exists { "WARN no presets read from an existing file".into() } else { "no file (empty category)".into() })), warn);
                continue;
            }
            for (k, p) in lib.presets.iter().enumerate() {
                let label = format!("{file} #{k} {:?}", p.name);
                let pic = out.join(format!("{}_{k}.ppm", safe_name(&file)));
                let r = catch(&mut || match kind {
                    objlib::Kind::Objects => {
                        let (imp, bytes) = objlib::preset_scene(bryce, &file, p).ok_or("preset_scene: could not be read")?;
                        // Every record it is made of is there to be copied into a scene.
                        let w = reborn_core::br3write::Writer::new(bytes).ok_or("its file could not be written")?;
                        let own: Vec<u32> = w.instances().iter().filter(|(c, _)| c.starts_with("C3d") && !c.contains("List")).flat_map(|(_, v)| v.iter().map(|i| i.ib)).collect();
                        if let Some(s) = imp.sources.iter().flatten().find(|s| !own.contains(&s.block)) {
                            return Err(format!("record {} is not in the file", s.block));
                        }
                        let roots = reborn_core::br3write::blocks_in_order(&w);
                        if let Some(s) = imp.sources.iter().flatten().find(|s| !roots.contains(&s.block)) {
                            return Err(format!("record {} is on none of the file's lists", s.block));
                        }
                        // Exported by itself and read again it is the same.
                        let whole = std::fs::read(&p.path).map_err(|_| "its file could not be read")?;
                        let alone = reborn_core::presetfile::extract_objects(&whole, &[p.ids]).ok_or("it could not be exported")?;
                        let back = reborn_core::br3::import(alone).map_err(|e| format!("its export could not be read: {e:?}"))?;
                        let sum = |i: &reborn_core::br3::Import| {
                            let mut v: Vec<String> = i.scene.objects.iter().map(|o| format!("{} {:.4?} {:.3?} {:.3}", o.name, o.xform.map(|x| x.to_local), o.material.color_at(Vec3::splat(0.3), Vec3::Y), o.material.diffuse)).collect();
                            v.extend(i.scene.lights.iter().map(|l| format!("{} {:.4} {}", l.name, l.position, l.intensity)));
                            v.sort();
                            v
                        };
                        let (a, b) = (sum(&imp), sum(&back));
                        if let Some(x) = a.iter().find(|x| !b.contains(x)).or(b.iter().find(|x| !a.contains(x))) {
                            return Err(format!("its export differs ({} and {}): {x}", a.len(), b.len()));
                        }
                        let objs = imp.scene.objects.len();
                        // A path preset (Paths.obp) holds a C3dPath alone: its line is what it adds.
                        if objs == 0 {
                            let paths = &imp.path_lines;
                            if paths.is_empty() {
                                return Err("no objects".into());
                            }
                            let pts: usize = paths.iter().map(|l| l.points.len()).sum();
                            let finite = paths.iter().flat_map(|l| l.points.iter()).all(|p| p.is_finite());
                            let nodes: usize = paths.iter().map(|l| l.nodes).sum();
                            return Ok(if finite && pts >= 2 {
                                format!("{} path(s), {nodes} nodes, {pts} line points (paths are drawn only: not selectable or saved yet)", paths.len())
                            } else {
                                format!("WARN path points not finite or too few ({pts})")
                            });
                        }
                        let boxes: Vec<(Vec3, Vec3)> = imp.scene.objects.iter().filter_map(|o| o.world_box_padded()).collect();
                        let (lo, hi) = boxes.iter().fold((Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)), |(a, b), (l, h)| (a.min(*l), b.max(*h)));
                        let mut sc = reborn_core::presets::classic();
                        sc.objects.clear();
                        sc.camera = if boxes.is_empty() { sc.camera } else { frame(lo, hi) };
                        let empty = render(&sc);
                        sc.objects = imp.scene.objects.clone();
                        sc.lights.extend(imp.scene.lights.iter().cloned());
                        let rgb = render(&sc);
                        write_ppm(&pic, &rgb);
                        let ch = changed(&rgb, &empty);
                        let s = format!("{objs} objects, {:.0}% of picture", ch * 100.0);
                        Ok(if ch < 0.005 { format!("WARN nothing visible; {s}") } else { s })
                    }
                    objlib::Kind::Textures => {
                        let t = objlib::preset_texture(&file, p).ok_or("preset_texture: no texture read")?;
                        let i = objlib::texture_preview(&t).ok_or("no noise table")?;
                        let off = i.px.iter().zip(&p.preview.px).filter(|(a, b)| (0..3).any(|c| a[c].abs_diff(b[c]) > 16)).count();
                        write_ppm(&pic, &i.px.iter().flat_map(|p| [p[0], p[1], p[2]]).collect::<Vec<u8>>());
                        Ok(format!("{off} of 9216 differ from its stored picture"))
                    }
                    objlib::Kind::Materials => {
                        let m = objlib::preset_material(bryce, &file, p).ok_or("preset_material: no material read")?;
                        let mut sc = ball.clone();
                        sc.objects[0].material = m;
                        let rgb = render(&sc);
                        write_ppm(&pic, &rgb);
                        let ch = changed(&rgb, &ball_ref);
                        let s = format!("{:.0}% differs from the default", ch * 100.0);
                        Ok(if ch < 0.005 { format!("WARN looks like the default material; {s}") } else { s })
                    }
                });
                rep.put(match kind { objlib::Kind::Objects => "object", objlib::Kind::Materials => "material", _ => "texture preset" }, &label, r, warn);
            }
        }
    }

    // Sky presets.
    match skylib::SkyLib::load(bryce) {
        None => rep.put("library", "skies", Ok(Err(format!("{} not read", skylib::FILE))), warn),
        Some(lib) => {
            // A new document, made as File > New makes it (main.rs new_document).
            let lib3 = reborn_core::br3write::library(bryce);
            let doc = lib3.iter().find(|l| l.has_class("C3dRootObjList") && l.has_class("C3dBaseSky")).and_then(reborn_core::br3write::default_document).map(|w| w.serialize());
            // REBORN_ASSET_SKYBASE=<scene>: apply the presets to that scene instead.
            let doc = std::env::var("REBORN_ASSET_SKYBASE").ok().and_then(|p| std::fs::read(p).ok()).or(doc);
            let base = doc.clone().and_then(|b| reborn_core::br3::import(b).ok()).map(|i| i.scene).unwrap_or_else(reborn_core::presets::classic);
            let base_pic = skylib::sky_preview_sized(&base, W, H);
            for (k, p) in lib.presets.iter().enumerate() {
                let r = catch(&mut || {
                    let bytes = doc.clone().ok_or("no new document could be made")?;
                    let (sky, kept) = skylib::apply_bytes(bytes, p).ok_or("skylib::apply: not applied")?;
                    // REBORN_ASSET_SKYDUMP: each document as Save would write it, sky_<k>.br3 (measuring tool).
                    if std::env::var_os("REBORN_ASSET_SKYDUMP").is_some() {
                        let _ = std::fs::write(out.join(format!("sky_{k}.br3")), &kept);
                    }
                    // The document as Save writes it, opened again: its sky against the applied one.
                    let reopened = reborn_core::br3::import(kept).map_err(|e| format!("saved document unreadable: {e}"))?.scene;
                    let mut sc2 = base.clone();
                    sc2.sky = reopened.sky;
                    let mut sc = base.clone();
                    sc.sky = sky;
                    let im = skylib::sky_preview_sized(&sc, W, H);
                    let rgb: Vec<u8> = im.px.iter().flat_map(|q| [q[0], q[1], q[2]]).collect();
                    write_ppm(&out.join(format!("sky_{k}.ppm")), &rgb);
                    let base_rgb: Vec<u8> = base_pic.px.iter().flat_map(|q| [q[0], q[1], q[2]]).collect();
                    let ch = changed(&rgb, &base_rgb);
                    // Against the preview Bryce saved with the preset (130 x 86): mean difference
                    // per channel, in levels.
                    let pv = &p.preview;
                    let ours = skylib::sky_preview_sized(&sc, pv.w, pv.h);
                    let err = ours.px.iter().zip(pv.px.iter()).map(|(a, b)| (0..3).map(|i| a[i].abs_diff(b[i]) as f64).sum::<f64>()).sum::<f64>() / (pv.w * pv.h * 3).max(1) as f64;
                    let mut both: Vec<u8> = Vec::new();
                    for y in 0..pv.h {
                        for x in 0..pv.w {
                            both.extend_from_slice(&pv.px[y * pv.w + x][..3]);
                        }
                        for x in 0..pv.w {
                            both.extend_from_slice(&ours.px[y * pv.w + x][..3]);
                        }
                    }
                    let mut out_b = format!("P6\n{} {}\n255\n", pv.w * 2, pv.h).into_bytes();
                    out_b.extend_from_slice(&both);
                    let _ = std::fs::write(out.join(format!("skycmp_{k}.ppm")), out_b);
                    let again = skylib::sky_preview_sized(&sc2, pv.w, pv.h);
                    let err2 = ours.px.iter().zip(again.px.iter()).map(|(a, b)| (0..3).map(|i| a[i].abs_diff(b[i]) as f64).sum::<f64>()).sum::<f64>() / (pv.w * pv.h * 3).max(1) as f64;
                    let s = format!("{:.0}% differs from the default sky; {err:.1} levels from Bryce's own preview; reopened after save {err2:.1} levels from applied", ch * 100.0);
                    if err2 > 2.0 {
                        return Ok(format!("WARN sky changes on reopen; {s}"));
                    }
                    if err > 25.0 {
                        return Ok(format!("WARN far from Bryce's preview; {s}"));
                    }
                    Ok(if flat(&rgb) { format!("WARN flat picture; {s}") } else { s })
                });
                rep.put("sky", &format!("#{k} {:?}", p.name), r, warn);
            }
        }
    }

    // Textures.
    let perm = reborn_core::bnoise::Perm::locate();
    let mut brts: Vec<_> = std::fs::read_dir(bryce.join("Presets")).map(|d| d.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("brt"))).collect()).unwrap_or_default();
    brts.sort();
    for f in &brts {
        let file = f.file_name().unwrap().to_string_lossy().into_owned();
        let Ok(c) = std::fs::read(f).map_err(|e| e.to_string()).and_then(|b| reborn_core::br3::Composite::parse(b).map_err(|e| e.to_string())) else {
            rep.put("textures", &file, Ok(Ok("WARN file not parsed (empty as shipped)".into())), warn);
            continue;
        };
        for o in c.objects().iter().filter(|o| o.class == "C3dTexture" && o.data.len() >= 4) {
            let r = catch(&mut || {
                let t = reborn_core::btexture::Texture::parse(&o.data, o.data[0] == 1).ok_or("Texture::parse failed")?;
                let pm = perm.as_ref().ok_or("noise table not found")?;
                let g = reborn_core::btexture::Globals::default();
                let mut rgb = Vec::with_capacity(W * H * 3);
                for y in 0..H {
                    for x in 0..W {
                        let (_, c) = t.eval(pm, [x as f64 / 32.0, y as f64 / 32.0, 0.37], &g);
                        rgb.extend_from_slice(&c);
                    }
                }
                write_ppm(&out.join(format!("tex_{}_{}.ppm", safe_name(&file), safe_name(&o.name))), &rgb);
                let note = if t.supported() { "" } else { " (approximated: some parts not supported)" };
                Ok(if flat(&rgb) { format!("WARN flat over the sample area{note}") } else { format!("ok{note}") })
            });
            rep.put("texture", &format!("{file} {:?}", o.name), r, |m| m.starts_with("WARN") || m.contains("approximated"));
        }
    }

    let sum = format!("{} OK, {} WARN, {} FAIL in {:.0}s", rep.counts[0], rep.counts[1], rep.counts[2], t0.elapsed().as_secs_f32());
    eprintln!("ASSET TEST: {sum}");
    rep.lines.insert(0, sum);
    let _ = std::fs::write(out.join("report.txt"), rep.lines.join("\n") + "\n");
}
