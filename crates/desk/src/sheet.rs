//! Стекло любой формы: прямоугольник с круглыми углами и шар. Сквозь него видны размытые обои.
use crate::draw::{blur, paint, rounded, tint};
use image::RgbaImage;
use smooth_shapes::color::{accent, rgb, Color, Palette};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::OnceLock;
use tiny_skia::*;

/// Сколько настоящего фона просвечивает сквозь стекло сверх размытых обоев.
pub const CLEAR: f32 = 0.14;

/// Жидкое ли стекло и насколько оно затемнено: 0 — обычное, иначе проценты плюс один.
static LIQUID: AtomicU32 = AtomicU32::new(0);
pub(crate) fn set_liquid(v: Option<f32>) -> bool {
    let v = v.map_or(0, |v| (v.clamp(0.0, 0.95) * 100.0).round() as u32 + 1);
    LIQUID.swap(v, Relaxed) != v
}
pub(crate) fn liquid() -> Option<f32> {
    LIQUID.load(Relaxed).checked_sub(1).map(|v| v as f32 / 100.0)
}

/// Насколько луч уходит вбок на разном расстоянии от края, в долях ширины скоса: закон Снеллиуса для выпуклого края.
fn bends() -> &'static [f32; 256] {
    static ALL: OnceLock<[f32; 256]> = OnceLock::new();
    ALL.get_or_init(|| {
        std::array::from_fn(|n| {
            let v = 1.0 - (n as f32 + 0.5) / 256.0;
            let round = 1.0 - v.powi(4);
            let (high, slope) = (round.powf(0.25), v.powi(3) * round.powf(-0.75));
            let falls = slope.atan();
            (high + 0.35) * (falls - (falls.sin() / 1.5).asin()).tan()
        })
    })
}
/// Насколько светло под стеклом, 0–1. Хватает одной точки из полусотни.
fn light(src: &Pixmap, r: [f32; 4]) -> f32 {
    let (w, h) = (src.width() as usize, src.height() as usize);
    let (mut sum, mut n) = (0, 0);
    for y in (r[1].max(0.0) as usize..((r[1] + r[3]) as usize).min(h)).step_by(7) {
        for x in (r[0].max(0.0) as usize..((r[0] + r[2]) as usize).min(w)).step_by(7) {
            let i = (y * w + x) * 4;
            sum += src.data()[i..i + 3].iter().map(|v| *v as usize).sum::<usize>();
            n += 1;
        }
    }
    sum as f32 / (n.max(1) * 765) as f32
}
/// Линза: у краёв обои загибаются, как в толстом стекле, и чуть расслаиваются на цвета; свет ложится наискосок.
/// `src` — обои под всей картинкой `p`, уже размытые, сколько нужно. `veil` — чем стекло подкрашено; `words` — на нём пишут, так что подкрасить можно и сильнее.
pub(crate) fn lens(p: &mut Pixmap, src: &Pixmap, r: [f32; 4], round: f32, k: f32, veil: Color, words: bool) {
    let (w, h) = (p.width() as i32, p.height() as i32);
    if (src.width() as i32, src.height() as i32) != (w, h) {
        return;
    }
    let (hw, hh) = (r[2] / 2.0, r[3] / 2.0);
    let (cx, cy, round) = (r[0] + hw, r[1] + hh, round.min(hw).min(hh));
    let bezel = (22.0 * k).min(hw).min(hh).max(1.0);
    let (bends, from) = (bends(), src.data());
    let behind = light(src, r);
    let (shine, fog) = smooth_shapes::color::in_the_dark(behind);
    let veil = if words { veil.alpha(smooth_shapes::color::legible(veil.luminance() < 0.5, behind, veil.a)) } else { veil };
    let tone = [veil.r * 255.0, veil.g * 255.0, veil.b * 255.0];
    let take = |x: f32, y: f32, c: usize| {
        let (x, y) = ((x - 0.5).clamp(0.0, (w - 1) as f32), (y - 0.5).clamp(0.0, (h - 1) as f32));
        let (a, b) = (x as i32, y as i32);
        let (u, v) = (x - a as f32, y - b as f32);
        let at = |x: i32, y: i32| from[((y.min(h - 1) * w + x.min(w - 1)) * 4) as usize + c] as f32;
        (at(a, b) * (1.0 - u) + at(a + 1, b) * u) * (1.0 - v) + (at(a, b + 1) * (1.0 - u) + at(a + 1, b + 1) * u) * v
    };
    for y in ((r[1] - 1.0) as i32).max(0)..((r[1] + r[3] + 2.0) as i32).min(h) {
        for x in ((r[0] - 1.0) as i32).max(0)..((r[0] + r[2] + 2.0) as i32).min(w) {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let (dx, dy) = (fx - cx, fy - cy);
            let (qx, qy) = (dx.abs() - hw + round, dy.abs() - hh + round);
            // Сколько до края и куда он смотрит.
            let deep = round - qx.max(0.0).hypot(qy.max(0.0)) - qx.max(qy).min(0.0);
            let cover = (deep + 0.5).clamp(0.0, 1.0);
            if cover <= 0.0 {
                continue;
            }
            let (nx, ny) = if qx > 0.0 && qy > 0.0 {
                let l = qx.hypot(qy).max(0.001);
                (qx / l * dx.signum(), qy / l * dy.signum())
            } else if qx > qy {
                (dx.signum(), 0.0)
            } else {
                (0.0, dy.signum())
            };
            let deep = deep.max(0.0);
            let u = (deep / bezel).min(1.0);
            let bend = if u < 1.0 { bends[(u * 256.0) as usize & 255] * bezel } else { 0.0 };
            // Свет слева сверху, его отражение справа снизу.
            let lit = -(nx * 0.55 + ny * 0.835);
            let (front, back) = (lit.max(0.0).powi(2), (-lit).max(0.0).powi(2));
            let edge = (1.0 - (deep - 0.75 * k).abs() / (0.85 * k)).max(0.0);
            let white = (edge * (0.16 + 0.80 * front + 0.50 * back) + (1.0 - u).powi(3) * (0.05 + 0.20 * front + 0.12 * back) + 0.02) * shine;
            let white = (white + fog).min(0.95);
            let i = ((y * w + x) * 4) as usize;
            let mut rgb = if bend > 0.0 { [(0, 0.92), (1, 1.0), (2, 1.08)].map(|(c, m)| take(fx - nx * bend * m, fy - ny * bend * m, c)) } else { [0, 1, 2].map(|c| from[i + c] as f32) };
            // Сквозь стекло цвета чуть сочнее.
            let grey = (rgb[0] + rgb[1] + rgb[2]) / 3.0;
            for (v, t) in rgb.iter_mut().zip(tone) {
                let c = (grey + (*v - grey) * 1.22).clamp(0.0, 255.0);
                let c = c * (1.0 - veil.a) + t * veil.a;
                *v = c + (255.0 - c) * white;
            }
            for (o, v) in p.data_mut()[i..i + 4].iter_mut().zip([rgb[0], rgb[1], rgb[2], 255.0]) {
                *o = (v * cover + *o as f32 * (1.0 - cover)).round() as u8;
            }
        }
    }
}

/// Главный цвет обоев. Нескольких тысяч точек для этого довольно.
pub fn hue(b: &RgbaImage) -> Option<Color> {
    // Шаг простой к ширине, иначе точки встали бы столбиками.
    let step = (b.as_raw().len() / 4 / 8000).max(1) | 1;
    let some: Vec<u8> = b.as_raw().chunks_exact(4).step_by(if b.width() as usize % step == 0 { step + 2 } else { step }).flatten().copied().collect();
    accent(&some)
}
pub fn palette(behind: Option<&RgbaImage>) -> Palette {
    let hue = behind.and_then(hue).unwrap_or(rgb(0x7aa2f7));
    let light = behind.map_or(0.0, |b| {
        let (sum, n) = b.pixels().step_by(97).fold((0.0, 0), |(s, n), p| (s + Color { r: p[0] as f32 / 255.0, g: p[1] as f32 / 255.0, b: p[2] as f32 / 255.0, a: 1.0 }.luminance(), n + 1));
        sum / n.max(1) as f32
    });
    Palette::new(light < 0.36, hue, 0.7)
}

/// Размытые обои под всей картинкой; из них вырезаются все куски стекла.
pub struct Frost {
    glass: Pixmap,
    /// Обои как есть: для шара они размываются слабее и только под ним.
    clean: Pixmap,
    pub palette: Palette,
    pub k: f32,
    pub clear: f32,
    /// Жидкое стекло: насколько затемнено.
    liquid: Option<f32>,
}
fn plain(w: u32, h: u32, c: Color) -> Pixmap {
    let mut p = Pixmap::new(w.max(1), h.max(1)).expect("размер больше нуля");
    p.fill(tint(c));
    p
}
/// Сильное размытие на уменьшенной картинке: глазу всё равно, а считать в десять раз меньше.
fn haze(p: &mut Pixmap, radius: usize) {
    let (w, h) = (p.width() as usize, p.height() as usize);
    let d = (radius / 5).clamp(1, 4);
    if d == 1 {
        return blur(p.data_mut(), w, h, radius);
    }
    let (sw, sh) = (w.div_ceil(d), h.div_ceil(d));
    let mut small = vec![0u8; sw * sh * 4];
    for (y, row) in small.chunks_exact_mut(sw * 4).enumerate() {
        for (x, o) in row.chunks_exact_mut(4).enumerate() {
            let mut sum = [0u32; 4];
            let (ye, xe) = (((y + 1) * d).min(h), ((x + 1) * d).min(w));
            for yy in y * d..ye {
                for v in p.data()[(yy * w + x * d) * 4..(yy * w + xe) * 4].chunks_exact(4) {
                    (0..4).for_each(|c| sum[c] += v[c] as u32);
                }
            }
            let n = ((ye - y * d) * (xe - x * d)) as u32;
            (0..4).for_each(|c| o[c] = ((sum[c] + n / 2) / n) as u8);
        }
    }
    blur(&mut small, sw, sh, (radius + d / 2) / d);
    // Обратно — плавно между соседними точками, иначе видны клетки.
    let spot = |i: usize, most: usize| {
        let v = ((i as f32 + 0.5) / d as f32 - 0.5).max(0.0);
        let a = (v as usize).min(most - 1);
        (a, (a + 1).min(most - 1), ((v - a as f32) * 256.0) as u32)
    };
    let across: Vec<_> = (0..w).map(|x| spot(x, sw)).collect();
    let mut line = vec![0u32; sw * 4];
    for (y, row) in p.data_mut().chunks_exact_mut(w * 4).enumerate() {
        let (a, b, t) = spot(y, sh);
        let (up, low) = (&small[a * sw * 4..(a + 1) * sw * 4], &small[b * sw * 4..(b + 1) * sw * 4]);
        line.iter_mut().zip(up).zip(low).for_each(|((l, u), v)| *l = *u as u32 * (256 - t) + *v as u32 * t);
        for (o, (a, b, t)) in row.chunks_exact_mut(4).zip(&across) {
            (0..4).for_each(|c| o[c] = ((line[a * 4 + c] * (256 - t) + line[b * 4 + c] * t + 32768) >> 16) as u8);
        }
    }
}
impl Frost {
    pub fn new(w: u32, h: u32, k: f32, clear: f32, behind: Option<&RgbaImage>) -> Frost {
        let behind = behind.filter(|b| b.dimensions() == (w, h));
        let palette = palette(behind);
        let liquid = liquid().filter(|_| behind.is_some());
        let (mut glass, mut clean) = (plain(w, h, palette.solid.alpha(1.0)), plain(w, h, palette.solid.alpha(1.0)));
        if let Some(b) = behind {
            for p in [&mut glass, &mut clean] {
                p.data_mut().copy_from_slice(b.as_raw());
                p.data_mut().chunks_exact_mut(4).for_each(|p| p[3] = 255);
            }
            haze(&mut glass, if liquid.is_some() { (2.5 * k) as usize } else { (11.0 * k) as usize });
        }
        // Сквозь линзу настоящий фон не показывается: рядом с изогнутыми обоями он двоился бы.
        Frost { glass, clean, palette, k, clear: if liquid.is_some() { 0.0 } else { clear }, liquid }
    }
    /// Почти непрозрачное.
    pub fn thick(self) -> Frost {
        Frost { clear: 0.03, liquid: self.liquid.map(|v| v.max(0.72)), ..self }
    }
    /// Кусок картинки `p` вокруг фигуры с запасом `more` и где он начинается. Рисовать на целом окне ради одной карточки долго.
    fn around(p: &Pixmap, shape: &Path, more: f32) -> Option<(Pixmap, i32, i32)> {
        let b = shape.bounds();
        let (x, y) = ((b.left() - more).floor().max(0.0), (b.top() - more).floor().max(0.0));
        let (r, d) = ((b.right() + more).ceil().min(p.width() as f32), (b.bottom() + more).ceil().min(p.height() as f32));
        Some((Pixmap::new((r - x).max(0.0) as u32, (d - y).max(0.0) as u32)?, x as i32, y as i32))
    }
    fn shadow(&self, p: &mut Pixmap, shape: &Path, deep: f32) {
        let soft = (5.0 * self.k) as usize;
        // Три прохода размытия расходятся на три радиуса.
        let Some((mut s, x, y)) = Self::around(p, shape, 3.0 * soft as f32 + 4.0 * self.k + 2.0) else { return };
        let at = Transform::from_translate(-x as f32, -y as f32);
        s.fill_path(shape, &paint(Color::BLACK.alpha(deep)), FillRule::Winding, at.post_translate(0.0, 4.0 * self.k), None);
        let (w, h) = (s.width() as usize, s.height() as usize);
        blur(s.data_mut(), w, h, soft);
        let mut hole = paint(Color::BLACK);
        hole.blend_mode = BlendMode::DestinationOut;
        s.fill_path(shape, &hole, FillRule::Winding, at, None);
        p.draw_pixmap(x, y, s.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
    }
    /// Карточка. `tone` подкрашивает стекло.
    pub fn pane(&self, p: &mut Pixmap, r: [f32; 4], round: f32, tone: Option<Color>) {
        let k = self.k;
        let shape = rounded(r[0], r[1], r[2], r[3], round);
        self.shadow(p, &shape, 0.30);
        if let Some(v) = self.liquid {
            return lens(p, &self.glass, r, round, k, tone.map_or(self.palette.solid.alpha(v), |c| c.alpha(v.max(0.34))), true);
        }
        let Some((mut g, x, y)) = Self::around(p, &shape, 1.0) else { return };
        let at = Transform::from_translate(-x as f32, -y as f32);
        let fill = Paint { shader: Pattern::new(self.glass.as_ref(), SpreadMode::Pad, FilterQuality::Nearest, 1.0, Transform::identity()), anti_alias: true, ..Default::default() };
        g.fill_path(&shape, &fill, FillRule::Winding, at, None);
        let dark = self.palette.dark;
        let veil = match tone {
            Some(c) => c.alpha(0.58),
            None => self.palette.solid.alpha(if dark { 0.42 } else { 0.50 }),
        };
        g.fill_path(&shape, &paint(veil), FillRule::Winding, at, None);
        // Сверху стекло чуть светлее: свет падает оттуда.
        let sheen = vec![GradientStop::new(0.0, tint(Color::WHITE.alpha(if dark { 0.075 } else { 0.20 }))), GradientStop::new(0.45, tint(Color::WHITE.alpha(0.0)))];
        if let Some(shader) = LinearGradient::new(Point::from_xy(0.0, r[1]), Point::from_xy(0.0, r[1] + r[3]), sheen, SpreadMode::Pad, Transform::identity()) {
            g.fill_path(&shape, &Paint { shader, anti_alias: true, ..Default::default() }, FillRule::Winding, at, None);
        }
        let look = PixmapPaint { opacity: 1.0 - self.clear, ..Default::default() };
        p.draw_pixmap(x, y, g.as_ref(), &look, Transform::identity(), None);
        let line = 1.1 * k;
        let edge = rounded(r[0] + line / 2.0, r[1] + line / 2.0, r[2] - line, r[3] - line, round - line / 2.0);
        self.rim(p, &edge, line, r[1], r[3]);
    }
    fn rim(&self, p: &mut Pixmap, edge: &Path, line: f32, y: f32, h: f32) {
        let (top, low) = if self.palette.dark { (0.42, 0.07) } else { (0.95, 0.35) };
        let stops = vec![GradientStop::new(0.0, tint(Color::WHITE.alpha(top))), GradientStop::new(0.5, tint(Color::WHITE.alpha(low))), GradientStop::new(1.0, tint(Color::WHITE.alpha(low * 2.0)))];
        if let Some(shader) = LinearGradient::new(Point::from_xy(0.0, y), Point::from_xy(0.0, y + h), stops, SpreadMode::Pad, Transform::identity()) {
            p.stroke_path(edge, &Paint { shader, anti_alias: true, ..Default::default() }, &Stroke { width: line, ..Default::default() }, Transform::identity(), None);
        }
    }
    /// Стеклянный шар: у края обои выгибаются, как в настоящей капле.
    pub fn ball(&self, p: &mut Pixmap, cx: f32, cy: f32, r: f32) {
        let (k, Some(shape)) = (self.k, PathBuilder::from_circle(cx, cy, r)) else { return };
        self.shadow(p, &shape, 0.42);
        let (w, h) = (p.width() as i32, p.height() as i32);
        let Some((mut g, left, top)) = Self::around(p, &shape, 2.0) else { return };
        let wide = g.width() as i32;
        let soft = self.glass.data();
        let few = (2.0 * k) as usize;
        let Some((mut sharp, sl, st)) = Self::around(&self.clean, &shape, 3.0 * few as f32 + 2.0) else { return };
        let (sw, sh) = (sharp.width() as i32, sharp.height() as i32);
        sharp.draw_pixmap(-sl, -st, self.clean.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
        blur(sharp.data_mut(), sw as usize, sh as usize, few);
        let sharp = sharp.data();
        let dark = self.palette.dark;
        let solid = self.palette.solid;
        let base = [solid.r * 255.0, solid.g * 255.0, solid.b * 255.0];
        let (gw, gh) = (self.clean.width() as i32, self.clean.height() as i32);
        for y in ((cy - r - 1.0) as i32).max(0)..((cy + r + 2.0) as i32).min(h) {
            for x in ((cx - r - 1.0) as i32).max(0)..((cx + r + 2.0) as i32).min(w) {
                let (dx, dy) = ((x as f32 + 0.5 - cx) / r, (y as f32 + 0.5 - cy) / r);
                let d = (dx * dx + dy * dy).sqrt();
                let cover = ((1.0 - d) * r + 0.5).clamp(0.0, 1.0);
                if cover <= 0.0 {
                    continue;
                }
                let d = d.min(1.0);
                let z = (1.0 - d * d).sqrt();
                // Преломление растёт к краю и там переворачивает картинку.
                let bend = 1.0 - 0.95 * d.powi(5) - 0.10 * (1.0 - d);
                let sx = ((cx + dx * r * bend) as i32).clamp(0, gw - 1);
                let sy = ((cy + dy * r * bend) as i32).clamp(0, gh - 1);
                let i = ((sy * gw + sx) * 4) as usize;
                let j = (((sy - st).clamp(0, sh - 1) * sw + (sx - sl).clamp(0, sw - 1)) * 4) as usize;
                // Середина чистая, край матовый.
                let m = 0.55 + 0.45 * d.powi(3);
                let veil = match self.liquid {
                    Some(v) => v * 0.8,
                    None if dark => 0.34 + 0.14 * d.powi(4),
                    None => 0.40,
                };
                // Свет слева сверху, тень снизу справа.
                let lit = (-dx * 0.45 - dy * 0.75 + z * 0.35).clamp(-1.0, 1.0);
                let gleam = 0.05 + 0.10 * lit.max(0.0).powi(2);
                let shade = 0.26 * (-lit).max(0.0) * d;
                // Тонкая светлая кромка и ещё одна у нижнего края: отражение.
                let rim = ((d - 0.955) / 0.045).clamp(0.0, 1.0).powi(2) * (0.16 + 0.42 * (0.5 - dy * 0.5)) + ((d - 0.80) / 0.2).clamp(0.0, 1.0).powi(3) * 0.12 * (0.5 + dy * 0.5);
                let white = (gleam + rim).min(0.9);
                let o = (((y - top) * wide + x - left) * 4) as usize;
                let a = cover * (1.0 - self.clear * (1.0 - d.powi(4)));
                for c in 0..3 {
                    let v = sharp[j + c] as f32 * (1.0 - m) + soft[i + c] as f32 * m;
                    let v = v * (1.0 - veil) + base[c] * veil;
                    let v = v * (1.0 - shade);
                    let v = v + (255.0 - v) * white;
                    g.data_mut()[o + c] = (v * a).round() as u8;
                }
                g.data_mut()[o + 3] = (255.0 * a).round() as u8;
            }
        }
        p.draw_pixmap(left, top, g.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
    }
    /// Блик поверх рисунка на шаре.
    pub fn gleam(&self, p: &mut Pixmap, cx: f32, cy: f32, r: f32) {
        let (gx, gy) = (cx - r * 0.30, cy - r * 0.62);
        let stops = vec![GradientStop::new(0.0, tint(Color::WHITE.alpha(0.34))), GradientStop::new(1.0, tint(Color::WHITE.alpha(0.0)))];
        let t = Transform::from_row(0.50, -0.20, 0.09, 0.24, gx, gy);
        if let Some(shader) = RadialGradient::new(Point::zero(), Point::zero(), r, stops, SpreadMode::Pad, t) {
            if let Some(o) = PathBuilder::from_circle(cx, cy, r - 1.0) {
                p.fill_path(&o, &Paint { shader, anti_alias: true, ..Default::default() }, FillRule::Winding, Transform::identity(), None);
            }
        }
    }
}
