//! Плитки рабочего стола: тёмное стекло, внутри значок, снизу имя. Здесь нет ничего от Windows.
use crate::draw::{blur, paint, px, rounded, tint};
use ab_glyph::{point, Font, FontVec, ScaleFont, VariableFont};
use image::RgbaImage;
use smooth_shapes::color::{rgb, Color, Palette};
use tiny_skia::*;

/// Размеры при масштабе 1.
const WIDE: f32 = 104.0;
pub const TILE: f32 = 66.0;
const TOP: f32 = 11.0;
const ROUND: f32 = 17.0;
const LABEL: f32 = 12.5;
const LINE: f32 = 16.0;
const THICK: f32 = 0.7;
const LABEL_TOP: f32 = TOP + TILE + 7.0;

/// Во сколько раз крупнее обычного. У маленьких плиток имена не мельчают: их бы никто не прочёл.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scale {
    pub tile: f32,
    pub text: f32,
}
impl Scale {
    /// Масштаб экрана и размер, выбранный в меню.
    pub fn new(screen: f32, chosen: f32) -> Scale {
        Scale { tile: screen * chosen, text: screen * chosen.max(1.0) }
    }
    /// Высота строки в целых точках, чтобы обе строки были одинаково чёткими.
    fn line(self) -> f32 {
        (LINE * self.text).round()
    }
    /// От края ячейки до плитки.
    pub fn side(self) -> f32 {
        (WIDE - TILE) / 2.0 * self.tile
    }
}

/// Шрифты по порядку: если буквы нет в первом, она берётся из следующего.
pub struct Fonts(pub Vec<FontVec>);
impl Fonts {
    pub fn add(&mut self, bytes: Vec<u8>, index: u32) {
        if let Ok(mut f) = FontVec::try_from_vec_and_index(bytes, index) {
            // Мелкое имя поверх обоев должно быть чуть плотнее обычного текста.
            f.set_variation(b"wght", 480.0);
            f.set_variation(b"opsz", 9.0);
            self.0.push(f);
        }
    }
    fn of(&self, c: char) -> Option<&FontVec> {
        self.0.iter().find(|f| f.glyph_id(c).0 != 0).or(self.0.first())
    }
    fn width(&self, s: &str, size: f32) -> f32 {
        s.chars().filter_map(|c| self.of(c).map(|f| f.as_scaled(px(f, size)).h_advance(f.glyph_id(c)))).sum()
    }
    /// Не больше двух строк; что не поместилось, заменяет многоточие.
    pub fn lines(&self, s: &str, size: f32, room: f32) -> Vec<String> {
        let mut out: Vec<String> = vec![];
        let mut rest = s.trim();
        while !rest.is_empty() && out.len() < 2 {
            if self.width(rest, size) <= room {
                out.push(rest.into());
                return out;
            }
            // Сколько букв входит и где среди них последний удобный разрыв.
            let (mut end, mut soft) = (0, 0);
            for (i, c) in rest.char_indices() {
                let next = i + c.len_utf8();
                if self.width(&rest[..next], size) > room {
                    break;
                }
                end = next;
                if c == ' ' || c == '-' || c == '_' || c > '\u{2E80}' {
                    soft = next;
                }
            }
            if end == 0 {
                end = rest.chars().next().map_or(0, char::len_utf8);
            }
            if out.len() == 1 {
                let mut cut = rest[..end].trim_end().to_string();
                while !cut.is_empty() && self.width(&cut, size) + self.width("…", size) > room {
                    cut.pop();
                }
                out.push(cut.trim_end().to_string() + "…");
                return out;
            }
            let at = if soft > 0 { soft } else { end };
            out.push(rest[..at].trim_end().into());
            rest = rest[at..].trim_start();
        }
        out
    }
    /// Ближайший кегль, при котором строчные буквы занимают целое число точек. Иначе верх и низ каждой буквы размыты.
    pub fn crisp(&self, size: f32) -> f32 {
        let Some(f) = self.0.first() else { return size };
        let tall = f.outline_glyph(f.glyph_id('x').with_scale(px(f, 100.0))).map_or(0.5, |o| (-o.px_bounds().min.y) / 100.0);
        let tall = if (0.3..0.8).contains(&tall) { tall } else { 0.5 };
        (tall * size).round().max(1.0) / tall
    }
    /// `thick` меньше единицы делает края плотнее: светлые буквы на тёмном без этого кажутся тоньше, чем они есть.
    #[allow(clippy::too_many_arguments)]
    fn draw(&self, p: &mut Pixmap, s: &str, mut x: f32, base: f32, size: f32, col: Color, thick: f32) {
        let (w, h) = (p.width() as i32, p.height() as i32);
        for c in s.chars() {
            let Some(f) = self.of(c) else { return };
            let scale = px(f, size);
            let id = f.glyph_id(c);
            if let Some(o) = f.outline_glyph(id.with_scale_and_position(scale, point(x, base))) {
                let b = o.px_bounds();
                o.draw(|gx, gy, cover| {
                    let (gx, gy) = (b.min.x as i32 + gx as i32, b.min.y as i32 + gy as i32);
                    if gx < 0 || gy < 0 || gx >= w || gy >= h {
                        return;
                    }
                    let a = (cover.clamp(0.0, 1.0).powf(thick) * col.a).clamp(0.0, 1.0);
                    let i = ((gy * w + gx) * 4) as usize;
                    for (d, c) in p.data_mut()[i..i + 4].iter_mut().zip([col.r, col.g, col.b, 1.0]) {
                        *d = (c * 255.0 * a + *d as f32 * (1.0 - a)).round() as u8;
                    }
                });
            }
            x += f.as_scaled(scale).h_advance(id);
        }
    }
}

/// Что лежит внутри стекла.
#[derive(Clone)]
pub enum Art {
    /// Ещё не загрузилось.
    Empty,
    Logo(Pixmap),
    /// Картинка пользователя: занимает всю плитку.
    Photo(Pixmap),
    Folder,
}
impl Art {
    /// Прозрачные поля у всех значков разные, поэтому они отрезаются.
    pub fn logo(i: &RgbaImage) -> Art {
        let seen = |p: &image::Rgba<u8>| p[3] > 12;
        let (mut l, mut t, mut r, mut b) = (u32::MAX, u32::MAX, 0, 0);
        for (x, y, p) in i.enumerate_pixels() {
            if seen(p) {
                (l, t, r, b) = (l.min(x), t.min(y), r.max(x + 1), b.max(y + 1));
            }
        }
        if l >= r || t >= b {
            return Art::Empty;
        }
        pixmap(&image::imageops::crop_imm(i, l, t, r - l, b - t).to_image()).map_or(Art::Empty, Art::Logo)
    }
    pub fn photo(i: &RgbaImage) -> Art {
        pixmap(i).map_or(Art::Empty, Art::Photo)
    }
}
fn pixmap(i: &RgbaImage) -> Option<Pixmap> {
    let mut p = Pixmap::new(i.width(), i.height())?;
    for (d, s) in p.data_mut().chunks_exact_mut(4).zip(i.pixels()) {
        let a = s[3] as u32;
        d.copy_from_slice(&[(s[0] as u32 * a / 255) as u8, (s[1] as u32 * a / 255) as u8, (s[2] as u32 * a / 255) as u8, s[3]]);
    }
    Some(p)
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct State {
    /// 0 — покой, 1 — указатель на плитке.
    pub hover: f32,
    pub down: bool,
    pub selected: bool,
    /// Сюда упадёт то, что тащат.
    pub target: bool,
    /// Вырезано или уже уезжает в другое окно.
    pub faint: bool,
    pub label: bool,
}

pub fn size(k: Scale) -> (u32, u32) {
    ((WIDE * k.tile).round() as u32, ((LABEL_TOP + 6.0) * k.tile + 2.0 * k.line()).round() as u32)
}

/// Пустая плитка: тень, стекло и блик. `behind` — обои ровно под всей ячейкой.
pub struct Glass {
    base: Pixmap,
    scale: Scale,
    accent: Color,
    /// Стекла нет, значок лежит на обоях.
    bare: bool,
    liquid: bool,
}
impl Glass {
    /// `veil` — насколько затемнить, в процентах; само `None` — без стекла вовсе.
    pub fn new(scale: Scale, behind: Option<&RgbaImage>, accent: Color, veil: Option<Option<u32>>) -> Glass {
        let ((w, h), k) = (size(scale), scale.tile);
        let mut base = Pixmap::new(w, h).expect("размер больше нуля");
        let Some(veil) = veil else { return Glass { base, scale, accent, bare: true, liquid: false } };
        let behind = behind.filter(|b| b.dimensions() == (w, h));
        let liquid = crate::sheet::liquid().filter(|_| behind.is_some());
        let veil = veil.map_or(liquid.map_or(0.62, |v| v * 0.6), |v| v as f32 / 100.0);
        // Чем прозрачнее стекло, тем меньше размыто то, что за ним.
        let soft = if liquid.is_some() { 1.2 } else { 2.0 + 7.0 * (veil / 0.62).min(1.0) };
        let (x, y, s) = (scale.side(), TOP * k, TILE * k);
        let shape = rounded(x, y, s, s, ROUND * k);
        base.fill_path(&shape, &paint(Color::BLACK.alpha(0.42)), FillRule::Winding, Transform::from_translate(0.0, 3.0 * k), None);
        blur(base.data_mut(), w as usize, h as usize, (3.0 * k) as usize);

        let pal = Palette::new(true, accent, 0.7);
        let mut glass = Pixmap::new(w, h).expect("размер больше нуля");
        match behind {
            Some(b) => {
                glass.data_mut().copy_from_slice(b.as_raw());
                glass.data_mut().chunks_exact_mut(4).for_each(|p| p[3] = 255);
                blur(glass.data_mut(), w as usize, h as usize, (soft * k) as usize);
                if liquid.is_none() {
                    glass.fill_rect(Rect::from_xywh(0.0, 0.0, w as f32, h as f32).unwrap(), &paint(rgb(0x14161d).alpha(veil)), Transform::identity(), None);
                }
            }
            None => glass.fill(tint(pal.solid.alpha(0.9))),
        }
        let mut hole = paint(Color::BLACK);
        hole.blend_mode = BlendMode::DestinationOut;
        base.fill_path(&shape, &hole, FillRule::Winding, Transform::identity(), None);
        if liquid.is_some() {
            crate::sheet::lens(&mut base, &glass, [x, y, s, s], ROUND * k, k, rgb(0x14161d).alpha(veil), false);
            return Glass { base, scale, accent, bare: false, liquid: true };
        }
        let fill = Paint { shader: Pattern::new(glass.as_ref(), SpreadMode::Pad, FilterQuality::Nearest, 1.0, Transform::identity()), anti_alias: true, ..Default::default() };
        base.fill_path(&shape, &fill, FillRule::Winding, Transform::identity(), None);
        // Свет сверху: стекло чуть выпуклое.
        if let Some(shader) = gradient(y, y + s, &[(0.0, Color::WHITE.alpha(0.13)), (0.5, Color::WHITE.alpha(0.03)), (1.0, Color::WHITE.alpha(0.0))]) {
            base.fill_path(&shape, &Paint { shader, anti_alias: true, ..Default::default() }, FillRule::Winding, Transform::identity(), None);
        }
        Glass { base, scale, accent, bare: false, liquid: false }
    }

    pub fn show(&self, fonts: &Fonts, art: &Art, name: &str, st: State) -> Pixmap {
        let k = self.scale.tile;
        let (w, h) = (self.base.width(), self.base.height());
        let mut p = Pixmap::new(w, h).expect("размер больше нуля");
        let (x, y, s) = (self.scale.side(), TOP * k, TILE * k);
        // Растёт под указателем и поддаётся под пальцем.
        let grow = if st.down { 0.96 } else { 1.0 + 0.055 * st.hover };
        let (cx, cy) = (x + s / 2.0, y + s / 2.0);
        let zoom = Transform::from_translate(-cx, -cy).post_scale(grow, grow).post_translate(cx, cy);
        let how = PixmapPaint { quality: if grow == 1.0 { FilterQuality::Nearest } else { FilterQuality::Bicubic }, opacity: 1.0, blend_mode: BlendMode::SourceOver };
        p.draw_pixmap(0, 0, self.base.as_ref(), &how, zoom, None);

        let shape = rounded(x, y, s, s, ROUND * k);
        match art {
            Art::Empty => {}
            Art::Logo(i) => {
                // Почти квадратный значок сам похож на плитку и может быть чуть больше.
                let side = s * if self.bare { 0.84 } else { 0.64 };
                put(&mut p, i, cx, cy, side, zoom);
            }
            Art::Photo(i) => {
                let (iw, ih) = (i.width() as f32, i.height() as f32);
                let inset = 4.0 * k;
                let side = s - 2.0 * inset;
                let f = (side / iw).max(side / ih);
                let at = Transform::from_scale(f, f).post_translate(cx - iw * f / 2.0, cy - ih * f / 2.0);
                let fill = Paint { shader: Pattern::new(i.as_ref(), SpreadMode::Pad, FilterQuality::Bicubic, 1.0, at), anti_alias: true, ..Default::default() };
                p.fill_path(&rounded(x + inset, y + inset, side, side, (ROUND - 4.0) * k), &fill, FillRule::Winding, zoom, None);
            }
            Art::Folder => folder(&mut p, cx, cy, s * if self.bare { 0.80 } else { 0.60 }, self.accent, zoom),
        }
        if st.hover > 0.0 || st.target {
            p.fill_path(&shape, &paint(Color::WHITE.alpha(0.07 * st.hover + if st.target { 0.12 } else { 0.0 })), FillRule::Winding, zoom, None);
        }
        // Рамка: блик по краю или выделение.
        let on = st.selected || st.target;
        let line = if on { 2.0 } else { 1.1 } * k;
        let edge = rounded(x + line / 2.0, y + line / 2.0, s - line, s - line, ROUND * k - line / 2.0);
        let stroke = Stroke { width: line, ..Default::default() };
        if on {
            p.stroke_path(&edge, &paint(self.accent.alpha(if st.target { 1.0 } else { 0.9 })), &stroke, zoom, None);
        } else if !(self.bare || self.liquid) || st.hover > 0.0 {
            let lift = if self.bare || self.liquid { st.hover } else { 1.0 + 0.6 * st.hover };
            let stops = [(0.0, Color::WHITE.alpha(0.34 * lift)), (0.5, Color::WHITE.alpha(0.08 * lift)), (1.0, Color::WHITE.alpha(0.14 * lift))];
            if let Some(shader) = gradient(y, y + s, &stops) {
                p.stroke_path(&edge, &Paint { shader, anti_alias: true, ..Default::default() }, &stroke, zoom, None);
            }
        }
        if st.label || st.hover > 0.0 || on {
            let show = if st.label || on { 1.0 } else { st.hover };
            self.label(&mut p, fonts, name, on, show);
        }
        if st.faint {
            p.data_mut().iter_mut().for_each(|v| *v = (*v as u32 * 45 / 100) as u8);
        }
        // Совсем прозрачные точки Windows пропускает насквозь, и щелчок между буквами ушёл бы в обои.
        let (l, r, b) = ((x - 6.0 * k) as u32, (x + s + 6.0 * k) as u32, (LABEL_TOP * k + 2.0 * self.scale.line()) as u32);
        for row in y as u32..b.min(h) {
            for q in &mut p.pixels_mut()[(row * w + l) as usize..(row * w + r.min(w)) as usize] {
                if q.alpha() == 0 {
                    *q = PremultipliedColorU8::from_rgba(0, 0, 0, 1).unwrap();
                }
            }
        }
        p
    }

    fn label(&self, p: &mut Pixmap, fonts: &Fonts, name: &str, on: bool, show: f32) {
        let (k, line) = (self.scale.text, self.scale.line());
        let top = LABEL_TOP * self.scale.tile;
        let size = fonts.crisp(LABEL * k);
        let lines = fonts.lines(name, size, WIDE * self.scale.tile - 6.0 * k);
        let mid = WIDE / 2.0 * self.scale.tile;
        let wide = lines.iter().map(|l| fonts.width(l, size)).fold(0.0, f32::max);
        if on && wide > 0.0 {
            let (w, h) = ((wide + 12.0 * k).min(mid * 2.0), lines.len() as f32 * line + 4.0 * k);
            p.fill_path(&rounded(mid - w / 2.0, top - k, w, h, 7.0 * k), &paint(self.accent.alpha(0.42)), FillRule::Winding, Transform::identity(), None);
        }
        let place = |i: usize, l: &str| (mid - fonts.width(l, size) / 2.0, (top + 12.5 * k).round() + i as f32 * line);
        // Имя должно читаться на любых обоях: под буквами мягкая тень.
        let mut shade = Pixmap::new(p.width(), p.height()).expect("размер больше нуля");
        for (i, l) in lines.iter().enumerate() {
            let (x, y) = place(i, l);
            fonts.draw(&mut shade, l, x, y + 0.6 * k, size, Color::BLACK.alpha(show), 1.0);
        }
        let (w, h) = (p.width() as usize, p.height() as usize);
        blur(shade.data_mut(), w, h, k.max(1.0) as usize);
        for _ in 0..2 {
            p.draw_pixmap(0, 0, shade.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
        }
        for (i, l) in lines.iter().enumerate() {
            let (x, y) = place(i, l);
            fonts.draw(p, l, x, y, size, Color::WHITE.alpha(show), THICK);
        }
    }
}

fn gradient(from: f32, to: f32, stops: &[(f32, Color)]) -> Option<Shader<'static>> {
    let stops = stops.iter().map(|(t, c)| GradientStop::new(*t, tint(*c))).collect();
    LinearGradient::new(Point::from_xy(0.0, from), Point::from_xy(0.0, to), stops, SpreadMode::Pad, Transform::identity())
}
/// Картинка целиком внутри квадрата, с тенью под ней.
fn put(p: &mut Pixmap, i: &Pixmap, cx: f32, cy: f32, side: f32, zoom: Transform) {
    let (iw, ih) = (i.width() as f32, i.height() as f32);
    let f = side / iw.max(ih);
    // Сильно уменьшенная за один раз картинка рябит, поэтому сначала она уменьшается честно.
    let small;
    let (src, f) = if f < 0.6 {
        let (w, h) = ((iw * f * 1.5).round().max(1.0) as u32, (ih * f * 1.5).round().max(1.0) as u32);
        let raw = RgbaImage::from_raw(i.width(), i.height(), i.data().to_vec()).expect("размер тот же");
        let r = image::imageops::resize(&raw, w, h, image::imageops::FilterType::Triangle);
        let mut m = Pixmap::new(w, h).expect("размер больше нуля");
        m.data_mut().copy_from_slice(r.as_raw());
        small = m;
        (&small, side / w.max(h) as f32)
    } else {
        (i, f)
    };
    let at = Transform::from_scale(f, f).post_translate(cx - src.width() as f32 * f / 2.0, cy - src.height() as f32 * f / 2.0).post_concat(zoom);
    p.draw_pixmap(0, 0, src.as_ref(), &PixmapPaint { quality: FilterQuality::Bicubic, ..Default::default() }, at, None);
}
/// Своя папка в цвет обоев: жёлтая спорила бы со стеклом.
fn folder(p: &mut Pixmap, cx: f32, cy: f32, side: f32, accent: Color, zoom: Transform) {
    let (w, h) = (side, side * 0.78);
    let (x, y) = (cx - w / 2.0, cy - h / 2.0);
    let r = side * 0.115;
    let mix = |a: Color, b: Color, t: f32| Color { r: a.r + (b.r - a.r) * t, g: a.g + (b.g - a.g) * t, b: a.b + (b.b - a.b) * t, a: 1.0 };
    let fill = |p: &mut Pixmap, s: &Path, from: f32, to: f32, a: Color, b: Color| {
        if let Some(shader) = gradient(from, to, &[(0.0, a), (1.0, b)]) {
            p.fill_path(s, &Paint { shader, anti_alias: true, ..Default::default() }, FillRule::Winding, zoom, None);
        }
    };
    let (dark, light) = (mix(accent, Color::BLACK, 0.34), mix(accent, Color::WHITE, 0.22));
    fill(p, &rounded(x, y, w * 0.46, h * 0.4, r), y, y + h * 0.4, dark, dark);
    fill(p, &rounded(x, y + h * 0.12, w, h * 0.8, r), y, y + h, dark, dark);
    fill(p, &rounded(x, y + h * 0.25, w, h * 0.75, r), y + h * 0.25, y + h, light, accent);
    let line = side * 0.02;
    p.stroke_path(&rounded(x + line / 2.0, y + h * 0.25 + line / 2.0, w - line, h * 0.75 - line, r), &paint(Color::WHITE.alpha(0.28)), &Stroke { width: line, ..Default::default() }, zoom, None);
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fonts() -> Fonts {
        let mut f = Fonts(vec![]);
        for p in ["/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf", "Z:\\usr\\share\\fonts\\truetype\\dejavu\\DejaVuSans.ttf", "C:\\Windows\\Fonts\\segoeui.ttf"] {
            if let Ok(b) = std::fs::read(p) {
                f.add(b, 0);
            }
        }
        assert!(!f.0.is_empty());
        f
    }
    #[test]
    fn long_names_fit_into_two_lines() {
        let f = fonts();
        for s in ["Корзина", "Выкатка на сервер", "Очень длинное имя документа который никто не переименует.docx", "безпробеловисовсемоченьдлинноеимя.xlsx", "", "  ", "展开图与标识 二维码群 质量检验"]
        {
            let l = f.lines(s, 12.5, 94.0);
            assert!(l.len() <= 2 && l.iter().all(|l| f.width(l, 12.5) <= 94.5), "{s}: {l:?}");
            assert_eq!(l.is_empty(), s.trim().is_empty());
        }
        assert_eq!(f.lines("Выкатка на сервер", 12.5, 94.0), ["Выкатка на", "сервер"]);
        assert!(f.lines("Очень длинное имя документа который", 12.5, 94.0)[1].ends_with('…'));
    }
    #[test]
    fn small_tiles_have_readable_names() {
        let f = fonts();
        assert_eq!((size(Scale::new(1.0, 1.0)), size(Scale::new(1.0, 0.8)).0), ((104, 122), 83));
        for screen in [1.0, 1.25, 1.5, 2.0] {
            let (small, normal) = (Scale::new(screen, 0.8), Scale::new(screen, 1.0));
            assert_eq!(small.text, normal.text);
            // Две строки помещаются в ячейку.
            assert!(size(small).1 as f32 >= LABEL_TOP * small.tile + 2.0 * small.line() + 4.0 * small.tile);
            let s = f.crisp(LABEL * screen);
            assert!((s / (LABEL * screen) - 1.0).abs() < 0.09, "{s}");
            assert!((f.crisp(s) - s).abs() < 0.01);
        }
    }
    /// Посмотреть глазами: `TILES=куда.png`, шрифт — `FACE=файл.ttf`.
    #[test]
    #[ignore = "рисует картинку"]
    fn picture() {
        let mut f = Fonts(vec![]);
        f.add(std::fs::read(std::env::var("FACE").unwrap()).unwrap(), 0);
        let names = ["Панель управления", "Рабочие файлы", "Этот компьютер", "Яндекс Музыка", "Фотографии с моря", "Приложения"];
        let mut all = Pixmap::new(660, 260).unwrap();
        all.fill(tiny_skia::Color::BLACK);
        for (row, chosen) in [0.8, 1.0].into_iter().enumerate() {
            let scale = Scale::new(1.0, chosen);
            for (n, name) in names.iter().enumerate() {
                let p = Glass::new(scale, None, rgb(0x7aa2f7), Some(None)).show(&f, &Art::Folder, name, State { label: true, ..Default::default() });
                all.draw_pixmap((n * p.width() as usize) as i32, row as i32 * 120, p.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
            }
        }
        all.save_png(std::env::var("TILES").unwrap()).unwrap();
    }
    #[test]
    fn clicks_do_not_fall_through() {
        for (screen, chosen) in [(1.0, 1.0), (1.0, 0.8), (1.25, 1.0), (1.5, 0.8), (2.0, 1.5)] {
            let scale = Scale::new(screen, chosen);
            let k = scale.tile;
            let p = Glass::new(scale, None, rgb(0x7aa2f7), Some(None)).show(&fonts(), &Art::Folder, "Имя", State { label: true, ..Default::default() });
            let at = |x: f32, y: f32| p.pixel((x * k) as u32, (y * k) as u32).unwrap().alpha();
            assert!(at(52.0, 44.0) > 200 && at(52.0, 86.0) > 0 && at(22.0, 100.0) > 0);
            assert_eq!(at(2.0, 118.0), 0, "угол ячейки принадлежит рабочему столу");
        }
    }
    #[test]
    fn empty_edges_of_icons_go() {
        let mut i = RgbaImage::new(64, 64);
        for y in 20..30 {
            for x in 10..50 {
                i.put_pixel(x, y, image::Rgba([255, 0, 0, 255]));
            }
        }
        let Art::Logo(p) = Art::logo(&i) else { panic!() };
        assert_eq!((p.width(), p.height()), (40, 10));
        assert!(matches!(Art::logo(&RgbaImage::new(8, 8)), Art::Empty));
    }
}
