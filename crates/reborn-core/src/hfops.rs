//! The Terrain Editor's operations on heights, as the original computes them.
//!
//! Heights are 16 bit whole numbers in rows; almost everything is integer arithmetic there, and
//! what is not is in doubles cut to whole numbers (0x61fba0). The addresses are those of the
//! routines in "Bryce 3D.exe". `lo` and `hi` are the bracket's range: where a routine takes them,
//! heights outside it stay as they are.

/// MSVCRT's rand(), the generator all of these use (0x63cba4; nothing in the program seeds it).
#[derive(Clone, Debug)]
pub struct Rand(pub u32);

impl Default for Rand {
    fn default() -> Self {
        Rand(1)
    }
}

impl Rand {
    pub fn next(&mut self) -> i32 {
        self.0 = self.0.wrapping_mul(214013).wrapping_add(2531011);
        (self.0 >> 16 & 0x7fff) as i32
    }

    /// 0 to 1 (0x6269b0).
    fn unit(&mut self) -> f64 {
        self.next() as f64 * K
    }

    /// A whole number of rand()'s own range, as the program makes it: times 1/32767 and 32767.
    fn whole(&mut self) -> i32 {
        (self.unit() * 32767.0 + 0.5) as i32
    }

    /// -32767 to 32767: (rand - 0.5) * 65535.
    fn signed(&mut self) -> i32 {
        ((self.unit() - 0.5) * 65535.0) as i32
    }
}

/// 0x6269b0, and 0x626978.
const K: f64 = 1.0 / 32767.0;
const TO_ONE: f64 = 1.0 / 65535.0;

fn cap(v: i32) -> u16 {
    v.clamp(0, 0xffff) as u16
}

fn within(v: i32, max: i32) -> i32 {
    v.clamp(0, max)
}

/// A square of heights.
#[derive(Clone, Debug, PartialEq)]
pub struct Heights {
    pub n: usize,
    pub v: Vec<u16>,
}

impl Heights {
    pub fn flat(n: usize) -> Heights {
        Heights { n, v: vec![0; n * n] }
    }

    /// To another size (0x555c00): the nearest multiple of 16 below, at least 16; between the
    /// heights linear, edges on edges.
    pub fn resize(&mut self, to: usize) {
        let from = self.n;
        if to == from || from < 2 {
            return;
        }
        let to = (to / 16).max(1) * 16;
        let mut out = Vec::with_capacity(to * to);
        let (last, d) = (from - 1, (to - 1) as f64);
        for i in 0..to {
            let y = i * last / (to - 1);
            let fy = (i * last) as f64 / d - y as f64;
            for j in 0..to {
                let x = j * last / (to - 1);
                let fx = (j * last) as f64 / d - x as f64;
                let at = y * from + x;
                let a = self.v[at] as f64;
                let below = if y < last { self.v[at + from] as f64 } else { a };
                let right = if x < last { self.v[at + 1] as f64 } else { a };
                let both = if y < last && x < last { self.v[at + from + 1] as f64 } else { a };
                let top = (right - a) * fx + a;
                let bottom = (both - below) * fx + below;
                out.push(((bottom - top) * fy + top) as i32 as u16);
            }
        }
        *self = Heights { n: to, v: out };
    }

    fn rim(&mut self) {
        let n = self.n;
        for i in 0..n {
            self.v[i] = 0;
            self.v[(n - 1) * n + i] = 0;
            self.v[i * n] = 0;
            self.v[i * n + n - 1] = 0;
        }
    }

    /// Lowest to 0, highest to 65535 (0x505a20).
    pub fn normalize(&mut self) {
        let max = self.v.iter().copied().max().unwrap_or(0) as i32;
        let min = self.v.iter().copied().min().unwrap_or(0) as i32;
        let range = max - min;
        if range == 0 || max <= 0 {
            return;
        }
        for v in &mut self.v {
            *v = cap(((*v as i32 - min) as f64 * 65535.0 / range as f64) as i32);
        }
    }

    /// One smoothing, along rows and then along columns (0x505c10): a quarter of each neighbour
    /// and half of itself. The rim stays; the last inside it has itself for its second neighbour.
    pub fn soften(&mut self, lo: i32, hi: i32) {
        let n = self.n;
        if n < 3 {
            return;
        }
        let mut line = vec![0u16; n];
        for (first, step, across) in [(1usize, 1usize, n), (n, n, 1usize)] {
            for k in 0..n {
                let at = |i: usize| first + k * across + i * step;
                for (i, out) in line.iter_mut().enumerate().take(n - 2) {
                    let v = self.v[at(i)] as i32;
                    *out = if v < lo || v > hi {
                        v as u16
                    } else {
                        let before = self.v[at(i) - step] as i32;
                        let after = if i + 1 < n - 2 { self.v[at(i + 1)] as i32 } else { v };
                        ((before + after + 2 * v) >> 2) as u16
                    };
                }
                for (i, v) in line.iter().enumerate().take(n - 2) {
                    self.v[at(i)] = *v;
                }
            }
        }
    }

    /// 65535 less each (0x505510, mode 0).
    pub fn invert(&mut self) {
        for v in &mut self.v {
            *v = !*v;
        }
    }

    /// Fractal (0x505e50): from 16 across, twice the size and half the change each time.
    pub fn fractal(&mut self, rand: &mut Rand) {
        let size = self.n;
        let (mut want, mut amount) = (16, 0xffffi32);
        self.resize(want);
        loop {
            for v in &mut self.v {
                let t = (*v as i32).wrapping_mul(amount) / 0xffff;
                let d = ((t + amount - amount / 2) >> 1).max(1);
                let r = rand.unit();
                *v = within(((2 * d) as f64 * r + 0.5 - d as f64 + *v as f64) as i32, 0xffff) as u16;
            }
            self.rim();
            amount /= 2;
            want *= 2;
            if self.n >= size {
                break;
            }
            self.resize(want);
        }
        self.normalize();
    }

    /// Eroded (0x506000).
    pub fn eroded(&mut self, rand: &mut Rand, lo: i32, hi: i32) {
        let size = self.n;
        let mut want = (size / 4).max(16);
        self.resize(want);
        self.rim();
        self.soften(lo, hi);
        self.soften(lo, hi);
        self.resize(want);
        let (mut count, mut strength) = (200, 200);
        loop {
            self.normalize();
            self.soften(lo, hi);
            self.erode(rand, None, count, strength, lo, hi);
            self.invert();
            self.soften(lo, hi);
            self.erode(rand, None, count, strength, lo, hi);
            self.invert();
            strength = (strength as f64 * (2.0 / 3.0)) as i32;
            count *= 2;
            want *= 2;
            if self.n >= size {
                break;
            }
            self.resize(want);
        }
        self.soften(lo, hi);
    }

    /// Water running down `count` times (0x509ae0), from anywhere, or near `at`.
    pub fn erode(&mut self, rand: &mut Rand, at: Option<(i32, i32)>, count: i32, strength: i32, lo: i32, hi: i32) {
        let n = self.n as i32;
        for _ in 0..count {
            let (x, y) = match at {
                Some((x, y)) => {
                    let a = within((rand.whole() & 7) + x - 4, n - 1);
                    (a, within((rand.whole() & 7) - y + n - 4, n - 1))
                }
                None => {
                    let a = rand.whole() % (n - 4) + 2;
                    (a, rand.whole() % (n - 4) + 2)
                }
            };
            let mut path = self.stream(rand, x, y, lo, hi);
            let last = path.len() as i32 - 1;
            if last <= 8 {
                continue;
            }
            // The bed is cut (0x509820), deepest half way, never below where the stream ends.
            let end = path[last as usize].2;
            let mut depth = 0x40;
            for (i, p) in path.iter_mut().enumerate().take(last as usize) {
                let half = (i as i32) < last / 2;
                let c = if half { (depth >> 6).min(0x100) } else { depth >> 6 };
                p.2 = (p.2 - (c << 5)).max(end);
                depth += if half { strength } else { -strength };
            }
            for _ in 0..2 {
                let h: Vec<i32> = path.iter().map(|p| p.2).collect();
                for (i, p) in path.iter_mut().enumerate() {
                    let a = (i + 1).min(last as usize);
                    p.2 = (h[a] + h[(a + 1).min(last as usize)] + 2 * h[i]) >> 2;
                }
            }
            self.lay(&path);
        }
    }

    /// A way down from `x`, `y` (0x5095e0).
    fn stream(&self, rand: &mut Rand, x: i32, y: i32, lo: i32, hi: i32) -> Vec<(i32, i32, i32)> {
        let n = self.n as i32;
        let h = |x: i32, y: i32| self.v[(y * n + x) as usize] as i32;
        let mut path = vec![(x, y, h(x, y))];
        let (mut dir, mut level) = (2usize, 0);
        loop {
            let (x, y, was) = path[path.len() - 1];
            // Clockwise from the right (0x509550), round the edges.
            let near: Vec<(i32, i32, i32)> = [(1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1), (0, -1), (1, -1)]
                .iter()
                .map(|(dx, dy)| {
                    // Taken as unsigned numbers there.
                    let (x, y) = (((x + dx) as u32 % n as u32) as i32, ((y + dy) as u32 % n as u32) as i32);
                    (x, y, h(x, y))
                })
                .collect();
            let mut best = near[dir].2;
            for (i, p) in near.iter().enumerate() {
                if i & 1 == 1 && rand.whole() >= 0x198c {
                    continue;
                }
                if p.2 < best {
                    best = p.2;
                    dir = i;
                }
            }
            if rand.whole() < 0xcc6 {
                dir = (dir + 1) & 7;
            } else if rand.whole() < 0xcc6 {
                dir = (dir + 7) & 7;
            }
            let p = near[dir];
            level += if p.2 == was { 1 } else { -1 };
            if path.len() > 0x140 || p.2 > was || level > 5 || p.2 > hi || p.2 <= lo {
                return path;
            }
            path.push(p);
        }
    }

    /// The stream's bed laid in the ground, and from its tenth step on the ground beside it drawn
    /// to it, up to three quarters of the way (0x5098c0).
    fn lay(&mut self, path: &[(i32, i32, i32)]) {
        let n = self.n as i32;
        let m = n - 1;
        for &(x, y, h) in path {
            self.v[(within(y, m) * n + within(x, m)) as usize] = h as u16;
        }
        if path.len() as i32 - 1 <= 0x14 {
            return;
        }
        for (i, &(x, y, h)) in path.iter().enumerate().skip(10) {
            let t = ((i - 10) as f64 * (1.0 / 54.0)).min(0.75);
            let mut draw = |x: i32, y: i32| {
                let v = &mut self.v[(y * n + x) as usize];
                *v = ((h - *v as i32) as f64 * t + *v as f64) as i32 as u16;
            };
            let (mut y, mut x) = (within(y, m), within(x + 1, m));
            draw(x, y);
            x = within(x - 2, m);
            draw(x, y);
            x = within(x + 1, m);
            y = within(y + 1, m);
            draw(x, y);
            y = within(y - 2, m);
            draw(x, y);
        }
    }

    /// Slope Noise (0x507050): as much as the ground about it is steep (0x506e20).
    pub fn slope_noise(&mut self, rand: &mut Rand, lo: i32, hi: i32) {
        let n = self.n;
        let h = |x: usize, y: usize| self.v[y * n + x] as i32;
        let mut steep = Heights::flat(n);
        for y in 0..n {
            let (y1, y2) = (y.saturating_sub(1), (y + 1).min(n - 1));
            for x in 0..n {
                let (x1, x2) = (x.saturating_sub(1), (x + 1).min(n - 1));
                let s = (h(x1, y) - h(x2, y)).abs() + (h(x, y1) - h(x, y2)).abs() + (h(x1, y1) - h(x2, y2)).abs() + (h(x1, y2) - h(x2, y1)).abs();
                steep.v[y * n + x] = s as u16;
            }
        }
        steep.soften(lo, hi);
        for (v, s) in self.v.iter_mut().zip(&steep.v) {
            let s = *s as i32;
            let d = ((rand.unit() * (2 * s) as f64 + 0.5 - s as f64) * 4096.0 * TO_ONE) as i32;
            *v = cap(*v as i32 + d);
        }
    }

    /// Height Noise (0x506f90): as much as the ground is high.
    pub fn height_noise(&mut self, rand: &mut Rand) {
        for v in &mut self.v {
            let d = ((rand.unit() * (*v >> 1) as f64 + 0.5) * 1280.0 * TO_ONE) as i32;
            *v = cap(*v as i32 + d);
        }
    }

    /// Spikes (0x506a30): one in each three by three (0x506470), on flat ground (0x506570).
    pub fn spikes(&mut self, rand: &mut Rand) {
        let n = self.n;
        let mut s = Heights::flat(n);
        if n > 7 {
            let count = (n - 5) / 3;
            for row in 0..count {
                for k in 0..count {
                    let r = rand.signed();
                    let h: i32 = if r > 0x6d60 { 0xffff } else if r > 0x3e80 { 0xf7ff } else { 0 };
                    let at = n + 1 + row * 3 * n + k * 3 + (r.max(0) % 3) as usize;
                    s.v[at] = h as u16;
                    for p in [at + 1, at - 1, at + n, at - n] {
                        s.v[p] = (h / 2) as u16;
                    }
                }
            }
        }
        for y in 0..n - 1 {
            for x in 0..n - 1 {
                let at = y * n + x;
                let v = self.v[at] as i32;
                let bend = (self.v[at + 1] as i32 - 2 * v + self.v[at + n] as i32).abs();
                let up = if bend < 0x400 { s.v[at] as i32 * 0x4000 / 0xffff } else { 0 };
                s.v[at] = cap(v + up);
            }
        }
        self.v = s.v;
    }

    /// Mounds (0x506c20): lumps from 64 across to the full size, half as high each time.
    pub fn mounds(&mut self, rand: &mut Rand, lo: i32, hi: i32) {
        let size = self.n;
        if size <= 0x40 {
            return self.lumps(rand, 0.5, lo, hi);
        }
        let (mut n, mut high) = (0x40, 0.5);
        while n <= size {
            self.resize(n);
            self.lumps(rand, high, lo, hi);
            high *= 0.5;
            n *= 2;
        }
    }

    /// 0x506af0, with 0x506300's lumps.
    fn lumps(&mut self, rand: &mut Rand, high: f64, lo: i32, hi: i32) {
        let n = self.n;
        let mut s = Heights::flat(n);
        if n > 10 {
            let count = (n - 8) / 3;
            for row in 0..count {
                for k in 0..count {
                    let r = rand.signed();
                    if r <= 0x3e80 {
                        continue;
                    }
                    let h = (if r > 0x6d60 { 0xffff } else { 0x200 } - r % 0x200) as u16;
                    let m = (r % 3) as usize;
                    let at = 5 * n + 5 + row * 3 * n + k * 3 + m + if m == 1 { n } else { 0 };
                    let mut put = |i: usize| s.v[i] = h;
                    (at - 1..=at + 1).for_each(&mut put);
                    [at + n, at + n + 1, at - n].into_iter().for_each(&mut put);
                    match m {
                        1 => [at + 2, at - n + 1].into_iter().for_each(&mut put),
                        2 => put(at + n - 1),
                        _ => put(at - n - 1),
                    }
                }
            }
        }
        s.soften(lo, hi);
        for (a, v) in s.v.iter_mut().zip(&self.v) {
            *a = ((*a as f64 * high) as i32 as u16).max(*v);
        }
        s.spread(rand, self);
    }

    /// Each of `to` the highest of a corner of four of `self`, a little lower (0x506680). What it
    /// makes for a column goes into the one before, and the last two are left.
    fn spread(&self, rand: &mut Rand, to: &mut Heights) {
        let n = self.n;
        for y in 1..n - 1 {
            for x in 1..n - 1 {
                let at = y * n + x;
                let h = |i: usize| self.v[i] as i32;
                let r = rand.signed();
                let (side, over) = if r < -16000 {
                    (h(at - n - 1).max(h(at - 1)), h(at - n))
                } else if r < 0 {
                    (h(at - n + 1).max(h(at + 1)), h(at - n))
                } else if r <= 16000 {
                    (h(at - 1).max(h(at + n - 1)), h(at + n))
                } else {
                    (h(at + 1).max(h(at + n + 1)), h(at + n))
                };
                to.v[at - 1] = (side.max(over).max(h(at)) - 12).max(0) as u16;
            }
        }
    }

    /// Subplateaus (0x506830).
    pub fn subplateaus(&mut self, rand: &mut Rand, lo: i32, hi: i32) {
        let mut other = self.clone();
        for _ in 0..2 {
            self.spread(rand, &mut other);
            let from = other.clone();
            from.spread(rand, self);
        }
        self.soften(lo, hi);
    }

    /// Subcontours (0x506910): cut to 0 where it is steep (0x5061e0), softened, and two fifths of
    /// the ground put back.
    pub fn subcontours(&mut self, lo: i32, hi: i32) {
        let n = self.n;
        let h = |x: usize, y: usize| self.v[y * n + x] as i32;
        let mut s = self.clone();
        for y in 0..n {
            for x in 0..n {
                let steep = x > 0 && x < n - 1 && (h(x + 1, y) - h(x - 1, y)).abs() > 0x3c0 || y > 0 && y < n - 1 && (h(x, y + 1) - h(x, y - 1)).abs() > 0x3c0;
                if steep {
                    s.v[y * n + x] = 0;
                }
            }
        }
        s.soften(lo, hi);
        for (v, s) in self.v.iter_mut().zip(&s.v) {
            *v = ((*v as i32 - *s as i32) * 40 / 100 + *s as i32) as u16;
        }
    }

    /// Sawtooth (0x506cd0): sixteen slanting saws over each other.
    pub fn sawtooth(&mut self, rand: &mut Rand) {
        let n = self.n;
        for _ in 0..16 {
            let (a, b, c) = (rand.whole(), rand.whole(), rand.whole());
            for y in 0..n {
                let mut t = c.wrapping_mul(a).wrapping_add(b.wrapping_mul(y as i32));
                for v in &mut self.v[y * n..(y + 1) * n] {
                    *v = cap(*v as i32 + ((t / n as i32 % 0x7fff - 0x3fff) >> 1));
                    t = t.wrapping_add(a);
                }
            }
        }
    }

    /// The nine heights about each by a table of nine (0x5073e0), `self` as before. Its sides of
    /// 8 to 1024 are powers of two: others are left.
    fn kernel(&self, k: [i32; 9], shift: u32) -> Heights {
        let n = self.n;
        let mut out = self.clone();
        for y in 0..n {
            let rows = [y.saturating_sub(1), y, (y + 1).min(n - 1)];
            for x in 1..n - 1 {
                let s: i32 = (0..9).map(|i| self.v[rows[i / 3] * n + x + i % 3 - 1] as i32 * k[i]).sum();
                out.v[y * n + x] = cap(s >> shift);
            }
        }
        out
    }

    /// The Filtering tab's curve on the heights (0x505510): 1 each height by what the curve has
    /// for it; 5 and 6 halfway to the curve laid from the first row to the last, or along each
    /// row, where that is higher; 7 and 8 half of it added so.
    pub fn curve(&mut self, t: &[u16; 128], mode: i32, lo: i32, hi: i32) {
        let n = self.n;
        if mode == 1 {
            for v in &mut self.v {
                if (lo..=hi).contains(&(*v as i32)) {
                    *v = t[((*v as f64 * TO_ONE * 127.0) as usize).min(127)];
                }
            }
            return;
        }
        let along: Vec<i32> = (0..n)
            .map(|i| {
                let p = i as f64 / n as f64 * if mode == 5 { 128.0 } else { 127.0 };
                let k = if mode == 5 { p as usize } else { (p + 0.5) as usize };
                let (a, b) = (t[k] as i32, t[(k + 1).min(127)] as i32);
                (a + ((b - a) as f64 * (p - k as f64)) as i32).max(0)
            })
            .collect();
        for (i, v) in self.v.iter_mut().enumerate() {
            let (c, h) = (along[if mode == 5 || mode == 7 { i / n } else { i % n }], *v as i32);
            *v = if mode < 7 { ((c.max(h) + h) / 2) as u16 } else { cap(h + c / 2) };
        }
    }

    /// What a press on one of the buttons that go by a number makes (0x5073e0).
    pub fn plain(&self, op: Plain) -> Heights {
        if !self.n.is_power_of_two() || !(8..=1024).contains(&self.n) {
            return self.clone();
        }
        let all = |v: u16| Heights { n: self.n, v: vec![v; self.v.len()] };
        match op {
            Plain::Smooth => self.kernel([30, 30, 30, 30, 20, 30, 30, 30, 30], 8),
            Plain::Sharpen => self.kernel([-378, -378, -378, -378, 3286, -378, -378, -378, -378], 8),
            Plain::Relief => self.kernel([0x91a, 0x102, -0x47b, 0x39c, -0x117a, 0x39d, 0x47b, 0x102, 0x91a], 11),
            Plain::Raise => all(0xffff),
            Plain::Zero => all(0),
            Plain::Invert => {
                let mut o = self.clone();
                o.invert();
                o
            }
            Plain::Equalize => {
                let mut o = self.clone();
                o.normalize();
                o
            }
            // 0x505510, mode 3, over the whole range.
            Plain::Gaussian => {
                let (n, half) = (self.n as i32, self.n as i32 / 2);
                let k = 6.4 / (n * n) as f64;
                let mut o = self.clone();
                for (i, v) in o.v.iter_mut().enumerate() {
                    let (y, x) = (i as i32 / n - half, i as i32 % n - half);
                    *v = ((-(x * x + y * y) as f64 * k).exp() * *v as f64) as i32 as u16;
                }
                o
            }
        }
    }

    /// The tools that take their amount from the pointer (0x507830): `dx` and `dy` pixels from
    /// the press.
    pub fn shaped(&self, rand: &mut Rand, op: Shaped, dx: i32, dy: i32) -> Heights {
        let n = self.n as i32;
        let mut out = self.clone();
        if !self.n.is_power_of_two() || !(8..=1024).contains(&n) {
            return out;
        }
        let shift = n.trailing_zeros() - 1;
        let half = n / 2;
        use Shaped::*;
        // The middle, the reach, and the pull.
        let (cx, cy, reach, pull) = match op {
            RoundEdges => (half, half, half, 2 * dx),
            RaiseEdges | SquareEdges => (half, half, half, 4 * dx),
            BlobMaker => (dx + half, half - dy, half - dx, 0),
            BubbleRidge => (dx + half, half - dy, half, 0),
            _ => {
                let (cx, cy) = (dx + half, half - dy);
                (cx, cy, cx.min(n - cx).min(cy.min(n - cy)), 0)
            }
        };
        let clip = |v: i32| v.max(0).min(reach);
        let steps = dx.abs().max(1);
        let noise = dx.abs() << 4;
        for y in 0..n {
            let ay = (y - cy).abs();
            for x in 0..n {
                let ax = (x - cx).abs();
                let at = (y * n + x) as usize;
                let v = out.v[at] as i32;
                // Towards the top by `m` of half the size, and down to it.
                let up = |m: i32| cap(v + ((0xffff - v).wrapping_mul(m) >> shift));
                let down = |m: i32| cap(v.wrapping_mul(m) >> shift);
                out.v[at] = match op {
                    RoundEdges => {
                        let d = clip((ax * ax + ay * ay).wrapping_mul(half) / (half * half));
                        down(clip((reach - d) * (reach + pull) >> shift))
                    }
                    RaiseEdges => up(clip(clip(ax.max(ay)) * pull >> shift)),
                    SquareEdges => down(clip((reach - clip(ax.max(ay))) * (reach - pull) >> shift)),
                    BlobMaker | BubbleRidge => up(reach - clip(root(ax * ax + ay * ay))),
                    Mosaic => self.v[((y / steps * steps) * n + x / steps * steps) as usize],
                    BasicNoise => within((rand.unit() * (2 * noise) as f64 + 0.5 - noise as f64 + v as f64) as i32, 0xffff) as u16,
                    Posterize => {
                        let d = noise.max(1);
                        cap(v / d * d)
                    }
                    CrossRidge => up(clip(ax.min(ay))),
                    CrossRidge2 => up(reach - clip(ax.min(ay))),
                };
            }
        }
        out
    }

    /// `from` to `to` by `amount` 256ths, where `from` is in the bracket (0x5094c0).
    pub fn blend(from: &Heights, to: &Heights, amount: i32, lo: i32, hi: i32) -> Heights {
        let v = from.v.iter().zip(&to.v).map(|(a, b)| {
            let v = *a as i32;
            if v < lo || v > hi { *a } else { cap(((*b as i32 - v).wrapping_mul(amount) >> 8) + v) }
        });
        Heights { n: from.n, v: v.collect() }
    }
}

/// The whole root below, as the loop at 0x507bd8 counts up to it.
fn root(v: i32) -> i32 {
    let mut r = (v as f64).sqrt() as i32;
    while r * r > v {
        r -= 1;
    }
    while (r + 1) * (r + 1) <= v {
        r += 1;
    }
    r
}

/// 0x5073e0's numbers: 1, 2, 3, 5, 6, 8, 9, 10 (0x4e3d80's callers; 4 fills with 65535).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Plain {
    Smooth,
    Sharpen,
    Relief,
    Raise,
    Zero,
    Invert,
    Equalize,
    Gaussian,
}

/// 0x507830's numbers, 0 to 9.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shaped {
    RoundEdges,
    RaiseEdges,
    SquareEdges,
    BlobMaker,
    BubbleRidge,
    Mosaic,
    BasicNoise,
    Posterize,
    CrossRidge,
    CrossRidge2,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ramp(n: usize) -> Heights {
        Heights { n, v: (0..n * n).map(|i| ((i % n) * 65535 / (n - 1)) as u16).collect() }
    }

    #[test]
    fn rand_is_the_c_library_s() {
        // MSVCRT's first numbers from state 1.
        let mut r = Rand(1);
        assert_eq!([r.next(), r.next(), r.next(), r.next()], [41, 18467, 6334, 26500]);
    }

    #[test]
    fn invert_twice_is_nothing() {
        let h = ramp(16);
        assert_ne!(h.plain(Plain::Invert), h);
        assert_eq!(h.plain(Plain::Invert).plain(Plain::Invert), h);
        assert!(h.plain(Plain::Zero).v.iter().all(|&v| v == 0));
    }

    #[test]
    fn blend_by_nothing_and_by_all() {
        let (a, b) = (ramp(16), Heights::flat(16));
        assert_eq!(Heights::blend(&a, &b, 0, 0, 0xffff), a);
        let all = Heights::blend(&a, &b, 256, 0, 0xffff);
        assert!(all.v.iter().zip(&b.v).all(|(x, y)| x.abs_diff(*y) <= 1), "{:?}", &all.v[..16]);
    }

    #[test]
    fn tools_leave_what_is_outside_the_bracket() {
        let h = ramp(32);
        let (lo, hi) = (0x4000, 0xc000);
        let mut t = h.clone();
        t.soften(lo, hi);
        for (a, b) in h.v.iter().zip(&t.v).filter(|(a, _)| (**a as i32) < lo || **a as i32 > hi) {
            assert_eq!(a, b);
        }
    }

    #[test]
    fn a_new_side_keeps_the_ends() {
        let mut h = ramp(64);
        h.resize(128);
        assert_eq!((h.n, h.v.len(), h.v[0]), (128, 128 * 128, 0));
        assert!(h.v[127] > 0xf000);
        h.resize(32);
        assert_eq!((h.n, h.v.len()), (32, 32 * 32));
    }
}
