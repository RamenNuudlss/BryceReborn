//! wireobjs <file.br3> <real.ppm> <x0> <y0> <w> <h>: each object's wireframe alone against the dark
//! pixels of a real Bryce capture's document area: drawn pixels, and how many land on real lines.
use reborn_core::wire::{draw, WireStyle};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut imp = reborn_core::br3::import(std::fs::read(&a[1]).unwrap()).unwrap();
    // DOLLY=<units>: move the camera back along its view axis.
    if let Some(d) = std::env::var("DOLLY").ok().and_then(|v| v.parse::<f32>().ok()) {
        let c = &mut imp.scene.camera;
        let f = (c.target - c.position).normalize();
        c.position -= f * d;
        c.target -= f * d;
    }
    let img = std::fs::read(&a[2]).unwrap();
    let n: Vec<usize> = a[3..7].iter().map(|s| s.parse().unwrap()).collect();
    let (x0, y0, w, h) = (n[0], n[1], n[2], n[3]);
    // Binary PPM: skip the three header lines.
    let mut p = 0;
    for _ in 0..3 { while img[p] != b'\n' { p += 1; } p += 1; }
    let iw: usize = String::from_utf8_lossy(&img[..p]).split_whitespace().nth(1).unwrap().parse().unwrap();
    let real = |x: usize, y: usize| { let k = p + ((y0 + y) * iw + x0 + x) * 3; (img[k] as u32 + img[k + 1] as u32 + img[k + 2] as u32) / 3 < std::env::var("RTH").ok().and_then(|v| v.parse().ok()).unwrap_or(150) };
    let all: Vec<usize> = (0..imp.scene.objects.len()).collect();
    {
        // Every object together: precision and recall against the real dark pixels.
        let st = WireStyle { near: std::env::var("NEAR").map(|v| v.parse().unwrap()).unwrap_or(0.01), ..Default::default() };
        let px = draw(&imp.scene, w, h, &st, &[]);
        let (mut drawn, mut hit, mut reals) = (0, 0, 0);
        for y in 0..h { for x in 0..w { let r = real(x, y); if r { reals += 1; } if px[y * w + x][0] < 150 { drawn += 1; if r { hit += 1; } } } }
        println!("all: drawn {drawn} real {reals} hit {hit} precision {:.3} recall {:.3}", hit as f32 / drawn.max(1) as f32, hit as f32 / reals.max(1) as f32);
        if std::env::var_os("ALLONLY").is_some() { return; }
    }
    for i in 0..imp.scene.objects.len() {
        let st = WireStyle { hidden: all.iter().copied().filter(|&j| j != i).collect(), near: std::env::var("NEAR").map(|v| v.parse().unwrap()).unwrap_or(0.01), ..Default::default() };
        let px = draw(&imp.scene, w, h, &st, &[]);
        let (mut drawn, mut hit) = (0, 0);
        for y in 0..h { for x in 0..w { if px[y * w + x][0] < 150 { drawn += 1; if real(x, y) { hit += 1; } } } }
        if std::env::var("REBORN_WIREOBJ_DUMP").ok().and_then(|v| v.parse::<usize>().ok()) == Some(i) {
            let mut out = format!("P6
{w} {h}
255
").into_bytes();
            for y in 0..h { for x in 0..w { let d = px[y * w + x][0] < 150; let r = real(x, y); out.extend_from_slice(&[if r { 255 } else { 0 }, if d { 255 } else { 0 }, 0]); } }
            std::fs::write("wireobj.ppm", out).unwrap();
        }
        println!("{i:2} {:<12} drawn {drawn:6} on real lines {hit:6} ({:.0}%)", imp.scene.objects[i].name, 100.0 * hit as f32 / drawn.max(1) as f32);
    }
}
// (REBORN_WIREOBJ_DUMP=i writes object i's wireframe to wireobj.ppm.)
