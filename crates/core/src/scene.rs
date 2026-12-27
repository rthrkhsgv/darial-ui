//! The weather as a small moving picture: what is painted once and how it moves. Nothing is painted anew while it moves, so
//! whoever shows it can leave the moving to the graphics card. All sizes are physical pixels.
use crate::feeds::Sky;

/// Premultiplied BGRA.
#[derive(Clone, PartialEq)]
pub struct Pic {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u8>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Prop {
    X,
    Y,
    Opacity,
    /// In degrees, around the middle of the picture.
    Turn,
}
/// Goes through its values in a straight line from one to the next, and starts over after `secs`.
#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    pub prop: Prop,
    pub secs: f32,
    /// When, from 0 to 1, and what.
    pub keys: Vec<(f32, f32)>,
}
pub struct Piece {
    pub pic: Pic,
    pub at: (f32, f32),
    pub opacity: f32,
    pub tracks: Vec<Track>,
}
/// What a scene is made from. As long as it stays the same, so does the scene.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub sky: Sky,
    pub day: bool,
    /// Tens of kilometres per hour.
    pub wind: u8,
    pub w: u32,
    pub h: u32,
    /// Pixels in a unit of the interface.
    pub k: f32,
}
impl Look {
    pub fn new(sky: Sky, day: bool, wind: f32, (w, h): (f32, f32), k: f32) -> Look {
        Look { sky, day, wind: (wind / 10.0).round().clamp(0.0, 8.0) as u8, w: (w * k).ceil().max(1.0) as u32, h: (h * k).ceil().max(1.0) as u32, k }
    }
}
/// The part of the height at the bottom where a scene melts into what is below it.
pub const MELT: f32 = 0.34;

type Rgb = [f32; 3];
const fn hex(v: u32) -> Rgb {
    [(v >> 16 & 255) as f32 / 255.0, (v >> 8 & 255) as f32 / 255.0, (v & 255) as f32 / 255.0]
}
fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}
/// 0 below `a`, 1 above `b`, soft in between.
fn soft(a: f32, b: f32, v: f32) -> f32 {
    let t = ((v - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl Pic {
    fn new(w: f32, h: f32) -> Pic {
        let (w, h) = (w.ceil().max(1.0) as usize, h.ceil().max(1.0) as usize);
        Pic { w, h, px: vec![0; w * h * 4] }
    }
    /// Every pixel from its middle: a colour and how much of it.
    fn of(w: f32, h: f32, f: impl Fn(f32, f32) -> (Rgb, f32)) -> Pic {
        let mut p = Pic::new(w, h);
        for y in 0..p.h {
            for x in 0..p.w {
                let (c, a) = f(x as f32 + 0.5, y as f32 + 0.5);
                p.put(x, y, c, a);
            }
        }
        p
    }
    /// Lay a colour over what is there.
    fn put(&mut self, x: usize, y: usize, c: Rgb, a: f32) {
        let a = a.clamp(0.0, 1.0);
        if a <= 0.0 {
            return;
        }
        let i = (y * self.w + x) * 4;
        for (o, v) in self.px[i..i + 4].iter_mut().zip([c[2], c[1], c[0], 1.0]) {
            *o = (v * a * 255.0 + *o as f32 * (1.0 - a)).round() as u8;
        }
    }
    /// A stroke with round ends that gets fainter towards its start.
    fn stroke(&mut self, a: (f32, f32), b: (f32, f32), wide: f32, c: Rgb, from: f32, to: f32) {
        let r = wide / 2.0;
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let long = (dx * dx + dy * dy).max(1e-6);
        let (x0, x1) = (a.0.min(b.0) - r - 1.0, a.0.max(b.0) + r + 1.0);
        let (y0, y1) = (a.1.min(b.1) - r - 1.0, a.1.max(b.1) + r + 1.0);
        for y in y0.max(0.0) as usize..(y1.max(0.0).ceil() as usize).min(self.h) {
            for x in x0.max(0.0) as usize..(x1.max(0.0).ceil() as usize).min(self.w) {
                let (px, py) = (x as f32 + 0.5 - a.0, y as f32 + 0.5 - a.1);
                let t = ((px * dx + py * dy) / long).clamp(0.0, 1.0);
                let d = (px - dx * t).hypot(py - dy * t);
                self.put(x, y, c, (r + 0.5 - d).clamp(0.0, 1.0) * (from + (to - from) * t));
            }
        }
    }
    fn dot(&mut self, x: f32, y: f32, r: f32, c: Rgb, a: f32, blur: f32) {
        let far = r + blur + 1.0;
        for py in (y - far).max(0.0) as usize..((y + far).max(0.0).ceil() as usize).min(self.h) {
            for px in (x - far).max(0.0) as usize..((x + far).max(0.0).ceil() as usize).min(self.w) {
                let d = (px as f32 + 0.5 - x).hypot(py as f32 + 0.5 - y);
                self.put(px, py, c, a * (1.0 - soft(r - blur - 0.5, r + blur + 0.5, d)));
            }
        }
    }
}

/// The same numbers every time, so a scene always looks the same.
struct Dice(u32);
impl Dice {
    fn roll(&mut self, a: f32, b: f32) -> f32 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        a + (b - a) * ((self.0 >> 8) as f32 / (1 << 24) as f32)
    }
}

/// From `a` to `b` and at once back to `a`; `phase`: how far it is at the beginning.
fn round(prop: Prop, a: f32, b: f32, secs: f32, phase: f32) -> Track {
    let p = phase.clamp(0.0, 0.998);
    let here = a + (b - a) * p;
    let keys = if p < 0.002 { vec![(0.0, a), (1.0, b)] } else { vec![(0.0, here), (1.0 - p - 0.0005, b), (1.0 - p, a), (1.0, here)] };
    Track { prop, secs, keys }
}
/// To and fro like a pendulum.
fn swing(prop: Prop, a: f32, b: f32, secs: f32, phase: f32) -> Track {
    const N: usize = 16;
    let at = |i: usize| (a + b) / 2.0 + (b - a) / 2.0 * ((i as f32 / N as f32 + phase) * std::f32::consts::TAU).sin();
    Track { prop, secs, keys: (0..=N).map(|i| (i as f32 / N as f32, at(i % N))).collect() }
}

fn ground(l: &Look) -> Piece {
    let (top, low) = match (l.sky, l.day) {
        (Sky::Clear, true) => (0x1a57b8, 0x4c93e0),
        (Sky::Clear, false) => (0x090f2c, 0x27336f),
        (Sky::Partly, true) => (0x255ba6, 0x5a90c8),
        (Sky::Partly, false) => (0x0d1433, 0x2d3766),
        (Sky::Cloudy, true) => (0x47586f, 0x74879d),
        (Sky::Cloudy, false) => (0x191f2d, 0x384257),
        (Sky::Fog, true) => (0x5d6975, 0x87929d),
        (Sky::Fog, false) => (0x20252c, 0x454c55),
        (Sky::Rain, true) => (0x28384f, 0x4c6482),
        (Sky::Rain, false) => (0x10182a, 0x2b3a52),
        (Sky::Snow, true) => (0x4f688a, 0x829cba),
        (Sky::Snow, false) => (0x18233c, 0x3d5172),
        (Sky::Storm, true) => (0x1b2033, 0x3c4663),
        (Sky::Storm, false) => (0x0c0f1c, 0x272d45),
    };
    let (top, low, h) = (hex(top), hex(low), l.h as f32);
    // Neighbours differ by less than a step of colour: without a grain one would see stripes.
    let grain = |x: f32, y: f32| ((x * 12.9898 + y * 78.233).sin() * 43758.547).fract().abs() - 0.5;
    let pic = Pic::of(l.w as f32, h, |x, y| {
        let c = mix(top, low, (y / h).powf(0.9)).map(|v| v + grain(x, y) / 255.0);
        (c, melt(y / h))
    });
    Piece { pic, at: (0.0, 0.0), opacity: 1.0, tracks: vec![] }
}
/// How much of a scene is left at that part of its height.
pub fn melt(y: f32) -> f32 {
    1.0 - soft(1.0 - MELT, 1.0, y)
}

/// A flat cloud with soft edges, lit from above.
fn cloud(w: f32, seed: u32, top: Rgb, low: Rgb, a: f32, blur: f32) -> Pic {
    let h = w * 0.60;
    let mut d = Dice(seed);
    // Round heads on a flat base, the large ones in the middle.
    let mut heads: Vec<(f32, f32, f32)> = vec![];
    for (x, r) in [(0.19, 0.13), (0.36, 0.20), (0.57, 0.235), (0.77, 0.16), (0.88, 0.10)] {
        let r = r * d.roll(0.92, 1.08) * w;
        heads.push((x * w + d.roll(-0.02, 0.02) * w, (h - 0.03 * w - blur) - r - d.roll(0.0, 0.035) * w, r));
    }
    let (base, q) = (h - 0.03 * w - blur, w * 0.105);
    Pic::of(w, h, |x, y| {
        // Distance to the outline: inside it is negative.
        let mut e = f32::MAX;
        for (cx, cy, r) in &heads {
            e = e.min((x - cx).hypot(y - cy) - r);
        }
        // The base is a bar with round ends.
        let (bx, by) = ((x - x.clamp(w * 0.06 + q, w * 0.98 - q)).abs(), y - (base - q));
        e = e.min(bx.hypot(by) - q);
        // Under the heads and above the base there is no hole.
        if y > h * 0.5 && y < base - q && x > w * 0.2 && x < w * 0.86 {
            e = e.min(-1.0);
        }
        let edge = 1.0 - soft(-blur, blur, e);
        let lit = soft(0.05, 1.0, y / base);
        (mix(top, low, lit), edge * a)
    })
}
struct Drift {
    y: f32,
    w: f32,
    /// Seconds from one side to the other in a light breeze.
    secs: f32,
    phase: f32,
    a: f32,
    blur: f32,
}
fn clouds(l: &Look, out: &mut Vec<Piece>, top: u32, low: u32, all: &[Drift]) {
    let k = l.k;
    let fast = 0.75 + l.wind as f32 * 0.35;
    for (n, c) in all.iter().enumerate() {
        let pic = cloud(c.w * k, 77 + n as u32 * 131, hex(top), hex(low), c.a, c.blur * k);
        let (from, to) = (-(pic.w as f32) - 4.0, l.w as f32 + 4.0);
        let x = round(Prop::X, from, to, c.secs / fast, c.phase);
        // It breathes a little on its way.
        let y = swing(Prop::Y, (c.y - 1.5) * k, (c.y + 1.5) * k, 9.0 + n as f32 * 1.7, c.phase);
        out.push(Piece { pic, at: (x.keys[0].1, c.y * k), opacity: 1.0, tracks: vec![x, y] });
    }
}

const SUN: (f32, f32) = (0.76, 62.0);
fn sun(l: &Look, out: &mut Vec<Piece>) {
    let k = l.k;
    let (cx, cy) = (SUN.0 * l.w as f32, SUN.1 * k);
    let mut add = |r: f32, tracks: Vec<Track>, f: &dyn Fn(f32, f32, f32) -> (Rgb, f32)| {
        let r = r * k;
        let pic = Pic::of(r * 2.0, r * 2.0, |x, y| f((x - r) / r, (y - r) / r, ((x - r).hypot(y - r)) / r));
        let half = pic.w as f32 / 2.0;
        out.push(Piece { pic, at: (cx - half, cy - half), opacity: 1.0, tracks });
    };
    let warm = hex(0xffd873);
    add(150.0, vec![swing(Prop::Opacity, 0.72, 1.0, 7.0, 0.0)], &|_, _, d| (warm, 0.50 * (1.0 - d).clamp(0.0, 1.0).powf(2.4)));
    let rays = |n: f32, sharp: f32| {
        move |x: f32, y: f32, d: f32| {
            let ray = (y.atan2(x) * n / 2.0).cos().abs().powf(sharp);
            (hex(0xffe9ab), 0.34 * ray * soft(0.22, 0.36, d) * (1.0 - soft(0.36, 1.0, d)))
        }
    };
    add(92.0, vec![round(Prop::Turn, 0.0, 360.0, 80.0, 0.0)], &rays(12.0, 9.0));
    add(74.0, vec![round(Prop::Turn, 360.0, 0.0, 120.0, 0.0), swing(Prop::Opacity, 0.35, 1.0, 5.0, 0.3)], &rays(9.0, 14.0));
    let edge = 1.0 / (27.0 * k);
    add(27.0, vec![], &|x, y, d| (mix(hex(0xfff6d2), hex(0xffc83d), soft(0.0, 1.35, (x + 0.35).hypot(y + 0.4))), 1.0 - soft(1.0 - 2.5 * edge, 1.0, d)));
}
fn moon(l: &Look, out: &mut Vec<Piece>) {
    let k = l.k;
    let (cx, cy) = (SUN.0 * l.w as f32, SUN.1 * k);
    let r = 110.0 * k;
    let pic = Pic::of(r * 2.0, r * 2.0, |x, y| (hex(0xbfd0ff), 0.34 * (1.0 - (x - r).hypot(y - r) / r).clamp(0.0, 1.0).powf(2.6)));
    let half = pic.w as f32 / 2.0;
    out.push(Piece { pic, at: (cx - half, cy - half), opacity: 1.0, tracks: vec![swing(Prop::Opacity, 0.70, 1.0, 8.0, 0.0)] });
    let r = 24.0 * k;
    let marks = [(-0.30, -0.25, 0.20), (0.28, 0.10, 0.15), (-0.12, 0.42, 0.13), (0.10, -0.52, 0.10), (-0.55, 0.18, 0.09)];
    let pic = Pic::of(r * 2.0, r * 2.0, |x, y| {
        let (x, y) = ((x - r) / r, (y - r) / r);
        let mut c = mix(hex(0xfdfdff), hex(0xc9d4f2), soft(0.2, 1.7, (x + 0.5).hypot(y + 0.5)));
        for (mx, my, mr) in marks {
            c = mix(c, hex(0xaab8dd), 0.55 * (1.0 - soft(mr * 0.75, mr, (x - mx).hypot(y - my))));
        }
        (c, 1.0 - soft(1.0 - 2.5 / r, 1.0, x.hypot(y)))
    });
    let half = pic.w as f32 / 2.0;
    out.push(Piece { pic, at: (cx - half, cy - half), opacity: 1.0, tracks: vec![] });
}
fn stars(l: &Look, out: &mut Vec<Piece>, few: bool) {
    let (w, h, k) = (l.w as f32, l.h as f32 * 0.72, l.k);
    let mut d = Dice(4021);
    for n in 0..3 {
        let mut pic = Pic::new(w, h);
        for _ in 0..if few { 9 } else { 20 } {
            let (x, y, big) = (d.roll(0.0, w), d.roll(0.0, h), d.roll(0.0, 1.0).powi(3));
            pic.dot(x, y, (0.55 + 0.75 * big) * k, hex(0xeaf0ff), 0.45 + 0.55 * big, 0.35 * k);
        }
        out.push(Piece { pic, at: (0.0, 0.0), opacity: 1.0, tracks: vec![swing(Prop::Opacity, 0.25, 1.0, 3.1 + n as f32 * 1.3, n as f32 * 0.33)] });
    }
    if few {
        return;
    }
    // Now and then one falls.
    let (tw, th) = (74.0 * k, 26.0 * k);
    let mut pic = Pic::new(tw, th);
    pic.stroke((tw - 3.0 * k, 3.0 * k), (3.0 * k, th - 3.0 * k), 1.5 * k, hex(0xffffff), 0.0, 1.0);
    let (x, y) = (0.72 * w, 4.0 * k);
    const T: f32 = 0.055;
    let track = |prop, a: f32, b: f32| Track { prop, secs: 13.0, keys: vec![(0.0, a), (0.45, a), (0.45 + T, b), (1.0, b)] };
    let light = Track { prop: Prop::Opacity, secs: 13.0, keys: vec![(0.0, 0.0), (0.45, 0.0), (0.45 + T * 0.3, 1.0), (0.45 + T, 0.0), (1.0, 0.0)] };
    out.push(Piece { pic, at: (x, y), opacity: 0.0, tracks: vec![track(Prop::X, x, x - 230.0 * k), track(Prop::Y, y, y + 81.0 * k), light] });
}

/// A curtain of things that fall. Its pattern repeats along the way they go and nowhere else, so its end is its beginning.
/// `n`: how many there are in a piece as large as the scene.
fn curtain(l: &Look, slant: f32, tall: f32, n: usize, seed: u32, draw: &mut dyn FnMut(&mut Pic, f32, f32, &mut Dice)) -> (Pic, f32, f32) {
    let (over, tall) = ((slant * l.k).round(), (tall * l.k).round());
    let mut pic = Pic::new(l.w as f32 + over.abs(), l.h as f32 + tall);
    let mut d = Dice(seed);
    let rows = (pic.h as f32 / tall).ceil() as i32 + 1;
    // One round further down it is that much further to the left.
    let from = -over * 2.0;
    let wide = pic.w as f32 + over * (rows + 2) as f32;
    let n = (n as f32 * wide / l.w as f32 * tall / l.h as f32).round() as usize;
    for _ in 0..n {
        let (x, y) = (from + d.roll(0.0, wide), d.roll(0.0, tall));
        let same = d.0;
        for row in -1..rows {
            // Every copy has the same size and light.
            d.0 = same;
            draw(&mut pic, x - over * row as f32, y + row as f32 * tall, &mut d);
        }
    }
    (pic, over, tall)
}
fn rain(l: &Look, out: &mut Vec<Piece>, heavy: bool) {
    let k = l.k;
    // The way to the side during one round. In a strong wind it falls aslant.
    let lean = 18.0 + l.wind as f32 * 17.0;
    let more = if heavy { 1.5 } else { 1.0 };
    for (i, (n, long, wide, a, secs)) in [(120.0, 9.0, 0.8, 0.34, 0.95), (62.0, 14.0, 1.1, 0.50, 0.68), (26.0, 20.0, 1.5, 0.66, 0.50)].into_iter().enumerate() {
        let tall = 230.0;
        let slant = lean * (0.85 + 0.15 * i as f32);
        let to = (slant / tall * long * k, long * k);
        let (pic, over, tall) = curtain(l, slant, tall, (n * more) as usize, 900 + i as u32, &mut |p, x, y, d| {
            let a = a * d.roll(0.6, 1.0);
            // It leans to the left while it falls.
            p.stroke((x + to.0, y), (x, y + to.1), wide * k, hex(0xcfe2ff), 0.0, a);
        });
        let secs = secs / if heavy { 1.15 } else { 1.0 };
        out.push(Piece { pic, at: (0.0, -tall), opacity: 1.0, tracks: vec![round(Prop::X, 0.0, -over, secs, 0.0), round(Prop::Y, -tall, 0.0, secs, 0.0)] });
    }
}
fn snow(l: &Look, out: &mut Vec<Piece>) {
    let k = l.k;
    for (i, (n, r, a, secs)) in [(90, 1.0, 0.55, 15.0), (44, 1.7, 0.78, 10.5), (17, 2.6, 0.95, 7.5)].into_iter().enumerate() {
        let (pic, over, tall) = curtain(l, 60.0 + l.wind as f32 * 22.0, 230.0, n, 300 + i as u32, &mut |p, x, y, d| {
            let r = r * d.roll(0.7, 1.2) * k;
            p.dot(x, y, r, hex(0xffffff), a * d.roll(0.7, 1.0), r * 0.35);
        });
        // Two movements to the side in one: with the wind, and swaying.
        const N: usize = 24;
        let sway = 7.0 * k;
        let at = |t: f32| -over * t + sway * (t * std::f32::consts::TAU * 2.0).sin();
        // Swaying must not show the edge of the curtain.
        let keys = (0..=N).map(|i| i as f32 / N as f32).map(|t| (t, at(t).clamp(-over, 0.0))).collect();
        out.push(Piece { pic, at: (0.0, -tall), opacity: 1.0, tracks: vec![Track { prop: Prop::X, secs, keys }, round(Prop::Y, -tall, 0.0, secs, 0.0)] });
    }
}
fn fog(l: &Look, out: &mut Vec<Piece>) {
    let (w, k) = (l.w as f32, l.k);
    for (n, (y, h, a, secs)) in [(-8.0, 64.0, 0.30, 52.0), (26.0, 58.0, 0.34, 36.0), (56.0, 70.0, 0.42, 44.0), (92.0, 74.0, 0.40, 31.0)].into_iter().enumerate() {
        // Twice as wide as the scene and the same in both halves, so it can go on for ever.
        let one = w.ceil();
        let turn = std::f32::consts::TAU / one;
        let ph = n as f32 * 1.7;
        let pic = Pic::of(one * 2.0, h * k, |x, y| {
            let hills = 0.62 + 0.26 * (x * turn + ph).sin() + 0.14 * (x * turn * 2.0 - ph * 2.0).sin();
            // The bank rises and sinks along its way.
            let bow = 0.10 * (x * turn + ph * 3.0).sin() + 0.05 * (x * turn * 3.0 + ph).sin();
            let v = ((y / (h * k) - 0.5 - bow) / 0.36).abs();
            (hex(0xe8edf2), a * hills.clamp(0.0, 1.0) * (1.0 - soft(0.0, 1.0, v)))
        });
        let (a, b) = if n % 2 == 0 { (0.0, -one) } else { (-one, 0.0) };
        let secs = secs / (0.8 + l.wind as f32 * 0.3);
        out.push(Piece { pic, at: (a, y * k), opacity: 1.0, tracks: vec![round(Prop::X, a, b, secs, 0.0)] });
    }
}
fn lightning(l: &Look, out: &mut Vec<Piece>) {
    let k = l.k;
    for (n, (x, secs, at)) in [(0.70, 7.0, 0.30), (0.40, 11.0, 0.72)].into_iter().enumerate() {
        let flash = |high: f32| Track {
            prop: Prop::Opacity,
            secs,
            keys: vec![(0.0, 0.0), (at, 0.0), (at + 0.05 / secs, high), (at + 0.13 / secs, high * 0.15), (at + 0.20 / secs, high * 0.9), (at + 0.75 / secs, 0.0), (1.0, 0.0)],
        };
        let (w, h) = (l.w as f32, l.h as f32);
        // The whole sky lights up, most of all around it.
        let sky = Pic::of(w, h, |px, py| (hex(0xdfe6ff), 0.55 * (1.0 - ((px - x * w) / (0.75 * w)).hypot((py - 0.2 * h) / (1.1 * h))).clamp(0.0, 1.0)));
        out.push(Piece { pic: sky, at: (0.0, 0.0), opacity: 0.0, tracks: vec![flash(1.0)] });
        let (bw, bh) = (90.0 * k, l.h as f32 * 0.74);
        let mut d = Dice(51 + n as u32 * 12);
        let mut pic = Pic::new(bw, bh);
        let mut lines = vec![];
        let (mut px, mut py) = (bw * 0.5, 0.0);
        while py < bh - 4.0 * k {
            let (nx, ny) = ((px + d.roll(-13.0, 13.0) * k).clamp(14.0 * k, bw - 14.0 * k), (py + d.roll(9.0, 17.0) * k).min(bh - 3.0 * k));
            lines.push(((px, py), (nx, ny), 2.2));
            if d.roll(0.0, 1.0) > 0.62 {
                let side = if d.roll(0.0, 1.0) > 0.5 { 1.0 } else { -1.0 };
                let (ex, ey) = (nx + side * d.roll(10.0, 20.0) * k, ny + d.roll(9.0, 16.0) * k);
                lines.push(((nx, ny), (ex, ey), 1.2));
            }
            (px, py) = (nx, ny);
        }
        for (wide, a) in [(11.0, 0.10), (6.0, 0.22), (0.0, 1.0)] {
            for (a0, b0, thick) in &lines {
                pic.stroke(*a0, *b0, (thick + wide) * k, if wide > 0.0 { hex(0x9db4ff) } else { hex(0xffffff) }, a, a);
            }
        }
        out.push(Piece { pic, at: (x * w - bw / 2.0, 14.0 * k), opacity: 0.0, tracks: vec![flash(1.0)] });
    }
}

/// From the back to the front.
pub fn build(l: &Look) -> Vec<Piece> {
    let mut out = vec![ground(l)];
    let d = |y, w, secs, phase, a, blur| Drift { y, w, secs, phase, a, blur };
    let high = |l: &Look, out: &mut Vec<Piece>| if l.day { sun(l, out) } else { moon(l, out) };
    match l.sky {
        Sky::Clear => {
            if !l.day {
                stars(l, &mut out, false);
            }
            high(l, &mut out);
            if l.day {
                clouds(l, &mut out, 0xffffff, 0xdcebff, &[d(86.0, 74.0, 95.0, 0.30, 0.55, 1.2), d(18.0, 52.0, 120.0, 0.55, 0.38, 1.4)]);
            }
        }
        Sky::Partly => {
            if !l.day {
                stars(l, &mut out, true);
            }
            high(l, &mut out);
            let (top, low) = if l.day { (0xffffff, 0xcfe0f5) } else { (0x8d9bc4, 0x4d5a86) };
            clouds(l, &mut out, top, low, &[d(4.0, 90.0, 120.0, 0.42, 0.45, 1.6), d(50.0, 146.0, 85.0, 0.72, 0.94, 1.0), d(72.0, 96.0, 66.0, 0.50, 0.80, 1.0)]);
        }
        Sky::Cloudy => {
            let (top, low) = if l.day { (0xe9eff6, 0xa9b8ca) } else { (0x76829d, 0x434d66) };
            clouds(
                l,
                &mut out,
                top,
                low,
                &[
                    d(-40.0, 200.0, 150.0, 0.26, 0.40, 3.0),
                    d(-30.0, 180.0, 140.0, 0.70, 0.44, 3.0),
                    d(12.0, 160.0, 100.0, 0.56, 0.72, 1.2),
                    d(44.0, 120.0, 90.0, 0.44, 0.62, 1.2),
                    d(42.0, 150.0, 70.0, 0.80, 0.94, 1.0),
                ],
            );
        }
        Sky::Fog => {
            fog(l, &mut out);
        }
        Sky::Rain => {
            let (top, low) = if l.day { (0x9fb0c6, 0x5d7089) } else { (0x56637d, 0x2f3b52) };
            clouds(
                l,
                &mut out,
                top,
                low,
                &[d(-62.0, 220.0, 150.0, 0.18, 0.60, 5.0), d(-58.0, 210.0, 140.0, 0.64, 0.62, 5.0), d(-30.0, 170.0, 95.0, 0.40, 0.88, 1.6), d(-22.0, 150.0, 85.0, 0.80, 0.90, 1.6)],
            );
            rain(l, &mut out, false);
        }
        Sky::Snow => {
            let (top, low) = if l.day { (0xe6eef8, 0xa8bbd2) } else { (0x6f80a0, 0x3f4e6c) };
            clouds(l, &mut out, top, low, &[d(-60.0, 220.0, 160.0, 0.22, 0.50, 4.0), d(-44.0, 180.0, 130.0, 0.70, 0.66, 1.8)]);
            snow(l, &mut out);
        }
        Sky::Storm => {
            let (top, low) = if l.day { (0x6d7894, 0x363f58) } else { (0x49526b, 0x222941) };
            lightning(l, &mut out);
            clouds(
                l,
                &mut out,
                top,
                low,
                &[d(-66.0, 240.0, 110.0, 0.20, 0.80, 5.0), d(-62.0, 230.0, 100.0, 0.66, 0.82, 5.0), d(-34.0, 180.0, 70.0, 0.42, 0.94, 1.6), d(-26.0, 160.0, 62.0, 0.84, 0.94, 1.6)],
            );
            rain(l, &mut out, true);
        }
    }
    // The temperature stands on the left in white, also when a white cloud passes behind it.
    let deep = if l.day { 0.36 } else { 0.22 };
    let (w, k) = (l.w as f32, l.k);
    let shade = Pic::of(0.62 * w, l.h as f32, |x, y| (hex(0x0a1428), deep * (1.0 - soft(0.35, 1.0, x / (0.62 * w))) * soft(-20.0 * k, 40.0 * k, y)));
    out.push(Piece { pic: shade, at: (0.0, 0.0), opacity: 1.0, tracks: vec![] });
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    const ALL: [Sky; 7] = [Sky::Clear, Sky::Partly, Sky::Cloudy, Sky::Fog, Sky::Rain, Sky::Snow, Sky::Storm];

    /// What the compositor insists on, and what would be seen as a jump.
    #[test]
    fn every_movement_is_sound() {
        for sky in ALL {
            for (day, wind) in [(true, 0.0), (false, 14.0), (true, 95.0)] {
                let l = Look::new(sky, day, wind, (400.0, 170.0), 1.75);
                for p in build(&l) {
                    assert_eq!(p.pic.px.len(), p.pic.w * p.pic.h * 4);
                    assert!(p.pic.px.chunks_exact(4).all(|c| c[..3].iter().all(|v| *v <= c[3])), "{sky:?}: not premultiplied");
                    for t in &p.tracks {
                        assert!(t.secs > 0.3 && t.keys.len() > 1 && t.keys[0].0 == 0.0 && t.keys.last().unwrap().0 == 1.0, "{sky:?} {t:?}");
                        assert!(t.keys.windows(2).all(|k| k[0].0 < k[1].0) && t.keys.iter().all(|k| k.1.is_finite()), "{sky:?} {t:?}");
                        assert!(t.prop != Prop::Opacity || t.keys.iter().all(|k| (0.0..=1.0).contains(&k.1)), "{sky:?} {t:?}");
                        let first = match t.prop {
                            Prop::X => p.at.0,
                            Prop::Y => p.at.1,
                            _ => continue,
                        };
                        assert!((t.keys[0].1 - first).abs() < 2.0 * l.k, "{sky:?}: starts elsewhere {t:?} {:?}", p.at);
                    }
                }
            }
        }
    }
    /// The end of a round looks like its beginning, and the curtain always covers the scene.
    #[test]
    fn falling_goes_on_for_ever() {
        for (sky, wind) in [(Sky::Rain, 0.0), (Sky::Rain, 40.0), (Sky::Snow, 12.0), (Sky::Storm, 80.0)] {
            let l = Look::new(sky, true, wind, (400.0, 170.0), 1.5);
            let all = build(&l);
            for p in &all[all.len() - 4..all.len() - 1] {
                let key = |prop, last: bool| p.tracks.iter().find(|t| t.prop == prop).map(|t| if last { t.keys.last().unwrap().1 } else { t.keys[0].1 }).unwrap();
                let at = |last: bool| (-key(Prop::X, last) as usize, -key(Prop::Y, last) as usize);
                let (a, b) = (at(false), at(true));
                let mut off = 0;
                for y in 0..l.h as usize {
                    for x in 0..l.w as usize {
                        let px = |o: (usize, usize)| p.pic.px[((y + o.1) * p.pic.w + x + o.0) * 4 + 3] as i32;
                        off = off.max((px(a) - px(b)).abs());
                    }
                }
                assert!(off <= 3, "{sky:?} {wind}: {off}");
                for t in p.tracks.iter().filter(|t| t.prop == Prop::X) {
                    assert!(t.keys.iter().all(|k| k.1 <= 0.0 && k.1 + p.pic.w as f32 >= l.w as f32));
                }
            }
        }
    }
    /// Pictures and movements for looking at them elsewhere: `SCENES=folder cargo test -p smooth-core -- --ignored show`.
    #[test]
    #[ignore = "writes files"]
    fn show() {
        let dir = std::env::var("SCENES").unwrap();
        for sky in ALL {
            for day in [true, false] {
                let l = Look::new(sky, day, if sky == Sky::Storm { 38.0 } else { 14.0 }, (400.0, 170.0), 2.0);
                let t = std::time::Instant::now();
                let all = build(&l);
                println!("{sky:?} {day}: {} ms, {} KB", t.elapsed().as_millis(), all.iter().map(|p| p.pic.px.len()).sum::<usize>() / 1024);
                let mut s = String::new();
                for (n, p) in all.iter().enumerate() {
                    let f = format!("{sky:?}-{day}-{n}");
                    std::fs::write(format!("{dir}/{f}.raw"), &p.pic.px).unwrap();
                    s += &format!("{f} {} {} {} {} {}", p.pic.w, p.pic.h, p.at.0, p.at.1, p.opacity);
                    for t in &p.tracks {
                        s += &format!(" | {:?} {} {}", t.prop, t.secs, t.keys.iter().map(|k| format!("{}:{}", k.0, k.1)).collect::<Vec<_>>().join(","));
                    }
                    s += "\n";
                }
                std::fs::write(format!("{dir}/{sky:?}-{day}.txt"), s).unwrap();
            }
        }
    }
}
