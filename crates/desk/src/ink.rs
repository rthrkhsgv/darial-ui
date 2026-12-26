//! Буквы и маленькие рисунки для календаря и планеты. Ничего от Windows.
use crate::draw::{paint, px, rounded};
use ab_glyph::{point, Font, FontVec, ScaleFont, VariableFont};
use smooth_shapes::color::Color;
use tiny_skia::*;

/// Три толщины и запасные шрифты: буквы, которых нет в первом, берутся из следующего.
pub struct Ink {
    light: Vec<FontVec>,
    text: Vec<FontVec>,
    bold: Vec<FontVec>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Weight {
    Light,
    Text,
    Bold,
}
pub use Weight::*;

impl Ink {
    /// `main` — переменный шрифт или один и тот же файл трижды; `rest` — запасные.
    pub fn new(light: Vec<u8>, text: Vec<u8>, bold: Vec<u8>, rest: &[Vec<u8>]) -> Option<Ink> {
        let make = |b: Vec<u8>, w: f32, big: f32| -> Option<Vec<FontVec>> {
            let mut f = FontVec::try_from_vec(b).ok()?;
            f.set_variation(b"wght", w);
            f.set_variation(b"opsz", big);
            Some(vec![f])
        };
        let mut out = Ink { light: make(light, 300.0, 36.0)?, text: make(text, 420.0, 12.0)?, bold: make(bold, 620.0, 12.0)? };
        for r in rest {
            // Память одна на все три толщины не делится, поэтому запасные живут только у обычной.
            if let Ok(f) = FontVec::try_from_vec_and_index(r.clone(), 0) {
                out.text.push(f);
            }
        }
        Some(out)
    }
    fn of(&self, c: char, w: Weight) -> Option<&FontVec> {
        let own = match w {
            Light => &self.light,
            Text => &self.text,
            Bold => &self.bold,
        };
        own.iter().chain(&self.text).find(|f| f.glyph_id(c).0 != 0).or(own.first())
    }
    /// Цифры одной ширины, чтобы время не прыгало.
    fn step(&self, c: char, w: Weight, size: f32) -> (f32, f32) {
        let Some(f) = self.of(c, w) else { return (0.0, 0.0) };
        let s = f.as_scaled(px(f, size));
        let own = s.h_advance(f.glyph_id(c));
        if c.is_ascii_digit() {
            let wide = s.h_advance(f.glyph_id('0'));
            return (wide, (wide - own) / 2.0);
        }
        (own, 0.0)
    }
    pub fn width(&self, s: &str, w: Weight, size: f32) -> f32 {
        s.chars().map(|c| self.step(c, w, size).0).sum()
    }
    /// Что не поместилось, заменяет многоточие.
    pub fn clip(&self, s: &str, w: Weight, size: f32, room: f32) -> String {
        if self.width(s, w, size) <= room {
            return s.into();
        }
        let mut out: String = s.into();
        while !out.is_empty() && self.width(&out, w, size) + self.width("…", w, size) > room {
            out.pop();
        }
        out.trim_end().to_string() + "…"
    }
    /// Самый крупный кегль не больше `size`, при котором строка помещается.
    pub fn fit(&self, s: &str, w: Weight, size: f32, room: f32) -> f32 {
        let wide = self.width(s, w, size);
        if wide <= room { size } else { size * room / wide }
    }
    #[allow(clippy::too_many_arguments)]
    pub fn put(&self, p: &mut Pixmap, s: &str, w: Weight, mut x: f32, base: f32, size: f32, col: Color) -> f32 {
        let (pw, ph) = (p.width() as i32, p.height() as i32);
        for c in s.chars() {
            let (wide, shift) = self.step(c, w, size);
            if let Some(f) = self.of(c, w) {
                if let Some(o) = f.outline_glyph(f.glyph_id(c).with_scale_and_position(px(f, size), point(x + shift, base))) {
                    let b = o.px_bounds();
                    o.draw(|gx, gy, cover| {
                        let (gx, gy) = (b.min.x as i32 + gx as i32, b.min.y as i32 + gy as i32);
                        if gx < 0 || gy < 0 || gx >= pw || gy >= ph {
                            return;
                        }
                        let a = (cover * col.a).clamp(0.0, 1.0);
                        let i = ((gy * pw + gx) * 4) as usize;
                        for (d, c) in p.data_mut()[i..i + 4].iter_mut().zip([col.r, col.g, col.b, 1.0]) {
                            *d = (c * 255.0 * a + *d as f32 * (1.0 - a)).round() as u8;
                        }
                    });
                }
            }
            x += wide;
        }
        x
    }
    #[allow(clippy::too_many_arguments)]
    pub fn mid(&self, p: &mut Pixmap, s: &str, w: Weight, cx: f32, base: f32, size: f32, col: Color) {
        self.put(p, s, w, cx - self.width(s, w, size) / 2.0, base, size, col);
    }
    #[allow(clippy::too_many_arguments)]
    pub fn right(&self, p: &mut Pixmap, s: &str, w: Weight, x: f32, base: f32, size: f32, col: Color) {
        self.put(p, s, w, x - self.width(s, w, size), base, size, col);
    }
}

pub fn fill(p: &mut Pixmap, path: &Path, c: Color) {
    p.fill_path(path, &paint(c), FillRule::Winding, Transform::identity(), None);
}
pub fn bar(p: &mut Pixmap, r: [f32; 4], round: f32, c: Color) {
    if r[2] > 0.5 && r[3] > 0.5 {
        fill(p, &rounded(r[0], r[1], r[2], r[3], round.min(r[2] / 2.0).min(r[3] / 2.0)), c);
    }
}
pub fn dot(p: &mut Pixmap, x: f32, y: f32, r: f32, c: Color) {
    if let Some(o) = PathBuilder::from_circle(x, y, r) {
        fill(p, &o, c);
    }
}
pub fn ring(p: &mut Pixmap, x: f32, y: f32, r: f32, w: f32, c: Color) {
    if let Some(o) = PathBuilder::from_circle(x, y, r) {
        stroke(p, &o, w, c);
    }
}
pub fn stroke(p: &mut Pixmap, path: &Path, w: f32, c: Color) {
    let s = Stroke { width: w, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Default::default() };
    p.stroke_path(path, &paint(c), &s, Transform::identity(), None);
}
/// Ломаные в клетке 24×24 с центром в (`x`, `y`).
fn lines(p: &mut Pixmap, x: f32, y: f32, k: f32, w: f32, c: Color, all: &[&[(f32, f32)]]) {
    let mut b = PathBuilder::new();
    for l in all {
        for (n, (a, o)) in l.iter().enumerate() {
            let (a, o) = (x + (a - 12.0) * k, y + (o - 12.0) * k);
            if n == 0 { b.move_to(a, o) } else { b.line_to(a, o) }
        }
    }
    if let Some(b) = b.finish() {
        stroke(p, &b, w * k, c);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sign {
    Left,
    Right,
    Up,
    Down,
    Plus,
    Close,
    Check,
    Search,
    Star(bool),
    Bell,
    Cake,
    Flag,
    Globe,
    Repeat,
    Dots,
    Pencil,
}
/// Значок со стороной `side`.
pub fn sign(p: &mut Pixmap, s: Sign, x: f32, y: f32, side: f32, c: Color) {
    let k = side / 24.0;
    let w = 2.0;
    let at = |a: f32, o: f32| (x + (a - 12.0) * k, y + (o - 12.0) * k);
    match s {
        Sign::Left => lines(p, x, y, k, w, c, &[&[(14.5, 6.0), (8.5, 12.0), (14.5, 18.0)]]),
        Sign::Right => lines(p, x, y, k, w, c, &[&[(9.5, 6.0), (15.5, 12.0), (9.5, 18.0)]]),
        Sign::Up => lines(p, x, y, k, w, c, &[&[(6.0, 14.5), (12.0, 8.5), (18.0, 14.5)]]),
        Sign::Down => lines(p, x, y, k, w, c, &[&[(6.0, 9.5), (12.0, 15.5), (18.0, 9.5)]]),
        Sign::Plus => lines(p, x, y, k, w, c, &[&[(12.0, 5.0), (12.0, 19.0)], &[(5.0, 12.0), (19.0, 12.0)]]),
        Sign::Close => lines(p, x, y, k, w, c, &[&[(6.5, 6.5), (17.5, 17.5)], &[(17.5, 6.5), (6.5, 17.5)]]),
        Sign::Check => lines(p, x, y, k, 2.6, c, &[&[(5.5, 12.5), (10.0, 17.0), (18.5, 7.5)]]),
        Sign::Search => {
            let (a, o) = at(10.8, 10.8);
            ring(p, a, o, 5.8 * k, w * k, c);
            lines(p, x, y, k, w, c, &[&[(15.2, 15.2), (19.5, 19.5)]]);
        }
        Sign::Star(on) => {
            let mut b = PathBuilder::new();
            for i in 0..10 {
                let r = if i % 2 == 0 { 8.8 } else { 3.9 };
                let (sn, cs) = (i as f32 * 36.0).to_radians().sin_cos();
                let (a, o) = at(12.0 + r * sn, 12.6 - r * cs);
                if i == 0 { b.move_to(a, o) } else { b.line_to(a, o) }
            }
            b.close();
            if let Some(b) = b.finish() {
                if on {
                    fill(p, &b, c);
                }
                stroke(p, &b, 1.7 * k, c);
            }
        }
        Sign::Bell => {
            let mut b = PathBuilder::new();
            let mv = |a, o| at(a, o);
            let q = |b: &mut PathBuilder, v: [(f32, f32); 3]| {
                let v = v.map(|(a, o)| at(a, o));
                b.cubic_to(v[0].0, v[0].1, v[1].0, v[1].1, v[2].0, v[2].1);
            };
            let s = mv(5.0, 16.5);
            b.move_to(s.0, s.1);
            q(&mut b, [(7.2, 14.4), (6.6, 12.0), (6.9, 9.8)]);
            q(&mut b, [(7.2, 6.8), (9.4, 5.0), (12.0, 5.0)]);
            q(&mut b, [(14.6, 5.0), (16.8, 6.8), (17.1, 9.8)]);
            q(&mut b, [(17.4, 12.0), (16.8, 14.4), (19.0, 16.5)]);
            b.close();
            if let Some(b) = b.finish() {
                stroke(p, &b, 1.8 * k, c);
            }
            lines(p, x, y, k, 1.9, c, &[&[(10.4, 19.6), (13.6, 19.6)]]);
        }
        Sign::Cake => {
            let (a, o) = at(5.0, 11.5);
            stroke(p, &rounded(a, o, 14.0 * k, 8.0 * k, 2.0 * k), 1.8 * k, c);
            lines(p, x, y, k, 1.8, c, &[&[(5.4, 15.0), (8.0, 16.2), (10.6, 15.0), (13.3, 16.2), (16.0, 15.0), (18.6, 16.0)], &[(12.0, 11.0), (12.0, 7.8)]]);
            let (a, o) = at(12.0, 5.0);
            dot(p, a, o, 1.35 * k, c);
        }
        Sign::Flag => lines(p, x, y, k, 1.9, c, &[&[(7.0, 20.0), (7.0, 5.0), (17.5, 5.0), (15.0, 9.0), (17.5, 13.0), (7.0, 13.0)]]),
        Sign::Globe => {
            ring(p, x, y, 8.2 * k, 1.7 * k, c);
            if let Some(o) = Rect::from_xywh(x - 3.7 * k, y - 8.2 * k, 7.4 * k, 16.4 * k).and_then(PathBuilder::from_oval) {
                stroke(p, &o, 1.4 * k, c);
            }
            lines(p, x, y, k, 1.4, c, &[&[(4.0, 12.0), (20.0, 12.0)]]);
        }
        Sign::Repeat => lines(p, x, y, k, 1.9, c, &[&[(6.0, 11.0), (6.0, 8.0), (17.5, 8.0)], &[(14.8, 5.2), (17.8, 8.0), (14.8, 10.8)], &[(18.0, 13.0), (18.0, 16.0), (6.5, 16.0)], &[(9.2, 13.2), (6.2, 16.0), (9.2, 18.8)]]),
        Sign::Dots => {
            for d in [6.0, 12.0, 18.0] {
                let (a, o) = at(d, 12.0);
                dot(p, a, o, 1.6 * k, c);
            }
        }
        Sign::Pencil => lines(p, x, y, k, 1.8, c, &[&[(5.0, 19.0), (6.0, 14.8), (15.8, 5.0), (19.0, 8.2), (9.2, 18.0), (5.0, 19.0)]]),
    }
}

/// Какая погода по коду ВМО.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sky {
    Clear,
    Partly,
    Cloudy,
    Fog,
    Rain,
    Snow,
    Storm,
}
pub fn sky(code: i64) -> Sky {
    match code {
        0 | 1 => Sky::Clear,
        2 => Sky::Partly,
        3 => Sky::Cloudy,
        45 | 48 => Sky::Fog,
        71..=77 | 85 | 86 => Sky::Snow,
        95..=99 => Sky::Storm,
        51..=67 | 80..=82 => Sky::Rain,
        _ => Sky::Cloudy,
    }
}
const SUN: Color = Color { r: 1.0, g: 0.80, b: 0.33, a: 1.0 };
const MOON: Color = Color { r: 0.82, g: 0.86, b: 1.0, a: 1.0 };
const DROP: Color = Color { r: 0.45, g: 0.72, b: 1.0, a: 1.0 };
fn sun(p: &mut Pixmap, x: f32, y: f32, k: f32) {
    dot(p, x, y, 4.4 * k, SUN);
    for i in 0..8 {
        let (s, c) = (i as f32 * 45.0).to_radians().sin_cos();
        let mut b = PathBuilder::new();
        b.move_to(x + s * 6.8 * k, y + c * 6.8 * k);
        b.line_to(x + s * 9.0 * k, y + c * 9.0 * k);
        if let Some(b) = b.finish() {
            stroke(p, &b, 1.8 * k, SUN);
        }
    }
}
pub fn moon(p: &mut Pixmap, x: f32, y: f32, r: f32) {
    let mut b = PathBuilder::new();
    // Большая дуга и впадина: серп.
    let at = |deg: f32, r: f32, dx: f32| ((deg.to_radians()).cos() * r + x + dx, (deg.to_radians()).sin() * r + y);
    for i in 0..=40 {
        let (a, o) = at(-60.0 - i as f32 * 6.0, r, 0.0);
        if i == 0 { b.move_to(a, o) } else { b.line_to(a, o) }
    }
    let (x0, y0) = at(-60.0, r, 0.0);
    let (x1, y1) = at(-300.0, r, 0.0);
    b.cubic_to(x1 - r * 0.72, y1 - r * 0.28, x0 - r * 0.72, y0 + r * 0.28, x0, y0);
    b.close();
    if let Some(b) = b.finish() {
        fill(p, &b, MOON);
    }
}
fn cloud(p: &mut Pixmap, x: f32, y: f32, k: f32, c: Color) {
    let mut b = PathBuilder::new();
    for (dx, dy, r) in [(-4.4, 1.4, 3.6), (0.0, -1.4, 5.0), (4.8, 1.2, 3.8)] {
        b.push_circle(x + dx * k, y + dy * k, r * k);
    }
    if let Some(r) = Rect::from_xywh(x - 4.6 * k, y, 9.6 * k, 5.0 * k) {
        b.push_rect(r);
    }
    if let Some(b) = b.finish() {
        fill(p, &b, c);
    }
}
pub fn weather(p: &mut Pixmap, s: Sky, day: bool, x: f32, y: f32, side: f32) {
    let k = side / 24.0;
    let grey = Color { r: 0.86, g: 0.89, b: 0.95, a: 1.0 };
    let dark = Color { r: 0.66, g: 0.71, b: 0.80, a: 1.0 };
    let fall = |p: &mut Pixmap, c: Color, long: f32| {
        for dx in [-4.0, 0.2, 4.4] {
            let mut b = PathBuilder::new();
            b.move_to(x + (dx + 0.6) * k, y + 5.6 * k);
            b.line_to(x + (dx + 0.6 - long * 0.3) * k, y + (5.6 + long) * k);
            if let Some(b) = b.finish() {
                stroke(p, &b, 1.8 * k, c);
            }
        }
    };
    match s {
        Sky::Clear if day => sun(p, x, y, k * 1.12),
        Sky::Clear => moon(p, x, y, 7.4 * k),
        Sky::Partly => {
            if day { sun(p, x + 4.0 * k, y - 3.6 * k, k * 0.86) } else { moon(p, x + 4.4 * k, y - 3.6 * k, 5.2 * k) }
            cloud(p, x - 1.4 * k, y + 3.4 * k, k * 0.95, grey);
        }
        Sky::Cloudy => {
            cloud(p, x + 3.0 * k, y - 2.8 * k, k * 0.8, dark);
            cloud(p, x - 1.0 * k, y + 1.8 * k, k, grey);
        }
        Sky::Fog => {
            for (dy, w) in [(-5.0, 6.0), (-1.4, 8.0), (2.2, 7.0), (5.8, 5.0)] {
                bar(p, [x - w * k, y + (dy - 0.9) * k, 2.0 * w * k, 1.8 * k], 0.9 * k, grey);
            }
        }
        Sky::Rain => {
            cloud(p, x, y - 2.6 * k, k, grey);
            fall(p, DROP, 4.4);
        }
        Sky::Snow => {
            cloud(p, x, y - 2.6 * k, k, grey);
            for (dx, dy) in [(-4.4, 7.0), (0.0, 8.8), (4.4, 7.0)] {
                dot(p, x + dx * k, y + dy * k, 1.35 * k, Color::WHITE);
            }
        }
        Sky::Storm => {
            cloud(p, x, y - 2.6 * k, k, dark);
            lines(p, x, y, k, 2.0, SUN, &[&[(13.0, 14.0), (10.4, 18.2), (13.6, 18.2), (11.4, 22.4)]]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn weather_codes() {
        for (c, s) in [(0, Sky::Clear), (2, Sky::Partly), (3, Sky::Cloudy), (48, Sky::Fog), (61, Sky::Rain), (75, Sky::Snow), (81, Sky::Rain), (86, Sky::Snow), (96, Sky::Storm)] {
            assert_eq!(sky(c), s, "{c}");
        }
    }
}
