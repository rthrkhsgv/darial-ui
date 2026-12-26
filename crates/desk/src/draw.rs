//! Рисует часы в обычную картинку. Здесь нет ничего от Windows, поэтому проверяется на любом компьютере.
use ab_glyph::{point, Font, FontVec, GlyphId, PxScale, ScaleFont, VariableFont};
use image::RgbaImage;
use smooth_shapes::color::{accent, rgb, Color, Palette};
use tiny_skia::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Face {
    Digits,
    Hands,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Time {
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
    /// 0 — понедельник.
    pub weekday: usize,
    pub day: u32,
    /// 1–12.
    pub month: usize,
    pub year: i32,
}

/// «Суббота, 26 декабря» на языке программы.
pub fn date(t: &Time) -> String {
    let s = crate::say::long_date(t.year, t.month as u8, t.day as u8);
    s.chars().next().map_or(String::new(), |a| a.to_uppercase().collect::<String>() + &s[a.len_utf8()..])
}

pub struct Fonts {
    pub big: FontVec,
    pub small: FontVec,
}
impl Fonts {
    /// `light` и `text` могут быть одним и тем же файлом: у переменного шрифта насыщенность задаётся здесь.
    pub fn new(light: Vec<u8>, text: Vec<u8>) -> Option<Fonts> {
        let mut big = FontVec::try_from_vec(light).ok()?;
        let mut small = FontVec::try_from_vec(text).ok()?;
        big.set_variation(b"wght", 350.0);
        big.set_variation(b"opsz", 36.0);
        small.set_variation(b"wght", 450.0);
        Some(Fonts { big, small })
    }
}

/// Место вокруг карточки, куда падает тень.
pub const MARGIN: f32 = 22.0;

/// Размер карточки без тени, при масштабе 1.
pub fn card(face: Face, seconds: bool) -> (f32, f32) {
    match face {
        Face::Digits => (if seconds { 344.0 } else { 268.0 }, 136.0),
        Face::Hands => (220.0, 220.0),
    }
}
/// Размер всей картинки в пикселях.
pub fn size(face: Face, seconds: bool, scale: f32) -> (u32, u32) {
    let (w, h) = card(face, seconds);
    (
        ((w + MARGIN * 2.0) * scale).round() as u32,
        ((h + MARGIN * 2.0) * scale).round() as u32,
    )
}

/// Карточка без времени: её незачем рисовать каждую секунду.
pub struct Glass {
    base: Pixmap,
    pub palette: Palette,
    scale: f32,
    face: Face,
    seconds: bool,
}

pub(crate) fn paint(c: Color) -> Paint<'static> {
    let mut p = Paint {
        anti_alias: true,
        ..Default::default()
    };
    p.set_color(tint(c));
    p
}
pub(crate) fn tint(c: Color) -> tiny_skia::Color {
    let k = |v: f32| v.clamp(0.0, 1.0);
    tiny_skia::Color::from_rgba(k(c.r), k(c.g), k(c.b), k(c.a)).unwrap_or(tiny_skia::Color::BLACK)
}

pub(crate) fn rounded(x: f32, y: f32, w: f32, h: f32, r: f32) -> Path {
    // Доля радиуса, при которой кривая Безье ложится на четверть круга.
    let k = r * 0.5523;
    let mut b = PathBuilder::new();
    b.move_to(x + r, y);
    b.line_to(x + w - r, y);
    b.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
    b.line_to(x + w, y + h - r);
    b.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
    b.line_to(x + r, y + h);
    b.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
    b.line_to(x, y + r);
    b.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    b.close();
    b.finish().expect("прямоугольник не пуст")
}

/// Три прохода среднего по строкам и столбцам почти неотличимы от гауссова размытия.
pub(crate) fn blur(px: &mut [u8], w: usize, h: usize, radius: usize) {
    if radius == 0 || w == 0 || h == 0 {
        return;
    }
    let mut line = vec![[0u8; 4]; w.max(h)];
    let mut pass = |start: usize, step: usize, n: usize, px: &mut [u8]| {
        for (i, l) in line[..n].iter_mut().enumerate() {
            let o = (start + i * step) * 4;
            l.copy_from_slice(&px[o..o + 4]);
        }
        let at = |i: isize| line[i.clamp(0, n as isize - 1) as usize];
        let r = radius as isize;
        let mut sum = [0u32; 4];
        for i in -r..=r {
            for (s, v) in sum.iter_mut().zip(at(i)) {
                *s += v as u32;
            }
        }
        let n_sum = (2 * r + 1) as u32;
        for i in 0..n {
            let o = (start + i * step) * 4;
            let (out, new) = (at(i as isize - r), at(i as isize + r + 1));
            for c in 0..4 {
                px[o + c] = ((sum[c] + n_sum / 2) / n_sum) as u8;
                sum[c] = sum[c] + new[c] as u32 - out[c] as u32;
            }
        }
    };
    for _ in 0..3 {
        for y in 0..h {
            pass(y * w, 1, w, px);
        }
        for x in 0..w {
            pass(x, w, h, px);
        }
    }
}

impl Glass {
    /// `behind` — кусок обоев ровно под всей картинкой, вместе с полями. Без него карточка однотонная.
    pub fn new(face: Face, seconds: bool, scale: f32, behind: Option<&RgbaImage>) -> Glass {
        let (w, h) = size(face, seconds, scale);
        let mut base = Pixmap::new(w, h).expect("размер больше нуля");
        let behind = behind.filter(|b| b.dimensions() == (w, h));
        let hue = behind.and_then(|b| accent(b)).unwrap_or(rgb(0x7aa2f7));
        // Тёмное стекло на тёмных обоях, светлое на светлых.
        let light = behind.map_or(0.0, |b| {
            let sum: f32 = b
                .pixels()
                .step_by(97)
                .map(|p| {
                    Color {
                        r: p[0] as f32 / 255.0,
                        g: p[1] as f32 / 255.0,
                        b: p[2] as f32 / 255.0,
                        a: 1.0,
                    }
                    .luminance()
                })
                .sum();
            sum / b.pixels().step_by(97).count().max(1) as f32
        });
        let palette = Palette::new(light < 0.36, hue, 0.7);

        let m = MARGIN * scale;
        let (cw, ch) = (w as f32 - 2.0 * m, h as f32 - 2.0 * m);
        let radius = if face == Face::Hands {
            cw / 2.0
        } else {
            30.0 * scale
        };
        let shape = rounded(m, m, cw, ch, radius);

        // Тень: та же форма, чуть ниже и размытая.
        let fall = Transform::from_translate(0.0, 5.0 * scale);
        base.fill_path(
            &shape,
            &paint(Color::BLACK.alpha(0.34)),
            FillRule::Winding,
            fall,
            None,
        );
        blur(
            base.data_mut(),
            w as usize,
            h as usize,
            (5.0 * scale) as usize,
        );
        let mut hole = paint(Color::BLACK);
        hole.blend_mode = BlendMode::DestinationOut;
        base.fill_path(
            &shape,
            &hole,
            FillRule::Winding,
            Transform::identity(),
            None,
        );

        let mut glass = Pixmap::new(w, h).expect("размер больше нуля");
        match behind {
            Some(b) => {
                glass.data_mut().copy_from_slice(b.as_raw());
                for p in glass.data_mut().chunks_exact_mut(4) {
                    p[3] = 255;
                }
                blur(
                    glass.data_mut(),
                    w as usize,
                    h as usize,
                    (11.0 * scale) as usize,
                );
                let veil = palette.solid.alpha(if palette.dark { 0.46 } else { 0.52 });
                glass.fill_rect(
                    Rect::from_xywh(0.0, 0.0, w as f32, h as f32).unwrap(),
                    &paint(veil),
                    Transform::identity(),
                    None,
                );
            }
            None => glass.fill(tint(palette.solid.alpha(0.86))),
        }
        let fill = Paint {
            shader: Pattern::new(
                glass.as_ref(),
                SpreadMode::Pad,
                FilterQuality::Nearest,
                1.0,
                Transform::identity(),
            ),
            anti_alias: true,
            ..Default::default()
        };
        base.fill_path(
            &shape,
            &fill,
            FillRule::Winding,
            Transform::identity(),
            None,
        );

        // Блик по верхнему краю, как у настоящего стекла.
        let line = 1.2 * scale;
        let inner = rounded(
            m + line / 2.0,
            m + line / 2.0,
            cw - line,
            ch - line,
            radius - line / 2.0,
        );
        let (top, low) = if palette.dark {
            (0.42, 0.08)
        } else {
            (0.95, 0.35)
        };
        let stops = vec![
            GradientStop::new(0.0, tint(Color::WHITE.alpha(top))),
            GradientStop::new(0.55, tint(Color::WHITE.alpha(low))),
            GradientStop::new(1.0, tint(Color::WHITE.alpha(low * 1.8))),
        ];
        if let Some(shader) = LinearGradient::new(
            Point::from_xy(0.0, m),
            Point::from_xy(0.0, m + ch),
            stops,
            SpreadMode::Pad,
            Transform::identity(),
        ) {
            base.stroke_path(
                &inner,
                &Paint {
                    shader,
                    anti_alias: true,
                    ..Default::default()
                },
                &Stroke {
                    width: line,
                    ..Default::default()
                },
                Transform::identity(),
                None,
            );
        }

        let mut g = Glass {
            base,
            palette,
            scale,
            face,
            seconds,
        };
        if face == Face::Hands {
            g.marks();
        }
        g
    }

    fn center(&self) -> (f32, f32) {
        (
            self.base.width() as f32 / 2.0,
            self.base.height() as f32 / 2.0,
        )
    }
    /// Середина кнопки, которая открывает планету.
    fn planet_at(&self) -> (f32, f32) {
        let (cx, cy) = self.center();
        let (w, h) = card(self.face, self.seconds);
        match self.face {
            Face::Hands => (cx, cy - 0.36 * w / 2.0 * self.scale),
            Face::Digits => (cx + (w / 2.0 - 22.0) * self.scale, cy + (h / 2.0 - 22.0) * self.scale),
        }
    }
    pub fn on_planet(&self, x: f32, y: f32) -> bool {
        let (a, b) = self.planet_at();
        (x - a).hypot(y - b) < 15.0 * self.scale
    }
    pub fn planet(&self, p: &mut Pixmap) {
        let ((x, y), k) = (self.planet_at(), self.scale);
        crate::ink::dot(p, x, y, 13.0 * k, self.palette.text.alpha(0.12));
        crate::ink::sign(p, crate::ink::Sign::Globe, x, y, 19.0 * k, self.palette.text.alpha(0.85));
    }
    /// Числа вокруг циферблата.
    pub fn numbers(&mut self, fonts: &Fonts) {
        if self.face != Face::Hands {
            return;
        }
        let ((cx, cy), k) = (self.center(), self.scale);
        let r = card(Face::Hands, false).0 / 2.0 * k;
        for n in 1..=12 {
            let (s, c) = (n as f32 * 30.0).to_radians().sin_cos();
            let main = n % 3 == 0;
            let (size, col) = if main { (20.0 * k, self.palette.text) } else { (15.5 * k, self.palette.dim) };
            let t = n.to_string();
            // Цифра сама по себе уже моноширинного места, поэтому центр считается по нарисованному.
            let wide = width(&fonts.small, &t, size);
            text(&mut self.base, &fonts.small, &t, cx + s * r * 0.715 - wide / 2.0, cy - c * r * 0.715 + size * 0.355, size, col);
        }
    }
    fn marks(&mut self) {
        let (cx, cy) = self.center();
        let r = card(Face::Hands, false).0 / 2.0 * self.scale;
        for i in 0..60 {
            let big = i % 5 == 0;
            let (from, width, col) = if i % 15 == 0 {
                (0.84, 3.4, self.palette.text)
            } else if big {
                (0.86, 2.4, self.palette.dim)
            } else {
                (0.88, 1.2, self.palette.faint)
            };
            let (s, c) = (i as f32 * 6.0).to_radians().sin_cos();
            hand(
                &mut self.base,
                (cx + s * r * from, cy - c * r * from),
                (cx + s * r * 0.91, cy - c * r * 0.91),
                width * self.scale,
                col,
            );
        }
    }

    pub fn show(&self, fonts: &Fonts, t: &Time) -> Pixmap {
        let mut p = self.base.clone();
        let (k, c) = (self.scale, &self.palette);
        let (cx, cy) = self.center();
        match self.face {
            Face::Digits => {
                let top = MARGIN * k;
                let now = format!("{:02}:{:02}", t.hour, t.minute);
                // Все цифры одной ширины, поэтому время не прыгает.
                let main = width(&fonts.big, &now, 74.0 * k);
                let extra = if self.seconds {
                    format!(":{:02}", t.second)
                } else {
                    String::new()
                };
                let total = main + width(&fonts.big, &extra, 74.0 * k);
                let x = cx - total / 2.0;
                text(
                    &mut p,
                    &fonts.big,
                    &now,
                    x,
                    top + 79.0 * k,
                    74.0 * k,
                    c.text,
                );
                text(
                    &mut p,
                    &fonts.big,
                    &extra,
                    x + main,
                    top + 79.0 * k,
                    74.0 * k,
                    c.accent,
                );
                let d = date(t);
                let w = width(&fonts.small, &d, 17.5 * k);
                text(
                    &mut p,
                    &fonts.small,
                    &d,
                    cx - w / 2.0,
                    top + 111.0 * k,
                    17.5 * k,
                    c.dim,
                );
            }
            Face::Hands => {
                let r = card(Face::Hands, false).0 / 2.0 * k;
                let short = format!(
                    "{} {}",
                    crate::say::weekday_short(t.weekday % 7),
                    t.day
                );
                let w = width(&fonts.small, &short, 16.0 * k);
                text(
                    &mut p,
                    &fonts.small,
                    &short,
                    cx - w / 2.0,
                    cy + r * 0.42,
                    16.0 * k,
                    c.dim,
                );
                let mut turn = |deg: f32, long: f32, back: f32, w: f32, col| {
                    let (s, co) = deg.to_radians().sin_cos();
                    hand(
                        &mut p,
                        (cx - s * r * back, cy + co * r * back),
                        (cx + s * r * long, cy - co * r * long),
                        w * k,
                        col,
                    );
                };
                let minutes = t.minute as f32
                    + if self.seconds {
                        t.second as f32 / 60.0
                    } else {
                        0.0
                    };
                turn(
                    (t.hour % 12) as f32 * 30.0 + minutes * 0.5,
                    0.46,
                    0.0,
                    7.0,
                    c.text,
                );
                turn(minutes * 6.0, 0.72, 0.0, 4.6, c.text);
                if self.seconds {
                    turn(t.second as f32 * 6.0, 0.80, 0.16, 1.8, c.accent);
                }
                let dot = PathBuilder::from_circle(cx, cy, 5.5 * k).expect("круг не пуст");
                p.fill_path(
                    &dot,
                    &paint(c.accent),
                    FillRule::Winding,
                    Transform::identity(),
                    None,
                );
            }
        }
        p
    }
}

fn hand(p: &mut Pixmap, a: (f32, f32), b: (f32, f32), width: f32, col: Color) {
    let mut l = PathBuilder::new();
    l.move_to(a.0, a.1);
    l.line_to(b.0, b.1);
    if let Some(l) = l.finish() {
        p.stroke_path(
            &l,
            &paint(col),
            &Stroke {
                width,
                line_cap: LineCap::Round,
                ..Default::default()
            },
            Transform::identity(),
            None,
        );
    }
}

/// Кегль считается от размера шрифта, а не от высоты строки.
pub(crate) fn px(f: &FontVec, size: f32) -> PxScale {
    PxScale::from(size * f.height_unscaled() / f.units_per_em().unwrap_or(1000.0))
}
/// Буквы и место каждой по ширине; последнее число — ширина всего.
pub(crate) fn line(f: &FontVec, s: &str, size: f32) -> (Vec<(GlyphId, f32)>, f32) {
    let f = f.as_scaled(px(f, size));
    let digit = ('0'..='9')
        .map(|c| f.h_advance(f.glyph_id(c)))
        .fold(0.0, f32::max);
    let (mut out, mut x, mut last) = (vec![], 0.0, None);
    for ch in s.chars() {
        let id = f.glyph_id(ch);
        let own = f.h_advance(id);
        if ch.is_ascii_digit() {
            out.push((id, x + (digit - own) / 2.0));
            x += digit;
            last = None;
        } else {
            x += last.map_or(0.0, |l| f.kern(l, id));
            out.push((id, x));
            x += own;
            last = Some(id);
        }
    }
    (out, x)
}
fn width(f: &FontVec, s: &str, size: f32) -> f32 {
    line(f, s, size).1
}
fn text(p: &mut Pixmap, f: &FontVec, s: &str, x: f32, base: f32, size: f32, col: Color) {
    let (w, h) = (p.width() as i32, p.height() as i32);
    let scale = px(f, size);
    for (id, dx) in line(f, s, size).0 {
        let Some(o) = f.outline_glyph(id.with_scale_and_position(scale, point(x + dx, base)))
        else {
            continue;
        };
        let b = o.px_bounds();
        o.draw(|gx, gy, cover| {
            let (gx, gy) = (b.min.x as i32 + gx as i32, b.min.y as i32 + gy as i32);
            if gx < 0 || gy < 0 || gx >= w || gy >= h {
                return;
            }
            let a = (cover * col.a).clamp(0.0, 1.0);
            let i = ((gy * w + gx) * 4) as usize;
            let d = &mut p.data_mut()[i..i + 4];
            for (d, c) in d.iter_mut().zip([col.r, col.g, col.b, 1.0]) {
                *d = (c * 255.0 * a + *d as f32 * (1.0 - a)).round() as u8;
            }
        });
    }
}

/// Между двумя картинками; `t` от 0 до 1.
pub fn blend(a: &Pixmap, b: &Pixmap, t: f32) -> Pixmap {
    let k = (t.clamp(0.0, 1.0) * 256.0) as i32;
    let mut out = b.clone();
    if (a.width(), a.height()) == (b.width(), b.height()) {
        for (o, a) in out.data_mut().iter_mut().zip(a.data()) {
            *o = (*a as i32 + ((*o as i32 - *a as i32) * k >> 8)) as u8;
        }
    }
    out
}

/// Как Windows растягивает обои по экрану.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fit {
    Fill,
    Fit,
    Stretch,
    Center,
    Tile,
}

/// Кусок обоев под прямоугольником `at` (x, y относительно экрана) на экране `screen`.
pub fn behind(
    wall: &RgbaImage,
    fit: Fit,
    back: [u8; 3],
    screen: (u32, u32),
    at: (i32, i32),
    size: (u32, u32),
) -> RgbaImage {
    let (iw, ih) = (wall.width().max(1) as f32, wall.height().max(1) as f32);
    let (sw, sh) = (screen.0.max(1) as f32, screen.1.max(1) as f32);
    let (kx, ky) = match fit {
        Fit::Fill => [(sw / iw).max(sh / ih); 2].into(),
        Fit::Fit => [(sw / iw).min(sh / ih); 2].into(),
        Fit::Stretch => (sw / iw, sh / ih),
        Fit::Center | Fit::Tile => (1.0, 1.0),
    };
    let (ox, oy) = if fit == Fit::Tile {
        (0.0, 0.0)
    } else {
        ((sw - iw * kx) / 2.0, (sh - ih * ky) / 2.0)
    };
    RgbaImage::from_fn(size.0, size.1, |x, y| {
        // Карточка может чуть выступать за экран: край обоев тянется дальше.
        let sx = (at.0 as f32 + x as f32 + 0.5).clamp(0.0, sw - 0.5);
        let sy = (at.1 as f32 + y as f32 + 0.5).clamp(0.0, sh - 0.5);
        let (mut u, mut v) = ((sx - ox) / kx, (sy - oy) / ky);
        if fit == Fit::Tile {
            (u, v) = (u.rem_euclid(iw), v.rem_euclid(ih));
        }
        if u < 0.0 || v < 0.0 || u >= iw || v >= ih || wall.width() == 0 || wall.height() == 0 {
            return image::Rgba([back[0], back[1], back[2], 255]);
        }
        *wall.get_pixel(
            (u as u32).min(wall.width() - 1),
            (v as u32).min(wall.height() - 1),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn now() -> Time {
        Time {
            hour: 9,
            minute: 5,
            second: 7,
            weekday: 5,
            day: 26,
            month: 12,
            year: 2026,
        }
    }
    #[test]
    fn corners_are_empty_and_the_middle_is_not() {
        let wall = RgbaImage::from_pixel(1920, 1080, image::Rgba([40, 60, 120, 255]));
        for face in [Face::Digits, Face::Hands] {
            for scale in [1.0, 1.25, 2.5] {
                let s = size(face, true, scale);
                let g = Glass::new(
                    face,
                    true,
                    scale,
                    Some(&behind(
                        &wall,
                        Fit::Fill,
                        [0; 3],
                        (1920, 1080),
                        (100, 100),
                        s,
                    )),
                );
                assert_eq!(g.base.pixel(0, 0).unwrap().alpha(), 0);
                assert_eq!(
                    g.base.pixel(s.0 / 2, s.1 / 2).unwrap().alpha(),
                    255,
                    "сквозь стекло видны размытые обои, а не значки"
                );
            }
        }
    }
    #[test]
    fn glass_follows_the_wallpaper() {
        let make = |v: u8| {
            let s = size(Face::Digits, false, 1.0);
            Glass::new(
                Face::Digits,
                false,
                1.0,
                Some(&RgbaImage::from_pixel(
                    s.0,
                    s.1,
                    image::Rgba([v, v, v, 255]),
                )),
            )
            .palette
            .dark
        };
        assert!(make(30) && !make(235));
    }
    #[test]
    fn wallpaper_lands_where_windows_puts_it() {
        // Левая половина красная, правая синяя.
        let wall = RgbaImage::from_fn(200, 100, |x, _| {
            if x < 100 {
                image::Rgba([255, 0, 0, 255])
            } else {
                image::Rgba([0, 0, 255, 255])
            }
        });
        let at = |fit, screen, x, y| {
            behind(&wall, fit, [1, 2, 3], screen, (x, y), (1, 1))
                .get_pixel(0, 0)
                .0
        };
        for fit in [Fit::Fill, Fit::Fit, Fit::Stretch] {
            assert_eq!(
                (at(fit, (400, 200), 199, 5), at(fit, (400, 200), 201, 5)),
                ([255, 0, 0, 255], [0, 0, 255, 255])
            );
        }
        assert_eq!(
            at(Fit::Fit, (400, 400), 10, 10),
            [1, 2, 3, 255],
            "поля залиты цветом фона"
        );
        assert_eq!(at(Fit::Center, (400, 400), 10, 10), [1, 2, 3, 255]);
        assert_eq!(at(Fit::Tile, (400, 400), 201, 150), [255, 0, 0, 255]);
        assert_eq!(
            at(Fit::Fill, (400, 200), -50, 900),
            [255, 0, 0, 255],
            "за краем экрана"
        );
    }
    #[test]
    fn blending_starts_and_ends_exactly() {
        let mut a = Pixmap::new(2, 2).unwrap();
        a.fill(tiny_skia::Color::from_rgba8(10, 200, 30, 255));
        let mut b = Pixmap::new(2, 2).unwrap();
        b.fill(tiny_skia::Color::from_rgba8(250, 0, 90, 255));
        assert_eq!((blend(&a, &b, 0.0), blend(&a, &b, 1.0)), (a.clone(), b));
    }
}
