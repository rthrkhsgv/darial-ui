//! Стекло любой формы: прямоугольник с круглыми углами и шар. Сквозь него видны размытые обои.
use crate::draw::{blur, paint, rounded, tint};
use image::RgbaImage;
use smooth_shapes::color::{accent, rgb, Color, Palette};
use tiny_skia::*;

/// Сколько настоящего фона просвечивает сквозь стекло сверх размытых обоев.
pub const CLEAR: f32 = 0.14;

pub fn palette(behind: Option<&RgbaImage>) -> Palette {
    let hue = behind.and_then(|b| accent(b)).unwrap_or(rgb(0x7aa2f7));
    let light = behind.map_or(0.0, |b| {
        let (sum, n) = b.pixels().step_by(97).fold((0.0, 0), |(s, n), p| (s + Color { r: p[0] as f32 / 255.0, g: p[1] as f32 / 255.0, b: p[2] as f32 / 255.0, a: 1.0 }.luminance(), n + 1));
        sum / n.max(1) as f32
    });
    Palette::new(light < 0.36, hue, 0.7)
}

/// Размытые обои под всей картинкой; из них вырезаются все куски стекла.
pub struct Frost {
    glass: Pixmap,
    sharp: Pixmap,
    pub palette: Palette,
    pub k: f32,
    pub clear: f32,
}
fn plain(w: u32, h: u32, c: Color) -> Pixmap {
    let mut p = Pixmap::new(w.max(1), h.max(1)).expect("размер больше нуля");
    p.fill(tint(c));
    p
}
impl Frost {
    pub fn new(w: u32, h: u32, k: f32, clear: f32, behind: Option<&RgbaImage>) -> Frost {
        let behind = behind.filter(|b| b.dimensions() == (w, h));
        let palette = palette(behind);
        let (mut glass, mut sharp) = (plain(w, h, palette.solid.alpha(1.0)), plain(w, h, palette.solid.alpha(1.0)));
        if let Some(b) = behind {
            for p in [&mut glass, &mut sharp] {
                p.data_mut().copy_from_slice(b.as_raw());
                p.data_mut().chunks_exact_mut(4).for_each(|p| p[3] = 255);
            }
            blur(glass.data_mut(), w as usize, h as usize, (11.0 * k) as usize);
            blur(sharp.data_mut(), w as usize, h as usize, (2.0 * k) as usize);
        }
        Frost { glass, sharp, palette, k, clear }
    }
    /// Почти непрозрачное.
    pub fn thick(self) -> Frost {
        Frost { clear: 0.03, ..self }
    }
    fn shadow(&self, p: &mut Pixmap, shape: &Path, deep: f32) {
        let mut s = Pixmap::new(p.width(), p.height()).expect("размер больше нуля");
        s.fill_path(shape, &paint(Color::BLACK.alpha(deep)), FillRule::Winding, Transform::from_translate(0.0, 4.0 * self.k), None);
        blur(s.data_mut(), p.width() as usize, p.height() as usize, (5.0 * self.k) as usize);
        let mut hole = paint(Color::BLACK);
        hole.blend_mode = BlendMode::DestinationOut;
        s.fill_path(shape, &hole, FillRule::Winding, Transform::identity(), None);
        p.draw_pixmap(0, 0, s.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
    }
    /// Карточка. `tone` подкрашивает стекло.
    pub fn pane(&self, p: &mut Pixmap, r: [f32; 4], round: f32, tone: Option<Color>) {
        let k = self.k;
        let shape = rounded(r[0], r[1], r[2], r[3], round);
        self.shadow(p, &shape, 0.30);
        let mut g = Pixmap::new(p.width(), p.height()).expect("размер больше нуля");
        let fill = Paint { shader: Pattern::new(self.glass.as_ref(), SpreadMode::Pad, FilterQuality::Nearest, 1.0, Transform::identity()), anti_alias: true, ..Default::default() };
        g.fill_path(&shape, &fill, FillRule::Winding, Transform::identity(), None);
        let dark = self.palette.dark;
        let veil = match tone {
            Some(c) => c.alpha(0.58),
            None => self.palette.solid.alpha(if dark { 0.42 } else { 0.50 }),
        };
        g.fill_path(&shape, &paint(veil), FillRule::Winding, Transform::identity(), None);
        // Сверху стекло чуть светлее: свет падает оттуда.
        let sheen = vec![GradientStop::new(0.0, tint(Color::WHITE.alpha(if dark { 0.075 } else { 0.20 }))), GradientStop::new(0.45, tint(Color::WHITE.alpha(0.0)))];
        if let Some(shader) = LinearGradient::new(Point::from_xy(0.0, r[1]), Point::from_xy(0.0, r[1] + r[3]), sheen, SpreadMode::Pad, Transform::identity()) {
            g.fill_path(&shape, &Paint { shader, anti_alias: true, ..Default::default() }, FillRule::Winding, Transform::identity(), None);
        }
        let look = PixmapPaint { opacity: 1.0 - self.clear, ..Default::default() };
        p.draw_pixmap(0, 0, g.as_ref(), &look, Transform::identity(), None);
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
        let Some(shape) = PathBuilder::from_circle(cx, cy, r) else { return };
        self.shadow(p, &shape, 0.42);
        let (w, h) = (p.width() as i32, p.height() as i32);
        let mut g = Pixmap::new(p.width(), p.height()).expect("размер больше нуля");
        let (sharp, soft) = (self.sharp.data(), self.glass.data());
        let dark = self.palette.dark;
        let solid = self.palette.solid;
        let base = [solid.r * 255.0, solid.g * 255.0, solid.b * 255.0];
        let (gw, gh) = (self.sharp.width() as i32, self.sharp.height() as i32);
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
                // Середина чистая, край матовый.
                let m = 0.55 + 0.45 * d.powi(3);
                let veil = if dark { 0.34 + 0.14 * d.powi(4) } else { 0.40 };
                // Свет слева сверху, тень снизу справа.
                let lit = (-dx * 0.45 - dy * 0.75 + z * 0.35).clamp(-1.0, 1.0);
                let gleam = 0.05 + 0.10 * lit.max(0.0).powi(2);
                let shade = 0.26 * (-lit).max(0.0) * d;
                // Тонкая светлая кромка и ещё одна у нижнего края: отражение.
                let rim = ((d - 0.955) / 0.045).clamp(0.0, 1.0).powi(2) * (0.16 + 0.42 * (0.5 - dy * 0.5)) + ((d - 0.80) / 0.2).clamp(0.0, 1.0).powi(3) * 0.12 * (0.5 + dy * 0.5);
                let white = (gleam + rim).min(0.9);
                let o = ((y * w + x) * 4) as usize;
                let a = cover * (1.0 - self.clear * (1.0 - d.powi(4)));
                for c in 0..3 {
                    let v = sharp[i + c] as f32 * (1.0 - m) + soft[i + c] as f32 * m;
                    let v = v * (1.0 - veil) + base[c] * veil;
                    let v = v * (1.0 - shade);
                    let v = v + (255.0 - v) * white;
                    g.data_mut()[o + c] = (v * a).round() as u8;
                }
                g.data_mut()[o + 3] = (255.0 * a).round() as u8;
            }
        }
        p.draw_pixmap(0, 0, g.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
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
