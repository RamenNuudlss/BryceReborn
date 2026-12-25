//! The box a number or a name is typed in. The original's are Windows EDIT controls (made at
//! 0x50b130) with its own rules on top: which characters a box takes and how many (0x50b430),
//! and Up and Down stepping the number (0x50b870).

use crate::form::win_field_font;

/// Shift, Ctrl and Alt as they stand.
#[derive(Clone, Copy, Default)]
pub struct Mods {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
}

thread_local! {
    pub static MODS: std::cell::Cell<Mods> = const { std::cell::Cell::new(Mods { shift: false, ctrl: false, alt: false }) };
    /// The space bar is down.
    pub static SPACE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// The caret blinks (a window is there to see it).
    pub static BLINK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// What Ctrl+C or Ctrl+X took.
    static CLIP: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EditKey<'a> {
    Type(&'a str),
    Back,
    Delete,
    Left,
    Right,
    Home,
    End,
    Up,
    Down,
}

/// A key as a dialog gets it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DlgKey<'a> {
    Enter,
    Tab,
    Edit(EditKey<'a>),
}

impl<'a> DlgKey<'a> {
    /// What scripts type.
    pub fn text(s: &'a str) -> Self {
        DlgKey::Edit(EditKey::Type(s))
    }
}

/// REBORN_BOX_OLD: any character and any number of them, Up and Down not stepping, Tab only
/// forward, as before.
pub fn old() -> bool {
    reborn_core::envflag::flag("REBORN_BOX_OLD")
}

/// What a box takes (its word +0x24: 1 a number, 4 a whole one).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Rule {
    Text,
    Number,
    Whole,
}

/// What a key did to the box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Did {
    Nothing,
    Moved,
    Changed,
}

#[derive(Clone, Debug, PartialEq)]
pub struct EditBox {
    text: Vec<char>,
    caret: usize,
    /// The other end of the selection.
    from: usize,
    rule: Rule,
    max: usize,
    /// With Ctrl, position and size boxes step by half a unit cube (0x4aabf0, 0x498010).
    big: bool,
    /// Up and Down only move the caret.
    still: bool,
    /// The least and the greatest number it takes: one beyond them is put right at once.
    range: Option<(f64, f64)>,
    undo: (Vec<char>, usize),
}

/// How a box stands on the screen.
#[derive(Clone, Copy)]
pub struct Place {
    /// Its rectangle in the picture.
    pub r: [i32; 4],
    /// Text in the middle, else at the left.
    pub centre: bool,
}

/// Up and Down's step (0x4aae7c..0x4aaed2, 0x498139..0x49830d): the unit cube's only with Ctrl
/// (real/lg1 s6: Position 1.50 to 2.50 without). REBORN_BOX_UNITSTEP: without it, as before.
pub fn step_of(big: bool, m: Mods) -> f64 {
    match (big && (m.ctrl || reborn_core::envflag::flag("REBORN_BOX_UNITSTEP")), m.shift, m.alt) {
        (true, true, true) => 2.56,
        (true, true, _) => 10.24,
        (true, _, true) => 0.08,
        (true, ..) => 5.12,
        (_, true, _) => 10.0,
        (_, _, true) => 0.1,
        _ => 1.0,
    }
}

/// The number at the text's start, as sscanf's %f reads it; 0 without one.
pub fn number(s: &str) -> f64 {
    let s = s.trim_start();
    let (mut end, mut dot) = (0, false);
    for (i, c) in s.char_indices() {
        match c {
            '+' | '-' if i == 0 => {}
            '.' if !dot => dot = true,
            '0'..='9' => end = i + 1,
            _ => break,
        }
    }
    s[..end].parse().unwrap_or(0.0)
}

/// A number as the boxes write it (0x50b935..0x50b99a): whole when within a thousandth of it.
pub fn written(v: f64) -> String {
    if (v - v.trunc()).abs() <= 0.001 { format!("{}", v.trunc() as i64) } else { two(v) }
}

/// Two decimals as the C library's "%.2f": an exact half goes away from 0, 4.625 is 4.63
/// (real/eh6 s12, s21). REBORN_HALF_EVEN: to the even one, 4.62, as before.
pub fn two(v: f64) -> String {
    let eighth = v * 8.0;
    if eighth.fract() == 0.0 && eighth % 2.0 != 0.0 && v.abs() < 1e12 && !reborn_core::envflag::flag("REBORN_HALF_EVEN") {
        let c = (v.abs() * 100.0 + 0.5) as i64;
        return format!("{}{}.{:02}", if v < 0.0 { "-" } else { "" }, c / 100, c % 100);
    }
    format!("{v:.2}")
}

impl EditBox {
    /// A box holding `s`, all of it selected.
    pub fn new(s: &str, rule: Rule) -> Self {
        let text: Vec<char> = s.chars().collect();
        let n = text.len();
        EditBox { undo: (text.clone(), n), text, caret: n, from: 0, rule, max: if rule == Rule::Text { 32 } else { 10 }, big: false, still: false, range: None }
    }

    pub fn long(mut self, max: usize) -> Self {
        self.max = max;
        self
    }

    pub fn big(mut self, big: bool) -> Self {
        self.big = big;
        self
    }

    /// Up and Down do not step the number (Document Setup's boxes, 0x472a70; real/lg5 s3).
    pub fn still(mut self) -> Self {
        self.still = !reborn_core::envflag::flag("REBORN_DSET_STEPS");
        self
    }

    /// `lo` to `hi` only: a number beyond them is written over with the nearer one, all selected
    /// (0x497258..0x497342 and its like; real/lg2 s12: 1273 in Rotate becomes 999, lg3 s22:
    /// 123456 in Position 99999). REBORN_BOX_NOLIMITS: any number.
    pub fn within(mut self, lo: f64, hi: f64) -> Self {
        self.range = (!old() && !reborn_core::envflag::flag("REBORN_BOX_NOLIMITS")).then_some((lo, hi));
        self
    }

    pub fn text(&self) -> String {
        self.text.iter().collect()
    }

    pub fn number(&self) -> f64 {
        number(&self.text())
    }

    /// Other text put in by the dialog, the caret after it.
    pub fn put(&mut self, s: &str) {
        self.text = s.chars().collect();
        self.caret = self.text.len();
        self.from = self.caret;
    }

    pub fn home(&mut self) {
        (self.from, self.caret) = (0, 0);
    }

    pub fn select_all(&mut self) {
        (self.from, self.caret) = (0, self.text.len());
    }

    fn sel(&self) -> (usize, usize) {
        (self.caret.min(self.from), self.caret.max(self.from))
    }

    fn left_of(&self, p: Place) -> i32 {
        let w = win_field_font().map_or(0, |f| f.width(&self.text()));
        if p.centre { p.r[0] + (p.r[2] - p.r[0] - w) / 2 } else { p.r[0] }
    }

    /// The place between two characters nearest `x`.
    fn at(&self, p: Place, x: i32) -> usize {
        let Some(f) = win_field_font() else { return self.text.len() };
        let x0 = self.left_of(p);
        let w = |n: usize| f.width(&self.text[..n].iter().collect::<String>());
        (0..=self.text.len()).min_by_key(|&n| (x0 + w(n) - x).abs()).unwrap_or(0)
    }

    /// A press in it: the caret there; `twice`, the word there selected; with Shift the
    /// selection runs to it.
    pub fn press(&mut self, p: Place, x: i32, twice: bool) {
        self.caret = self.at(p, x);
        if twice {
            let k = self.caret.min(self.text.len().saturating_sub(1));
            let space = |i: usize| self.text[i] == ' ';
            let (mut a, mut b) = (k, k);
            while a > 0 && !space(a - 1) {
                a -= 1;
            }
            while b < self.text.len() && !space(b) {
                b += 1;
            }
            while b < self.text.len() && space(b) {
                b += 1;
            }
            (self.from, self.caret) = (a, b);
        } else if !MODS.with(|m| m.get()).shift {
            self.from = self.caret;
        }
    }

    /// The pointer moved with the button down: the selection runs to it.
    pub fn drag(&mut self, p: Place, x: i32) {
        self.caret = self.at(p, x);
    }

    fn cut(&mut self) -> bool {
        let (a, b) = self.sel();
        self.text.drain(a..b);
        (self.caret, self.from) = (a, a);
        a < b
    }

    fn takes(&self, c: char) -> bool {
        match self.rule {
            _ if old() => !c.is_control(),
            Rule::Text => !c.is_control(),
            Rule::Number => c.is_ascii_digit() || matches!(c, '.' | ',' | '-'),
            Rule::Whole => c.is_ascii_digit() || matches!(c, ',' | '-'),
        }
    }

    fn insert(&mut self, s: &str, filter: bool) -> bool {
        let new: Vec<char> = s.chars().filter(|c| if filter { self.takes(*c) } else { !c.is_control() }).collect();
        if new.is_empty() {
            return false;
        }
        self.undo = (self.text.clone(), self.caret);
        let (a, b) = self.sel();
        let max = if old() { usize::MAX } else { self.max };
        let new = &new[..new.len().min(max.saturating_sub(self.text.len() - (b - a)))];
        if new.is_empty() {
            return false;
        }
        self.cut();
        for c in new {
            self.text.insert(self.caret, *c);
            self.caret += 1;
        }
        self.from = self.caret;
        true
    }

    /// Up or Down (0x50b870): the number changed by `by` and all of it selected.
    fn step(&mut self, by: f64) {
        self.undo = (self.text.clone(), self.caret);
        self.put(&written((self.number() as f32 + by as f32) as f64));
        self.from = 0;
    }

    pub fn key(&mut self, k: EditKey) -> Did {
        let did = self.key_in(k);
        // A text without a digit is left: the original reads whatever its memory held then, and
        // puts 999 for a "." or a "-" (real/lg1 s27, s29), so that no negative number could be
        // typed from the start there; not copied.
        if let Some((lo, hi)) = self.range.filter(|_| did == Did::Changed && self.text.iter().any(|c| c.is_ascii_digit())) {
            let v = self.number();
            if v < lo || v > hi {
                self.put(&written(v.clamp(lo, hi)));
                self.from = 0;
            }
        }
        did
    }

    fn key_in(&mut self, k: EditKey) -> Did {
        let m = MODS.with(|m| m.get());
        let did = |b: bool| if b { Did::Changed } else { Did::Nothing };
        let to = |s: &mut Self, p: usize| {
            s.caret = p;
            if !m.shift {
                s.from = p;
            }
            Did::Moved
        };
        let n = self.text.len();
        let (a, b) = self.sel();
        match k {
            EditKey::Up | EditKey::Down if old() => Did::Nothing,
            EditKey::Up | EditKey::Down if self.rule != Rule::Text && !self.still => {
                self.step(step_of(self.big, m) * if k == EditKey::Up { 1.0 } else { -1.0 });
                Did::Changed
            }
            EditKey::Left | EditKey::Up if !m.shift && a < b => to(self, a),
            EditKey::Right | EditKey::Down if !m.shift && a < b => to(self, b),
            EditKey::Left | EditKey::Up => to(self, self.caret.saturating_sub(1)),
            EditKey::Right | EditKey::Down => to(self, (self.caret + 1).min(n)),
            EditKey::Home => to(self, 0),
            EditKey::End => to(self, n),
            EditKey::Back | EditKey::Delete => {
                self.undo = (self.text.clone(), self.caret);
                if a < b {
                    return did(self.cut());
                }
                let at = if k == EditKey::Back { self.caret.checked_sub(1) } else { Some(self.caret).filter(|c| *c < n) };
                if let Some(at) = at {
                    self.text.remove(at);
                    (self.caret, self.from) = (at, at);
                }
                did(at.is_some())
            }
            EditKey::Type(s) if m.ctrl && !m.alt => match s.to_lowercase().as_str() {
                "a" | "\u{1}" => {
                    self.select_all();
                    Did::Moved
                }
                "c" | "\u{3}" | "x" | "\u{18}" => {
                    if a < b {
                        CLIP.with(|c| *c.borrow_mut() = self.text[a..b].iter().collect());
                    }
                    did(matches!(s, "x" | "X" | "\u{18}") && self.cut())
                }
                "v" | "\u{16}" => {
                    let t = CLIP.with(|c| c.borrow().clone());
                    did(self.insert(&t, false))
                }
                "z" | "\u{1a}" => {
                    let was = (self.text.clone(), self.caret);
                    (self.text, self.caret) = std::mem::replace(&mut self.undo, was);
                    self.from = self.caret;
                    Did::Changed
                }
                _ => Did::Nothing,
            },
            EditKey::Type(s) => did(self.insert(s, true)),
        }
    }

    /// The text alone, as a box nobody types in shows it.
    pub fn draw_idle(&self, px: &mut [[u8; 4]], w: usize, h: usize, p: Place) {
        if let Some(f) = win_field_font() {
            f.draw(px, w, h, self.left_of(p), p.r[1], &self.text(), [0, 0, 0, 255], p.r);
        }
    }

    /// The text, its selection in the system's colours (the characters' cells (10, 36, 106), their
    /// text white) and the caret, a black line one pixel wide as high as the font (real/as2 s4).
    pub fn draw(&self, px: &mut [[u8; 4]], w: usize, h: usize, p: Place) {
        let Some(f) = win_field_font() else { return };
        let (x0, (a, b), r) = (self.left_of(p), self.sel(), p.r);
        let at = |n: usize| x0 + f.width(&self.text[..n].iter().collect::<String>());
        let (y0, y1) = (r[1].max(0), (r[1] + f.pix_height as i32).min(r[3]).min(h as i32));
        let bar = |px: &mut [[u8; 4]], l: i32, rr: i32, c: [u8; 4]| {
            for y in y0..y1 {
                for x in l.max(r[0]).max(0)..rr.min(r[2]).min(w as i32) {
                    px[y as usize * w + x as usize] = c;
                }
            }
        };
        let t = self.text();
        f.draw(px, w, h, x0, r[1], &t, [0, 0, 0, 255], r);
        if a < b {
            bar(px, at(a), at(b), [10, 36, 106, 255]);
            let clip = [at(a).max(r[0]), r[1], at(b).min(r[2]), r[3]];
            f.draw(px, w, h, x0, r[1], &t, [255, 255, 255, 255], clip);
        }
        // The caret blinks at Windows' 530 ms; a picture taken without a window has it only
        // where nothing is selected.
        let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
        if if BLINK.with(|c| c.get()) { since / 530 % 2 == 0 } else { a == b } {
            bar(px, at(self.caret), at(self.caret) + 1, [0, 0, 0, 255]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn halves_go_up() {
        assert_eq!([4.625, 2.625, -0.125, 0.375, 3.5, 1.0 / 3.0].map(two), ["4.63", "2.63", "-0.13", "0.38", "3.50", "0.33"]);
    }

    fn with(m: Mods, b: &mut EditBox, k: EditKey) -> Did {
        MODS.with(|c| c.set(m));
        let d = b.key(k);
        MODS.with(|c| c.set(Mods::default()));
        d
    }

    #[test]
    fn steps_and_types() {
        let (none, shift, alt) = (Mods::default(), Mods { shift: true, ..Default::default() }, Mods { alt: true, ..Default::default() });
        let (ctrl, both) = (Mods { ctrl: true, ..none }, Mods { ctrl: true, ..alt });
        let mut b = EditBox::new("5.12", Rule::Number).big(true);
        with(none, &mut b, EditKey::Up);
        assert_eq!(b.text(), "6.12");
        with(none, &mut b, EditKey::Down);
        with(ctrl, &mut b, EditKey::Up);
        assert_eq!(b.text(), "10.24");
        with(both, &mut b, EditKey::Down);
        assert_eq!(b.text(), "10.16");
        let mut b = EditBox::new("9", Rule::Number);
        with(shift, &mut b, EditKey::Up);
        assert_eq!(b.text(), "19");
        with(alt, &mut b, EditKey::Up);
        assert_eq!(b.text(), "19.10");
        assert_eq!(with(none, &mut b, EditKey::Type("a")), Did::Nothing);
        with(none, &mut b, EditKey::Type("7"));
        with(none, &mut b, EditKey::Type("8"));
        with(none, &mut b, EditKey::Left);
        with(none, &mut b, EditKey::Type("-"));
        assert_eq!(b.text(), "7-8");
        with(shift, &mut b, EditKey::Left);
        with(none, &mut b, EditKey::Back);
        assert_eq!(b.text(), "78");
        for _ in 0..20 {
            with(none, &mut b, EditKey::Type("1"));
        }
        assert_eq!(b.text().len(), 10);
    }

    #[test]
    fn keeps_within() {
        let mut b = EditBox::new("0", Rule::Number).within(-999.0, 999.0);
        for c in ["-", "1", "2", "3"] {
            with(Mods::default(), &mut b, EditKey::Type(c));
        }
        assert_eq!(b.text(), "-123");
        with(Mods::default(), &mut b, EditKey::Type("4"));
        assert_eq!(b.text(), "-999");
        with(Mods::default(), &mut b, EditKey::Type("7"));
        assert_eq!(b.text(), "7");
    }

    #[test]
    fn reads_like_scanf() {
        assert_eq!(number(" -12.5x"), -12.5);
        assert_eq!(number("."), 0.0);
        assert_eq!(number("7-8"), 7.0);
    }
}
