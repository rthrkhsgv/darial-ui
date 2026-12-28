//! Шар с сеткой материков: где что на нём видно и как это нарисовать. Ничего от Windows.
use crate::ink::{dot, fill, ring, stroke};
use smooth_shapes::color::Color;
use std::sync::OnceLock;
use tiny_skia::*;

type V = [f32; 3];
pub struct Mesh {
    pub nodes: Vec<V>,
    pub edges: Vec<(u16, u16)>,
}
/// Долгота и широта в градусах.
/// Угол точки (x, y) с ошибкой около тысячной градуса: на каждую точку шара настоящий считался бы слишком долго.
fn angle(y: f32, x: f32) -> f32 {
    let (a, b) = (x.abs(), y.abs());
    let t = a.min(b) / a.max(b).max(1e-9);
    let s = t * t;
    let v = t * (0.999_997_7 + s * (-0.332_994_6 + s * (0.194_635_9 + s * (-0.116_432_9 + s * (0.059_308_86 - s * 0.012_323_95)))));
    let v = if b > a { std::f32::consts::FRAC_PI_2 - v } else { v };
    let v = if x < 0.0 { std::f32::consts::PI - v } else { v };
    if y < 0.0 {
        -v
    } else {
        v
    }
}
pub fn vec(lon: f32, lat: f32) -> V {
    let (sl, cl) = lon.to_radians().sin_cos();
    let (sa, ca) = lat.to_radians().sin_cos();
    [ca * cl, ca * sl, sa]
}
pub fn dot3(a: V, b: V) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn mesh() -> &'static Mesh {
    static M: OnceLock<Mesh> = OnceLock::new();
    M.get_or_init(|| {
        let mut l = include_str!("../data/mesh.txt").lines().skip(1).map(|l| l.split(' ').filter_map(|n| n.parse::<i32>().ok()).collect::<Vec<_>>());
        let (n, e) = (l.next().unwrap_or_default(), l.next().unwrap_or_default());
        Mesh { nodes: n.chunks_exact(2).map(|c| vec(c[0] as f32 / 100.0, c[1] as f32 / 100.0)).collect(), edges: e.chunks_exact(2).map(|c| (c[0] as u16, c[1] as u16)).collect() }
    })
}
/// Суша на карте 1200×600, где край листа — 180-й меридиан.
fn land() -> &'static (u32, u32, Vec<u8>) {
    static L: OnceLock<(u32, u32, Vec<u8>)> = OnceLock::new();
    L.get_or_init(|| image::load_from_memory(include_bytes!("../data/land.png")).map(|i| i.to_luma8()).map(|i| (i.width(), i.height(), i.into_raw())).unwrap_or((1, 1, vec![0])))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Skin {
    /// Точки и линии.
    #[default]
    Net,
    /// Сплошная суша и градусная сетка.
    Solid,
}

/// Какая точка смотрит на нас: долгота и широта в градусах. Север всегда сверху, так понятнее.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Turn {
    pub lon: f32,
    pub lat: f32,
}
pub fn wrap(a: f32) -> f32 {
    (a + 180.0).rem_euclid(360.0) - 180.0
}
impl Turn {
    /// Направления «вправо», «вверх» и «на нас».
    fn axes(self) -> [V; 3] {
        let f = vec(self.lon, self.lat);
        let (s, c) = self.lon.to_radians().sin_cos();
        let r = [-s, c, 0.0];
        let u = [f[1] * r[2] - f[2] * r[1], f[2] * r[0] - f[0] * r[2], f[0] * r[1] - f[1] * r[0]];
        [r, u, f]
    }
    /// Сдвиг пальцем на `dx`, `dy` точек по шару радиуса `r`.
    pub fn roll(self, dx: f32, dy: f32, r: f32) -> Turn {
        Turn { lon: wrap(self.lon - (dx / r).to_degrees()), lat: (self.lat + (dy / r).to_degrees()).clamp(-80.0, 80.0) }
    }
    /// Между двумя поворотами кратчайшей дорогой.
    pub fn toward(self, o: Turn, t: f32) -> Turn {
        Turn { lon: wrap(self.lon + wrap(o.lon - self.lon) * t), lat: self.lat + (o.lat - self.lat) * t }
    }
}

#[derive(Clone, Copy)]
pub struct Ball {
    pub x: f32,
    pub y: f32,
    pub r: f32,
    pub turn: Turn,
}
impl Ball {
    /// Где точка на картинке; третье число больше нуля, если она на нашей стороне.
    pub fn at(&self, v: V) -> (f32, f32, f32) {
        let [r, u, f] = self.turn.axes();
        (self.x + dot3(v, r) * self.r, self.y - dot3(v, u) * self.r, dot3(v, f))
    }
    /// Какая точка планеты под указателем.
    pub fn pick(&self, x: f32, y: f32) -> Option<V> {
        let (a, b) = ((x - self.x) / self.r, (self.y - y) / self.r);
        let q = 1.0 - a * a - b * b;
        if q < 0.0 {
            return None;
        }
        let (z, [r, u, f]) = (q.sqrt(), self.turn.axes());
        Some([0, 1, 2].map(|i| r[i] * a + u[i] * b + f[i] * z))
    }
}

/// Куда светит солнце: направление на точку, где оно сейчас в зените. `unix` — секунды по Гринвичу.
pub fn sun(unix: i64) -> V {
    // Хватает точности в градус: рисуется полутень.
    let days = unix as f64 / 86400.0 - 10957.5;
    let g = (357.529 + 0.985_600_28 * days).to_radians();
    let l = (280.459 + 0.985_647_36 * days + 1.915 * g.sin() + 0.020 * (2.0 * g).sin()).to_radians();
    let e = 23.44f64.to_radians();
    let dec = (e.sin() * l.sin()).asin();
    let ra = (e.cos() * l.sin()).atan2(l.cos());
    let gmst = (280.460_618_37 + 360.985_647_366_29 * days).to_radians();
    vec(wrap((ra - gmst).to_degrees() as f32), dec.to_degrees() as f32)
}

/// Светло ли там в этот час: солнце над горизонтом, с поправкой на его размер и преломление.
pub fn light(lat: f64, lon: f64, unix: i64) -> bool {
    dot3(sun(unix), vec(lon as f32, lat as f32)) > (-0.83f32).to_radians().sin()
}

pub struct Paints {
    pub line: Color,
    pub accent: Color,
}

/// Ночная сторона темнее.
fn night(p: &mut Pixmap, b: &Ball, sun: V) {
    let [r, u, f] = b.turn.axes();
    let s = [dot3(sun, r), dot3(sun, u), dot3(sun, f)];
    let (w, h) = (p.width() as i32, p.height() as i32);
    for y in ((b.y - b.r) as i32).max(0)..((b.y + b.r + 1.0) as i32).min(h) {
        for x in ((b.x - b.r) as i32).max(0)..((b.x + b.r + 1.0) as i32).min(w) {
            let (a, c) = ((x as f32 + 0.5 - b.x) / b.r, (b.y - y as f32 - 0.5) / b.r);
            let q = 1.0 - a * a - c * c;
            if q <= 0.0 {
                continue;
            }
            let lit = a * s[0] + c * s[1] + q.sqrt() * s[2];
            let t = ((0.10 - lit) / 0.28).clamp(0.0, 1.0);
            let dim = 1.0 - 0.46 * t * t * (3.0 - 2.0 * t);
            let o = ((y * w + x) * 4) as usize;
            for v in &mut p.data_mut()[o..o + 3] {
                *v = (*v as f32 * dim) as u8;
            }
        }
    }
}

/// Планета поверх готового стеклянного шара.
pub fn draw(p: &mut Pixmap, b: &Ball, skin: Skin, sun: Option<V>, c: &Paints, k: f32) {
    if let Some(s) = sun {
        night(p, b, s);
    }
    match skin {
        Skin::Net => net(p, b, sun, c, k),
        Skin::Solid => solid(p, b, sun, c, k),
    }
}
fn net(p: &mut Pixmap, b: &Ball, sun: Option<V>, c: &Paints, k: f32) {
    let m = mesh();
    let seen: Vec<_> = m.nodes.iter().map(|v| b.at(*v)).collect();
    let day = |i: usize| sun.map_or(1.0, |s| 0.62 + 0.38 * ((dot3(m.nodes[i], s) + 0.12) / 0.3).clamp(0.0, 1.0));
    // Линии одной глубины рисуются одним движением: так быстрее. Обратная сторона первой.
    const STEPS: usize = 6;
    for side in [false, true] {
        let mut heap: Vec<PathBuilder> = (0..STEPS).map(|_| PathBuilder::new()).collect();
        for &(i, j) in &m.edges {
            let (i, j) = (i as usize, j as usize);
            let (a, o) = (seen[i], seen[j]);
            let z = (a.2 + o.2) / 2.0;
            if (z > 0.0) != side {
                continue;
            }
            let lit = z.abs().min(1.0).sqrt() * (day(i) + day(j)) / 2.0;
            let n = ((lit * STEPS as f32) as usize).min(STEPS - 1);
            heap[n].move_to(a.0, a.1);
            heap[n].line_to(o.0, o.1);
        }
        for (n, h) in heap.into_iter().enumerate() {
            let t = (n as f32 + 0.6) / STEPS as f32;
            let a = if side { 0.22 + 0.55 * t } else { 0.05 + 0.10 * t };
            if let Some(h) = h.finish() {
                stroke(p, &h, (if side { 0.85 } else { 0.7 }) * k, c.line.alpha(a));
            }
        }
        let mut heap: Vec<PathBuilder> = (0..STEPS).map(|_| PathBuilder::new()).collect();
        for (i, s) in seen.iter().enumerate().filter(|(_, s)| (s.2 > 0.0) == side) {
            let t = s.2.abs().min(1.0).sqrt() * day(i);
            heap[((t * STEPS as f32) as usize).min(STEPS - 1)].push_circle(s.0, s.1, if side { 0.75 + 0.65 * t } else { 0.8 } * k);
        }
        for (n, h) in heap.into_iter().enumerate() {
            let t = (n as f32 + 0.6) / STEPS as f32;
            if let Some(h) = h.finish() {
                fill(p, &h, c.line.alpha(if side { 0.35 + 0.62 * t } else { 0.10 + 0.10 * t }));
            }
        }
    }
}
fn solid(p: &mut Pixmap, b: &Ball, sun: Option<V>, c: &Paints, k: f32) {
    // Градусная сетка через пятнадцать градусов.
    for side in [false, true] {
        let mut g = PathBuilder::new();
        let mut run = |pts: &mut dyn Iterator<Item = V>| {
            let mut on = false;
            for v in pts {
                let (x, y, z) = b.at(v);
                if (z > 0.0) == side {
                    if on {
                        g.line_to(x, y)
                    } else {
                        g.move_to(x, y)
                    }
                    on = true;
                } else {
                    on = false;
                }
            }
        };
        for lon in (-180..180).step_by(15) {
            run(&mut (-75..=75).step_by(3).map(|a| vec(lon as f32, a as f32)));
        }
        for lat in (-75..=75).step_by(15) {
            run(&mut (-180..=180).step_by(4).map(|l| vec(l as f32, lat as f32)));
        }
        if let Some(g) = g.finish() {
            stroke(p, &g, 0.6 * k, c.line.alpha(if side { 0.20 } else { 0.06 }));
        }
    }
    let (lw, lh, map) = land();
    let [r, u, f] = b.turn.axes();
    let (w, h) = (p.width() as i32, p.height() as i32);
    let on = |v: V| {
        let (x, y) = ((angle(v[1], v[0]) / std::f32::consts::TAU + 0.5) * *lw as f32 - 0.5, (0.5 - angle(v[2], (1.0 - v[2] * v[2]).max(0.0).sqrt()) / std::f32::consts::PI) * *lh as f32 - 0.5);
        // Чуть выше нуля, чтобы дробная часть отбрасывалась в одну сторону без долгого округления.
        let (x0, y0) = ((x + 1.0) as i32 - 1, (y + 1.0) as i32 - 1);
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);
        let around = |x: i32| {
            if x < 0 {
                x + *lw as i32
            } else if x >= *lw as i32 {
                x - *lw as i32
            } else {
                x
            }
        };
        let g = |dx: i32, dy: i32| map[((y0 + dy).clamp(0, *lh as i32 - 1) * *lw as i32 + around(x0 + dx)) as usize] as f32 / 255.0;
        (g(0, 0) * (1.0 - fx) + g(1, 0) * fx) * (1.0 - fy) + (g(0, 1) * (1.0 - fx) + g(1, 1) * fx) * fy
    };
    for y in ((b.y - b.r) as i32).max(0)..((b.y + b.r + 1.0) as i32).min(h) {
        for x in ((b.x - b.r) as i32).max(0)..((b.x + b.r + 1.0) as i32).min(w) {
            let (a, o) = ((x as f32 + 0.5 - b.x) / b.r, (b.y - y as f32 - 0.5) / b.r);
            let q = 1.0 - a * a - o * o;
            if q <= 0.0 {
                continue;
            }
            let z = q.sqrt();
            let v = |z: f32| [0, 1, 2].map(|i| r[i] * a + u[i] * o + f[i] * z);
            let near = v(z);
            let day = sun.map_or(1.0, |s| 0.55 + 0.45 * ((dot3(near, s) + 0.12) / 0.3).clamp(0.0, 1.0));
            // У самого края шар смотрит на нас вскользь, суша там тает.
            let alpha = on(near) * (0.40 + 0.42 * z) * day + on(v(-z)) * 0.07;
            let edge = (q / 0.02).min(1.0);
            let alpha = (alpha * edge).min(0.92);
            let i = ((y * w + x) * 4) as usize;
            for (d, s) in p.data_mut()[i..i + 4].iter_mut().zip([c.line.r, c.line.g, c.line.b, 1.0]) {
                *d = (s * 255.0 * alpha + *d as f32 * (1.0 - alpha)).round() as u8;
            }
        }
    }
}
/// Город на шаре: точка, у выбранного ещё и кольцо.
pub fn mark(p: &mut Pixmap, b: &Ball, v: V, chosen: bool, c: &Paints, k: f32) {
    let (x, y, z) = b.at(v);
    if z <= 0.02 {
        return;
    }
    let a = (z * 4.0).min(1.0);
    dot(p, x, y, 4.6 * k, c.accent.alpha(0.30 * a));
    dot(p, x, y, 2.6 * k, c.accent.alpha(a));
    if chosen {
        dot(p, x, y, 1.2 * k, Color::WHITE.alpha(a));
        ring(p, x, y, 7.0 * k, 1.3 * k, c.accent.alpha(0.9 * a));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn winter_evenings_are_dark() {
        // Лозанна 28 декабря 2026: восход в 8:15, закат в 16:55, часы на час впереди Гринвича.
        let at = |h: i64, m: i64| light(46.52, 6.63, 1_798_416_000 + (h - 1) * 3600 + m * 60);
        assert!(!at(8, 0) && at(8, 30) && at(12, 0) && at(16, 40) && !at(17, 10) && !at(19, 0) && !at(3, 0));
        // Полярная ночь и полярный день.
        assert!(!light(78.2, 15.6, 1_798_416_000 + 11 * 3600) && light(78.2, 15.6, 1_782_000_000));
    }
    fn deg(v: V) -> (f32, f32) {
        (v[1].atan2(v[0]).to_degrees(), v[2].asin().to_degrees())
    }
    #[test]
    fn the_quick_angle_is_right() {
        for n in 0..720 {
            let a = (n as f32 / 2.0 - 180.0).to_radians();
            let (y, x) = a.sin_cos();
            assert!((angle(y, x) - y.atan2(x)).abs() < 2e-5, "{n}: {} {}", angle(y, x), y.atan2(x));
        }
        assert_eq!(angle(0.0, 0.0), 0.0);
    }
    #[test]
    fn a_point_is_picked_where_it_is_drawn() {
        let b = Ball { x: 120.0, y: 130.0, r: 100.0, turn: Turn { lon: 44.7, lat: 30.0 } };
        for (lo, la) in [(37.6, 55.8), (44.7, 43.0), (77.0, 20.0)] {
            let (x, y, z) = b.at(vec(lo, la));
            assert!(z > 0.0);
            let (a, o) = deg(b.pick(x, y).unwrap());
            assert!((a - lo).abs() < 0.1 && (o - la).abs() < 0.1);
        }
        assert!(b.pick(5.0, 5.0).is_none());
        let (x, y, _) = b.at(vec(44.7, 30.0));
        assert!((x - 120.0).abs() < 0.01 && (y - 130.0).abs() < 0.01);
        // Север сверху, восток справа.
        assert!(b.at(vec(44.7, 50.0)).1 < y && b.at(vec(60.0, 30.0)).0 > x);
    }
    #[test]
    fn the_surface_follows_the_finger() {
        let b = Ball { x: 0.0, y: 0.0, r: 100.0, turn: Turn { lon: 10.0, lat: 0.0 } };
        let t = b.turn.roll(20.0, 10.0, 100.0);
        assert!(t.lon < 10.0 && t.lat > 0.0);
        assert_eq!(Turn { lon: 170.0, lat: 0.0 }.toward(Turn { lon: -170.0, lat: 0.0 }, 0.5).lon.abs(), 180.0);
    }
    #[test]
    fn the_sun_stands_where_it_should() {
        // Полдень по Гринвичу в день летнего солнцестояния и в декабре.
        let (lon, lat) = deg(sun(1_781_956_800)); // 20 июня 2026, 12:00
        assert!(lon.abs() < 3.0 && (lat - 23.4).abs() < 0.3, "{lon} {lat}");
        let (lon, lat) = deg(sun(1_797_854_400)); // 21 декабря 2026, 12:00
        assert!(lon.abs() < 3.0 && (lat + 23.4).abs() < 0.3, "{lon} {lat}");
    }
    #[test]
    fn the_net_is_whole() {
        let m = mesh();
        assert!(m.nodes.len() > 400 && m.edges.len() > 800);
        assert!(m.edges.iter().all(|(a, b)| (*a as usize) < m.nodes.len() && (*b as usize) < m.nodes.len()));
    }
}
