//! restimg <Data/file.dat>...: elements whose ixim entry 0 names an image, with that image's
//! size, the element rect and the "... normal" state it would otherwise rest on.
fn main() {
    for f in std::env::args().skip(1) {
        let u = reborn_core::ui::UiFile::load(std::path::Path::new(&f)).expect("load");
        for e in &u.elements {
            let Some(first) = e.rest.as_ref() else { continue };
            let Some(img) = u.images.get(first) else { continue };
            let normal = e.states.iter().find(|n| n.ends_with("normal"));
            println!("{f}: {:28} entry0 {first:?} {}x{} rect {:?} normal {normal:?} imel {:?}", e.name, img.w, img.h, (e.rect.left, e.rect.top, e.rect.width(), e.rect.height()), e.imel);
        }
    }
}
