//! Hoodoo: the Bryce 3D workspace. The interface art and layout are read at runtime from the
//! user's own Bryce 3D install (HOODOO_BRYCE/Data/*.dat); nothing from Bryce is embedded here.
//!
//! usage: hoodoo [scene.br3]

use hoodoo_core::picture::Image;
use hoodoo_core::render::RenderSettings;
use hoodoo_core::ui::{blit, UiFile};
use std::num::NonZeroU32;
use std::rc::Rc;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::window::{Window, WindowId};

/// Bryce 3D's workspace is 800×600; palette positions measured on the original (docs/ui.md).
const WS_W: usize = 800;
const WS_H: usize = 600;

struct Palette {
    ui: UiFile,
    x: i32,
    y: i32,
}

struct Workspace {
    palettes: Vec<Palette>,
    /// Create / Edit / Sky&Fog palettes share the top slot (palette index 1).
    tabs: Vec<UiFile>,
    doc: Option<Image>,
    hover: Option<(usize, usize)>,
}

impl Workspace {
    fn load(bryce: &std::path::Path) -> Workspace {
        let data = bryce.join("Data");
        // (file, x, y) on the 800×600 workspace.
        let layout = [("controlpalette.dat", 0, 0), ("createpalette.dat", 140, 0), ("timepalette.dat", 300, 560), ("displaypalette.dat", 780, 200)];
        let mut palettes = Vec::new();
        for (f, x, y) in layout {
            match UiFile::load(&data.join(f)) {
                Ok(ui) => palettes.push(Palette { ui, x, y }),
                Err(e) => eprintln!("hoodoo: {e}"),
            }
        }
        let tabs = ["editpalette.dat", "skyfogpalette.dat"].iter().filter_map(|f| UiFile::load(&data.join(f)).ok()).collect();
        Workspace { palettes, tabs, doc: None, hover: None }
    }

    /// Show tab `t` (0 create, 1 edit, 2 sky&fog) in the top palette slot.
    fn switch_tab(&mut self, t: usize) {
        if self.palettes.len() < 2 {
            return;
        }
        // tabs[] holds the palettes not on screen; keep the three in a fixed order.
        let order = ["create palette", "edit palette root", "sky&fog palette"];
        let current = std::mem::replace(&mut self.palettes[1].ui, UiFile::empty());
        self.tabs.push(current);
        if let Some(i) = self.tabs.iter().position(|u| u.elements.first().is_some_and(|e| order.get(t).is_some_and(|n| e.name.starts_with(n.split(' ').next().unwrap_or(""))))) {
            self.palettes[1].ui = self.tabs.remove(i);
        } else if let Some(cur) = self.tabs.pop() {
            self.palettes[1].ui = cur;
        }
    }

    fn element_at(&self, x: i32, y: i32) -> Option<(usize, usize)> {
        for (pi, p) in self.palettes.iter().enumerate().rev() {
            for (ei, e) in p.ui.elements.iter().enumerate().skip(1) {
                if e.kind & 0xf != 0xe && (!e.states.is_empty() || e.name.ends_with(" text")) && e.rect.contains(x - p.x, y - p.y) {
                    return Some((pi, ei));
                }
            }
        }
        None
    }

    fn draw(&self) -> Vec<[u8; 4]> {
        // Workspace backdrop: Bryce's light grey doc area.
        let mut px = vec![[0u8, 0, 0, 255]; WS_W * WS_H];
        if let Some(doc) = &self.doc {
            blit(&mut px, WS_W, WS_H, doc, 140, 80);
        } else {
            for y in 80..560 {
                for x in 140..780 {
                    px[y * WS_W + x] = [210, 210, 210, 255];
                }
            }
        }
        // Status panel under the control palette (white in the original; object counts go here).
        for y in 430..WS_H {
            for x in 0..140 {
                px[y * WS_W + x] = [255, 255, 255, 255];
            }
        }
        for (pi, p) in self.palettes.iter().enumerate() {
            let Some(base) = p.ui.compose() else { continue };
            blit(&mut px, WS_W, WS_H, &base, p.x, p.y);
            if let Some((hp, he)) = self.hover {
                if hp == pi {
                    let e = &p.ui.elements[he];
                    // Hilited state image when the element has one.
                    let hil = e.states.iter().position(|s| s.ends_with("hilited")).or_else(|| e.states.iter().position(|s| s.ends_with("selected")));
                    if let Some(img) = hil.and_then(|i| p.ui.element_image(e, i)) {
                        blit(&mut px, WS_W, WS_H, img, p.x + e.rect.left, p.y + e.rect.top);
                    }
                }
            }
        }
        px
    }
}

struct App {
    ws: Workspace,
    scene_data: Option<hoodoo_core::scene::Scene>,
    rendered: bool,
    scene: Option<String>,
    window: Option<Rc<Window>>,
    surface: Option<softbuffer::Surface<Rc<Window>, Rc<Window>>>,
    cursor: (f64, f64),
}

impl App {
    fn load_scene(&mut self) {
        let Some(path) = &self.scene else { return };
        match std::fs::read(path).map_err(|e| e.to_string()).and_then(hoodoo_core::br3::import) {
            Ok(imp) => self.scene_data = Some(imp.scene),
            Err(e) => eprintln!("hoodoo: {path}: {e}"),
        }
    }

    /// Bryce opens in wireframe; the render buttons replace it with the rendered image.
    fn update_doc(&mut self) {
        let Some(scene) = &self.scene_data else { return };
        let (w, h) = (640, 480);
        let px = if self.rendered {
            let rgb = scene.render(&RenderSettings { width: w, height: h, aa: 1, max_depth: 5 });
            rgb.chunks_exact(3).map(|c| [c[0], c[1], c[2], 255]).collect()
        } else {
            hoodoo_core::wire::draw(scene, w, h, &hoodoo_core::wire::WireStyle::default(), None)
        };
        self.ws.doc = Some(Image { w, h, px });
    }

    fn render_doc(&mut self) {
        if self.scene_data.is_none() {
            self.load_scene();
        }
        self.update_doc();
    }

    fn redraw(&mut self) {
        let (Some(window), Some(surface)) = (&self.window, &mut self.surface) else { return };
        let size = window.inner_size();
        let (Some(w), Some(h)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height)) else { return };
        surface.resize(w, h).ok();
        let frame = self.ws.draw();
        let Ok(mut buf) = surface.buffer_mut() else { return };
        // Nearest-neighbour scale of the 800×600 workspace to the window.
        let (ww, wh) = (size.width as usize, size.height as usize);
        for y in 0..wh {
            let sy = y * WS_H / wh;
            for x in 0..ww {
                let p = frame[sy * WS_W + x * WS_W / ww];
                buf[y * ww + x] = (p[0] as u32) << 16 | (p[1] as u32) << 8 | p[2] as u32;
            }
        }
        buf.present().ok();
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = Window::default_attributes().with_title("Hoodoo").with_inner_size(LogicalSize::new(WS_W as f64, WS_H as f64));
        let window = Rc::new(el.create_window(attrs).expect("window"));
        let ctx = softbuffer::Context::new(window.clone()).expect("softbuffer");
        self.surface = Some(softbuffer::Surface::new(&ctx, window.clone()).expect("surface"));
        self.window = Some(window.clone());
        self.render_doc();
        window.request_redraw();
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, ev: WindowEvent) {
        match ev {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::RedrawRequested => self.redraw(),
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = (position.x, position.y);
                if let Some(win) = &self.window {
                    let s = win.inner_size();
                    let x = (position.x * WS_W as f64 / s.width.max(1) as f64) as i32;
                    let y = (position.y * WS_H as f64 / s.height.max(1) as f64) as i32;
                    let hov = self.ws.element_at(x, y);
                    if hov != self.ws.hover {
                        self.ws.hover = hov;
                        win.request_redraw();
                    }
                }
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Left, .. } => {
                if let Some((pi, ei)) = self.ws.hover {
                    let name = self.ws.palettes[pi].ui.elements[ei].name.clone();
                    eprintln!("hoodoo: clicked {name}");
                    // Palette tabs: swap the top palette.
                    let tab = match name.as_str() {
                        "create text" => Some(0),
                        "edit text" => Some(1),
                        "sky&fog text" => Some(2),
                        _ => None,
                    };
                    if let Some(t) = tab {
                        self.ws.switch_tab(t);
                        self.ws.hover = None;
                        if let Some(w) = &self.window {
                            w.request_redraw();
                        }
                    }
                    if name.contains("render") {
                        self.rendered = true;
                        self.render_doc();
                        if let Some(w) = &self.window {
                            w.request_redraw();
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

fn main() {
    let bryce = std::env::var("HOODOO_BRYCE").map(std::path::PathBuf::from).unwrap_or_else(|_| {
        eprintln!("hoodoo: set HOODOO_BRYCE to your Bryce 3D folder (the one with Bryce 3D.exe and Data)");
        std::process::exit(2)
    });
    let ws = Workspace::load(&bryce);
    let scene = std::env::args().nth(1);
    // Headless check: HOODOO_SNAPSHOT=out.ppm writes one workspace frame and exits.
    if let Ok(out) = std::env::var("HOODOO_SNAPSHOT") {
        let mut app = App { ws, scene, scene_data: None, rendered: false, window: None, surface: None, cursor: (0.0, 0.0) };
        app.render_doc();
        let frame = app.ws.draw();
        let mut ppm = format!("P6\n{WS_W} {WS_H}\n255\n").into_bytes();
        for p in frame {
            ppm.extend_from_slice(&p[..3]);
        }
        std::fs::write(&out, ppm).expect("write snapshot");
        return;
    }
    let el = EventLoop::new().expect("event loop");
    let mut app = App { ws, scene, scene_data: None, rendered: false, window: None, surface: None, cursor: (0.0, 0.0) };
    el.run_app(&mut app).expect("run");
}
