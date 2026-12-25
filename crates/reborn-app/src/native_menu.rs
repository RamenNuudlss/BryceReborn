//! The menu bar as the original shows it on Windows: a standard Win32 menu (File, Edit, Objects,
//! Help, built from Data/menus.dat) that appears when the cursor reaches the top edge of the screen
//! and goes away again when the cursor moves back down. Captured on the original
//! (workdata/ui/st-menubar*.png): the bar is the system's own menu bar, drawn over the black margin
//! above the workspace, which does not move while it shows.
//!
//! Elsewhere (and with REBORN_DRAWNMENU set) the app keeps drawing its own bar.

use std::cell::RefCell;
use std::sync::atomic::{AtomicI32, Ordering};

/// Rows the client area moved down while the native bar shows (in interface pixels). The frame is
/// drawn shifted up by this much so the workspace stays where it was.
pub static OFFSET: AtomicI32 = AtomicI32::new(0);

pub fn offset() -> i32 {
    OFFSET.load(Ordering::Relaxed)
}

#[cfg(windows)]
mod imp {
    use super::*;
    use muda::accelerator::{Accelerator, Code, Modifiers};
    use muda::{Menu, MenuItem, PredefinedMenuItem, Submenu};

    pub struct Native {
        menu: Menu,
        hwnd: isize,
        pub shown: bool,
        /// The items by command, each with whether its file greys it.
        items: Vec<(String, MenuItem, bool)>,
        /// Client top (device pixels) while the bar is hidden.
        base_y: Option<i32>,
    }

    thread_local! {
        pub static NATIVE: RefCell<Option<Native>> = const { RefCell::new(None) };
    }

    fn code_for(c: char) -> Option<Code> {
        Some(match c.to_ascii_uppercase() {
            'A' => Code::KeyA, 'B' => Code::KeyB, 'C' => Code::KeyC, 'D' => Code::KeyD, 'E' => Code::KeyE,
            'F' => Code::KeyF, 'G' => Code::KeyG, 'H' => Code::KeyH, 'I' => Code::KeyI, 'J' => Code::KeyJ,
            'K' => Code::KeyK, 'L' => Code::KeyL, 'M' => Code::KeyM, 'N' => Code::KeyN, 'O' => Code::KeyO,
            'P' => Code::KeyP, 'Q' => Code::KeyQ, 'R' => Code::KeyR, 'S' => Code::KeyS, 'T' => Code::KeyT,
            'U' => Code::KeyU, 'V' => Code::KeyV, 'W' => Code::KeyW, 'X' => Code::KeyX, 'Y' => Code::KeyY,
            'Z' => Code::KeyZ, '0' => Code::Digit0, '1' => Code::Digit1, '2' => Code::Digit2, '3' => Code::Digit3,
            '4' => Code::Digit4, '5' => Code::Digit5, '6' => Code::Digit6, '7' => Code::Digit7, '8' => Code::Digit8,
            '9' => Code::Digit9, '=' => Code::Equal, '-' => Code::Minus, ',' => Code::Comma, '.' => Code::Period,
            _ => return None,
        })
    }

    /// Build the bar. Item ids are "cmd:<four-character command>".
    pub fn install(menus: &[reborn_core::ui::Menu], hwnd: isize) {
        if reborn_core::envflag::flag("REBORN_DRAWNMENU") {
            return;
        }
        let bar = Menu::new();
        let mut items = Vec::new();
        for m in menus {
            let sub = Submenu::new(&m.title, true);
            for it in &m.items {
                if it.command == "sepr" || it.command == "????" || it.name.trim().is_empty() {
                    sub.append(&PredefinedMenuItem::separator()).ok();
                    continue;
                }
                // Key equivalents and greying from the item's flag word (see ui::MenuItem::flags).
                let acc = it.shortcut().and_then(|(c, a, s, k)| {
                    let mut m = Modifiers::empty();
                    m.set(Modifiers::CONTROL, c);
                    m.set(Modifiers::ALT, a);
                    m.set(Modifiers::SHIFT, s);
                    code_for(k).map(|code| Accelerator::new(Some(m), code))
                });
                let enabled = it.flags & 0x02 == 0;
                let item = MenuItem::with_id(format!("cmd:{}", it.command), &it.name, enabled, acc);
                sub.append(&item).ok();
                items.push((it.command.clone(), item, enabled));
            }
            bar.append(&sub).ok();
        }
        NATIVE.with(|n| *n.borrow_mut() = Some(Native { menu: bar, hwnd, shown: false, items, base_y: None }));
    }

    /// Grey the items of these commands and no others.
    pub fn grey(off: &[String]) {
        NATIVE.with(|n| {
            for (c, item, on) in n.borrow().iter().flat_map(|n| &n.items) {
                let on = *on && !off.contains(c);
                if item.is_enabled() != on {
                    item.set_enabled(on);
                }
            }
        });
    }

    pub fn active() -> bool {
        NATIVE.with(|n| n.borrow().is_some())
    }

    pub fn shown() -> bool {
        NATIVE.with(|n| n.borrow().as_ref().is_some_and(|n| n.shown))
    }

    /// Show or hide the bar. `client_y` is the client area's top in device pixels before the
    /// change (from the window), used to keep the workspace still.
    pub fn set_shown(show: bool, client_y: i32) {
        NATIVE.with(|n| {
            let mut b = n.borrow_mut();
            let Some(n) = b.as_mut() else { return };
            if n.shown == show {
                return;
            }
            if n.base_y.is_none() {
                n.base_y = Some(client_y);
            }
            // SAFETY: hwnd is the app's own top-level window, alive for the whole run.
            unsafe {
                if show {
                    n.menu.init_for_hwnd(n.hwnd).ok();
                } else {
                    n.menu.remove_for_hwnd(n.hwnd).ok();
                }
            }
            n.shown = show;
        });
    }

    /// Update OFFSET from where the client area is now (device pixels) and the pixel scale.
    pub fn track_client(client_y: i32, scale: f64) {
        NATIVE.with(|n| {
            let b = n.borrow();
            let Some(n) = b.as_ref() else { return };
            let off = if n.shown { n.base_y.map(|b| ((client_y - b) as f64 / scale.max(0.01)).round() as i32).unwrap_or(0) } else { 0 };
            OFFSET.store(off.max(0), Ordering::Relaxed);
        });
    }

    /// Menu commands chosen since the last call.
    pub fn take_commands() -> Vec<String> {
        let mut v = Vec::new();
        while let Ok(e) = muda::MenuEvent::receiver().try_recv() {
            if let Some(c) = e.id().0.strip_prefix("cmd:") {
                v.push(c.to_string());
            }
        }
        v
    }

    /// Wake the event loop when a menu item is chosen.
    pub fn set_waker(f: impl Fn() + Send + Sync + 'static) {
        muda::MenuEvent::set_event_handler(Some(move |e: muda::MenuEvent| {
            // Keep the event for take_commands (the handler replaces the channel).
            PENDING.lock().unwrap().push(e.id().0.clone());
            f();
        }));
    }

    pub static PENDING: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

    /// An option popup as the system's own menu, as real Bryce shows it (its popups are native
    /// Win32 menus: real/opt_view etc. under wine show the system menu look). `items`: "-" a
    /// separator, a leading "!" greyed; `ticks`: the checked rows; at (x, y) in the window's
    /// client pixels. Blocks until the menu closes; the chosen row, if any.
    /// `subs`: the items of the rows ending in ">"; the second number is the row in there.
    pub fn popup(items: &[String], ticks: &[usize], subs: &[(usize, Vec<String>, Option<usize>)], x: f64, y: f64) -> Option<(usize, Option<usize>)> {
        use muda::{CheckMenuItem, ContextMenu};
        let hwnd = NATIVE.with(|n| n.borrow().as_ref().map(|n| n.hwnd))?;
        let menu = muda::Menu::new();
        for (k, it) in items.iter().enumerate() {
            if it == "-" {
                menu.append(&PredefinedMenuItem::separator()).ok();
                continue;
            }
            let (name, enabled) = match it.strip_prefix('!') {
                Some(n) => (n, false),
                None => (it.as_str(), true),
            };
            // Ampersands would be taken as mnemonics.
            let name = name.replace('&', "&&");
            if let Some((_, sub, tick)) = subs.iter().find(|s| s.0 == k) {
                let m = Submenu::new(name.trim_end_matches('>'), enabled);
                for (j, it) in sub.iter().enumerate() {
                    if it == "-" {
                        m.append(&PredefinedMenuItem::separator()).ok();
                    } else if *tick == Some(j) {
                        m.append(&CheckMenuItem::with_id(format!("pop:{k}:{j}"), it.replace('&', "&&"), true, true, None)).ok();
                    } else {
                        m.append(&MenuItem::with_id(format!("pop:{k}:{j}"), it.replace('&', "&&"), true, None)).ok();
                    }
                }
                menu.append(&m).ok();
                continue;
            }
            if ticks.contains(&k) {
                menu.append(&CheckMenuItem::with_id(format!("pop:{k}"), name, enabled, true, None)).ok();
            } else {
                menu.append(&MenuItem::with_id(format!("pop:{k}"), name, enabled, None)).ok();
            }
        }
        // SAFETY: hwnd is the app's own top-level window, alive for the whole run.
        let chosen = unsafe { menu.show_context_menu_for_hwnd(hwnd, Some(muda::dpi::PhysicalPosition::new(x, y).into())) };
        if !chosen {
            return None;
        }
        let mut pending = PENDING.lock().unwrap();
        let pick = pending.iter().position(|id| id.starts_with("pop:"));
        let id = pick.map(|k| pending.remove(k));
        drop(pending);
        let id = id.or_else(|| std::iter::from_fn(|| muda::MenuEvent::receiver().try_recv().ok()).map(|e| e.id().0.clone()).find(|i| i.starts_with("pop:")))?;
        let mut n = id.strip_prefix("pop:")?.split(':').map(|n| n.parse().ok());
        Some((n.next()??, n.next().flatten()))
    }

    pub fn take_pending() -> Vec<String> {
        let mut v: Vec<String> = PENDING.lock().unwrap().drain(..).filter_map(|id| id.strip_prefix("cmd:").map(str::to_string)).collect();
        v.extend(take_commands());
        v
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn install(_: &[reborn_core::ui::Menu], _: isize) {}
    pub fn active() -> bool {
        false
    }
    pub fn shown() -> bool {
        false
    }
    pub fn set_shown(_: bool, _: i32) {}
    pub fn grey(_: &[String]) {}
    pub fn track_client(_: i32, _: f64) {}
    pub fn set_waker(_: impl Fn() + Send + Sync + 'static) {}
    pub fn take_pending() -> Vec<String> {
        Vec::new()
    }
    pub fn popup(_: &[String], _: &[usize], _: &[(usize, Vec<String>, Option<usize>)], _: f64, _: f64) -> Option<(usize, Option<usize>)> {
        None
    }
}

pub use imp::{active, grey, install, popup, set_shown, set_waker, shown, take_pending, track_client};
