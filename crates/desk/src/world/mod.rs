//! Планета: стеклянный шар, который крутят. Щелчок по нему показывает город, время и погоду, звезда оставляет город на столе.
pub mod places;

use crate::days::Day;
use crate::globe::{self, dot3, vec, Ball, Paints, Skin, Turn};
use crate::host::{self, Cx, Field, Item, Spec, Widget};
use crate::ink::{self, bar, sign, sky, Ink, Sign, Weight};
use crate::say::{self, clock, tr};
use crate::sheet::Frost;
use places::{City, Local};
use serde_json::{json, Value};
use smooth_shapes::color::Color;
use std::any::Any;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Instant;
use tiny_skia::*;
use windows::core::*;

pub const CLASS: PCWSTR = w!("SmoothWorld");

const W: f32 = 268.0;
const R: f32 = 104.0;
const MID: (f32, f32) = (W / 2.0, 16.0 + R);
const LEFT: f32 = 14.0;
const HEAD: f32 = 236.0;
const HEAD_H: f32 = 60.0;
const ROW: f32 = 40.0;
const GAP: f32 = 7.0;
const FIND: [f32; 4] = [W - 50.0, 190.0, 34.0, 34.0];
const LIMIT: usize = 8;

const TICK: usize = 1;
const SPIN: usize = 2;
const AIR: usize = 3;
const BACK: usize = 4;
const ASK: usize = 5;
/// Подождать и начать крутиться самой.
const WAIT: usize = 7;
/// Как часто рисовать, когда планета крутится сама.
const FRAME: u32 = 40;

const NET: usize = 1;
const SOLID: usize = 2;
const NIGHT: usize = 3;
const HOME: usize = 4;
const SEARCH: usize = 5;
const WIDE: usize = 6;
const TURN: usize = 8;
const FAV: usize = 100;

#[derive(Clone, Copy, PartialEq)]
enum Spot {
    Ball,
    Find,
    Head,
    Star,
    Row(usize),
    /// Крестик у города на столе.
    Drop(usize),
    Hit(usize),
    None,
}
enum Motion {
    Still,
    /// Крутится сама после броска: градусов в секунду.
    Free(f32, f32, Instant),
    /// Поворачивается к городу.
    To(Turn, Turn, Instant),
    /// Медленно крутится сама: когда рисовали и с какой скоростью.
    Drift(Instant, f32),
}
/// Можно ли крутиться самой: так решил пользователь, и Windows не просит покоя или бережливости.
fn drifts() -> bool {
    crate::TURNS.load(std::sync::atomic::Ordering::Relaxed) && crate::win::moves() && !crate::win::saving()
}
/// Видна ли планета хоть краем из-под других окон.
fn seen() -> bool {
    let Some(h) = crate::Part::World.window() else { return false };
    let r = crate::win::place(h);
    let k = (r.right - r.left) as f32 / W;
    [(0.0, 0.0), (0.6, 0.0), (-0.6, 0.0), (0.0, 0.6), (0.0, -0.6)].iter().any(|(x, y)| crate::win::top_at(h, r.left + ((MID.0 + x * R) * k) as i32, r.top + ((MID.1 + y * R) * k) as i32))
}
struct Search {
    q: String,
    hits: Vec<City>,
    on: usize,
    waits: bool,
}
enum News {
    Air(Vec<(String, Local)>),
    Cities(String, Vec<City>),
}
/// Какие карточки на столе: раскрыт ли прогноз, сколько городов и сколько найдено.
type Cards = (bool, usize, Option<usize>);
pub struct World {
    ink: Rc<Ink>,
    frost: Option<Frost>,
    /// Одно стекло, без надписей: оно меняется, только когда меняются карточки или то, что под ними.
    panes: Option<(Cards, Pixmap)>,
    /// Всё, кроме самой планеты: на каждом кадре вращения это не перерисовывается.
    still: Option<Pixmap>,
    turn: Turn,
    motion: Motion,
    skin: Skin,
    night: bool,
    home: City,
    chosen: City,
    favs: Vec<City>,
    air: HashMap<String, Local>,
    /// Погода города из настроек: та же, что на панели. Не хранится.
    town: Option<Local>,
    /// Кому верит панель: если выбор сменился, остальные города надо спросить заново.
    source: String,
    search: Option<Search>,
    over: Spot,
    held: Spot,
    grab: (f32, f32),
    last: Vec<(f32, f32, Instant)>,
    moved: bool,
    /// Раскрыт ли прогноз выбранного города.
    wide: bool,
    rests: bool,
    /// Счёт кадров, чтобы изредка смотреть, не закрыта ли планета.
    look: u32,
    /// Насколько подвинуто время колёсиком, в секундах.
    shift: i64,
}

fn inside(r: [f32; 4], x: f32, y: f32) -> bool {
    x >= r[0] && y >= r[1] && x < r[0] + r[2] && y < r[1] + r[3]
}
fn head() -> [f32; 4] {
    [LEFT, HEAD, W - LEFT * 2.0, HEAD_H]
}
/// Прогноз: часы и дни.
const AHEAD_H: f32 = 164.0;
const HIT: f32 = 36.0;
fn hits(n: usize) -> [f32; 4] {
    [LEFT, HEAD + HEAD_H + GAP, W - LEFT * 2.0, n.max(1) as f32 * HIT + 12.0]
}
fn star() -> [f32; 4] {
    let h = head();
    [h[0] + h[2] - 34.0, h[1] + 12.0, 30.0, 36.0]
}

/// Город пользователя: из настроек погоды, а без них — известный город с тем же временем.
fn home() -> City {
    if let Some((name, lat, lon)) = say::from().and_then(|h| h.home.clone()) {
        let near = places::nearest(vec(lon, lat)).cloned();
        if let Some(n) = near {
            return if (n.lat - lat).abs() < 0.3 && (n.lon - lon).abs() < 0.4 { n } else { City { name, lat, lon, ..n } };
        }
    }
    let (now, here) = crate::win::clock_now();
    let all = places::cities();
    all.iter().filter(|c| c.known && c.shift(now, None) == here).max_by_key(|c| c.zone == "Europe/Moscow").or(all.first()).cloned().expect("города есть")
}

/// Погода прошлого раза, если ей меньше двух часов: после перезапуска не придётся ждать сеть.
fn remembered() -> HashMap<String, Local> {
    let v: Value = host::read("air.json").and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    let now = crate::win::clock_now().0;
    v["air"].as_object().into_iter().flatten().filter_map(|(k, a)| Some((k.clone(), Local::load(a)?))).filter(|x| (now - x.1.at).abs() < 7200).collect()
}

impl World {
    pub fn spec() -> Option<Spec> {
        let v: Value = host::read("world.json").and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        let home = home();
        let favs = match v["favourites"].as_array() {
            Some(a) => a.iter().filter_map(City::load).take(LIMIT).collect(),
            // Чтобы сразу было видно, зачем это: пара городов для начала.
            None => places::cities().iter().filter(|c| ["Asia/Tokyo", "America/New_York"].contains(&c.zone.as_str()) && c.known).fold(vec![], |mut a: Vec<City>, c| {
                if !a.iter().any(|o| o.zone == c.zone) {
                    a.push(c.clone());
                }
                a
            }),
        };
        let chosen = City::load(&v["chosen"]).unwrap_or(home.clone());
        let w = World {
            ink: host::ink()?,
            frost: None,
            panes: None,
            still: None,
            turn: Turn { lon: globe::wrap(chosen.lon - 70.0), lat: 10.0 },
            motion: Motion::Still,
            skin: if v["skin"] == "solid" { Skin::Solid } else { Skin::Net },
            night: v["night"].as_bool().unwrap_or(true),
            home,
            chosen,
            favs,
            air: remembered(),
            town: None,
            source: String::new(),
            search: None,
            over: Spot::None,
            held: Spot::None,
            grab: (0.0, 0.0),
            last: vec![],
            moved: false,
            shift: 0,
            wide: v["wide"].as_bool().unwrap_or(false),
            rests: false,
            look: 0,
        };
        Some(Spec { class: CLASS, title: "Planet", file: Some("world.txt"), remove: "Remove the planet", first: (300.0, 4.0), widget: Box::new(w) })
    }
    fn save(&self) {
        let v = json!({ "skin": if self.skin == Skin::Solid { "solid" } else { "net" }, "night": self.night, "wide": self.wide, "chosen": self.chosen.save(), "favourites": self.favs.iter().map(City::save).collect::<Vec<_>>() });
        host::write("world.json", &v.to_string());
    }
    fn row(&self, n: usize) -> [f32; 4] {
        let from = HEAD + HEAD_H + GAP + if self.wide { AHEAD_H + GAP } else { 0.0 };
        [LEFT, from + n as f32 * (ROW + GAP), W - LEFT * 2.0, ROW]
    }
    /// Погода города. О том, который в настройках, лучше знает панель.
    fn known(&self, c: &City) -> Option<&Local> {
        self.town.as_ref().filter(|t| self.now() - self.shift - t.at < 3 * 3600 && c.same(&self.home)).or_else(|| self.air.get(&c.key()))
    }
    fn unfold(&mut self, cx: &mut Cx) {
        self.wide ^= true;
        self.still = None;
        self.save();
        cx.resize();
    }
    fn degrees(t: f32) -> String {
        let t = if say::from().is_some_and(|h| h.fahrenheit) { t * 1.8 + 32.0 } else { t };
        let n = t.round() as i32;
        let mark = match n.signum() {
            -1 => "−",
            1 => "+",
            _ => "",
        };
        format!("{mark}{}°", n.abs())
    }
    fn paint_ahead(&self, p: &mut Pixmap, f: &Frost) {
        let (k, c, i) = (f.k, f.palette, &self.ink);
        let (y, w) = (HEAD + HEAD_H + GAP, W - LEFT * 2.0);
        let Some(Local { ahead: a, air, .. }) = self.known(&self.chosen) else {
            i.mid(p, tr("Asking for the forecast…"), Weight::Text, W / 2.0 * k, (y + AHEAD_H / 2.0) * k, 12.5 * k, c.dim);
            return;
        };
        let cell = (w - 20.0) / 7.0;
        let at = |n: usize| LEFT + 10.0 + (n as f32 + 0.5) * cell;
        let put = |p: &mut Pixmap, s: &str, x: f32, y: f32, size: f32, col| i.mid(p, s, Weight::Text, x * k, y * k, i.fit(s, Weight::Text, size * k, (cell - 2.0) * k), col);
        // Каждые три часа, начиная с ближайшего.
        let now = self.now() + self.chosen.shift(self.now(), Some(air));
        for (n, h) in a.hours.iter().filter(|h| h.at > now).step_by(3).take(7).enumerate() {
            let hour = h.at.rem_euclid(86400) / 3600;
            let label = if say::from().is_some_and(|h| h.half) { format!("{}{}", (hour + 11) % 12 + 1, if hour < 12 { "a" } else { "p" }) } else { format!("{hour:02}") };
            put(p, &label, at(n), y + 18.0, 10.5, c.dim);
            ink::weather(p, sky(h.code), h.day, at(n) * k, (y + 35.0) * k, 20.0 * k);
            put(p, &Self::degrees(h.temp), at(n), y + 60.0, 11.5, c.text);
        }
        bar(p, [(LEFT + 14.0) * k, (y + 70.0) * k, (w - 28.0) * k, 1.0 * k], 0.0, c.text.alpha(0.12));
        let today = Day::of(now.div_euclid(86400));
        for (n, d) in a.days.iter().filter(|d| d.day >= today).take(7).enumerate() {
            put(p, say::weekday_short(d.day.weekday()), at(n), y + 88.0, 10.5, if n == 0 { c.accent } else { c.dim });
            ink::weather(p, sky(d.code), true, at(n) * k, (y + 105.0) * k, 20.0 * k);
            put(p, &Self::degrees(d.high), at(n), y + 130.0, 11.5, c.text);
            put(p, &Self::degrees(d.low), at(n), y + 146.0, 11.0, c.dim);
        }
    }
    fn now(&self) -> i64 {
        crate::win::clock_now().0 + self.shift
    }
    fn ball(&self, k: f32) -> Ball {
        Ball { x: MID.0 * k, y: MID.1 * k, r: R * k, turn: self.turn }
    }
    fn spot(&self, x: f32, y: f32) -> Spot {
        if inside(FIND, x, y) {
            return Spot::Find;
        }
        if (x - MID.0).hypot(y - MID.1) < R {
            return Spot::Ball;
        }
        if let Some(s) = &self.search {
            let r = hits(s.hits.len());
            if inside(r, x, y) {
                return s.hits.get(((y - r[1] - 6.0) / HIT).max(0.0) as usize).map_or(Spot::None, |_| Spot::Hit(((y - r[1] - 6.0) / HIT).max(0.0) as usize));
            }
            return if inside(head(), x, y) { Spot::Find } else { Spot::None };
        }
        if inside(star(), x, y) {
            return Spot::Star;
        }
        if inside(head(), x, y) {
            return Spot::Head;
        }
        for n in 0..self.favs.len() {
            let r = self.row(n);
            if inside(r, x, y) {
                return if x > r[0] + r[2] - 24.0 && matches!(self.over, Spot::Row(_) | Spot::Drop(_)) { Spot::Drop(n) } else { Spot::Row(n) };
            }
        }
        Spot::None
    }
    fn fly(&mut self, cx: &mut Cx) {
        let to = Turn { lon: self.chosen.lon, lat: (self.chosen.lat * 0.75).clamp(-60.0, 60.0) };
        if crate::win::moves() {
            self.motion = Motion::To(self.turn, to, Instant::now());
            cx.timer(SPIN, Some(15));
        } else {
            self.turn = to;
        }
    }
    /// Постояла — может крутиться сама.
    fn idle(&self, ms: u32, cx: &mut Cx) {
        cx.timer(WAIT, (!self.rests && drifts()).then_some(ms));
    }
    fn choose(&mut self, c: City, cx: &mut Cx) {
        self.chosen = c;
        self.still = None;
        self.save();
        self.fly(cx);
        if self.known(&self.chosen).is_none() {
            let one = [self.chosen.clone()];
            cx.job(move || News::Air(places::local(&one)));
        }
        cx.redraw();
    }
    fn weather(&self, cx: &mut Cx) {
        let mut all: Vec<City> = vec![];
        for c in [&self.home, &self.chosen].into_iter().chain(&self.favs) {
            let told = self.town.is_some() && c.same(&self.home);
            if !told && !all.iter().any(|a| a.key() == c.key()) {
                all.push(c.clone());
            }
        }
        if !all.is_empty() {
            cx.job(move || News::Air(places::local(&all)));
        }
        cx.timer(AIR, Some(30 * 60_000));
    }
    fn starred(&self) -> Option<usize> {
        self.favs.iter().position(|c| c.same(&self.chosen))
    }
    fn toggle(&mut self, cx: &mut Cx) {
        match self.starred() {
            Some(n) => {
                self.favs.remove(n);
            }
            None if self.favs.len() < LIMIT => self.favs.push(self.chosen.clone()),
            None => {}
        }
        self.save();
        self.still = None;
        cx.resize();
    }
    fn look(&mut self, cx: &mut Cx) {
        self.shift = 0;
        self.search = Some(Search { q: String::new(), hits: self.favs.first().map(|_| vec![]).unwrap_or_default(), on: 0, waits: false });
        self.still = None;
        let p = self.frost.as_ref().map(|f| f.palette);
        let (back, ink) = p.map_or((Color::BLACK, Color::WHITE), |p| (p.solid.mix(p.text, 0.10), p.text));
        let h = head();
        cx.resize();
        cx.field(Some(Field { id: 1, at: [h[0] + 40.0, h[1] + 15.0, h[2] - 60.0, 30.0], text: String::new(), hint: tr("Any city").into(), size: 14.0, back, ink }));
    }
    fn stop(&mut self, cx: &mut Cx) {
        if self.search.take().is_some() {
            self.still = None;
            cx.field(None);
            cx.resize();
        }
    }
    fn tick(cx: &mut Cx) {
        cx.timer(TICK, Some(60_050 - crate::win::clock_ms() as u32 % 60_000));
    }
    /// Время в городе и подпись под названием.
    fn times(&self, c: &City) -> (String, String, i64) {
        let now = self.now();
        let (there, here) = (c.shift(now, self.known(c).map(|l| &l.air)), crate::win::clock_now().1);
        let local = now + there;
        let (day, today) = (Day::of(local.div_euclid(86400)), Day::of((now + here).div_euclid(86400)));
        let s = local.rem_euclid(86400);
        let mut note = vec![];
        match day.number() - today.number() {
            1 => note.push(tr("tomorrow").to_string()),
            -1 => note.push(tr("yesterday").to_string()),
            _ => {}
        }
        let d = there - here;
        if d != 0 {
            note.push(format!("{}{}", if d > 0 { "+" } else { "−" }, say::span(d.abs())));
        }
        (clock((s / 3600) as u32, (s / 60 % 60) as u32), note.join(" · "), s)
    }
    fn temp(&self, c: &City) -> Option<String> {
        self.known(c).map(|l| Self::degrees(l.air.temp))
    }
    fn weather_sign(&self, p: &mut Pixmap, c: &City, x: f32, y: f32, side: f32) {
        // Подвинутое время погоды не знает, но день там или ночь — знает.
        let up = dot3(vec(c.lon, c.lat), globe::sun(self.now())) > -0.01;
        let a = self.known(c).map(|l| &l.air);
        ink::weather(p, a.map_or(ink::Sky::Clear, |a| sky(a.code)), a.filter(|_| self.shift == 0).map_or(up, |a| a.day), x, y, side);
    }
    fn cards(&self) -> Cards {
        (self.wide, self.favs.len(), self.search.as_ref().map(|s| s.hits.len()))
    }
    fn glasses(&self, f: &Frost) -> Pixmap {
        let k = f.k;
        let (w, h) = self.size();
        let mut p = Pixmap::new((w * k).round() as u32, (h * k).round() as u32).expect("размер больше нуля");
        let mut pane = |r: [f32; 4], round: f32| f.pane(&mut p, r.map(|v| v * k), round * k, None);
        pane(head(), 20.0);
        if let Some(s) = &self.search {
            pane(hits(s.hits.len()), 18.0);
        } else {
            if self.wide {
                pane([LEFT, HEAD + HEAD_H + GAP, W - LEFT * 2.0, AHEAD_H], 18.0);
            }
            (0..self.favs.len()).for_each(|n| pane(self.row(n), 15.0));
        }
        f.ball(&mut p, MID.0 * k, MID.1 * k, R * k);
        p
    }
    /// Всё неподвижное, поверх стекла `p`.
    fn compose(&self, f: &Frost, mut p: Pixmap) -> Pixmap {
        let k = f.k;
        let c = f.palette;
        let i = &self.ink;
        let z = |r: [f32; 4]| r.map(|v| v * k);
        let r = head();
        if let Some(s) = &self.search {
            sign(&mut p, Sign::Search, (r[0] + 24.0) * k, (r[1] + r[3] / 2.0) * k, 18.0 * k, c.dim);
            bar(&mut p, z([r[0] + 36.0, r[1] + 12.0, r[2] - 50.0, 36.0]), 11.0 * k, c.solid.mix(c.text, 0.10));
            let l = hits(s.hits.len());
            if s.hits.is_empty() {
                let t = if s.waits {
                    tr("Searching…")
                } else if s.q.is_empty() {
                    tr("Type the name of a city")
                } else {
                    tr("No such city")
                };
                i.mid(&mut p, t, Weight::Text, W / 2.0 * k, (l[1] + 28.0) * k, 12.5 * k, c.dim);
            }
            for (n, city) in s.hits.iter().enumerate() {
                let y = l[1] + 6.0 + n as f32 * HIT;
                if n == s.on {
                    bar(&mut p, z([l[0] + 6.0, y, l[2] - 12.0, HIT]), 12.0 * k, c.text.alpha(0.10));
                }
                let room = l[2] - 90.0;
                let name = i.clip(&city.name, Weight::Bold, 13.0 * k, room * k);
                i.put(&mut p, &name, Weight::Bold, (l[0] + 18.0) * k, (y + 15.5) * k, 13.0 * k, c.text);
                i.put(&mut p, &i.clip(&city.country, Weight::Text, 11.0 * k, room * k), Weight::Text, (l[0] + 18.0) * k, (y + 29.0) * k, 11.0 * k, c.dim);
                i.right(&mut p, &self.times(city).0, Weight::Text, (l[0] + l[2] - 18.0) * k, (y + 22.5) * k, 13.5 * k, c.text);
            }
            return p;
        }
        let (time, note, _) = self.times(&self.chosen);
        let edge = (r[0] + r[2] - 36.0) * k;
        let big = i.fit(&time, Weight::Light, 23.0 * k, 70.0 * k);
        let room = r[2] - 46.0 - 36.0 - 8.0 - i.width(&time, Weight::Light, big) / k;
        self.weather_sign(&mut p, &self.chosen, (r[0] + 26.0) * k, (r[1] + 30.0) * k, 28.0 * k);
        let size = i.fit(&self.chosen.name, Weight::Bold, 14.5 * k, room * k).max(11.5 * k);
        i.put(&mut p, &i.clip(&self.chosen.name, Weight::Bold, size, room * k), Weight::Bold, (r[0] + 46.0) * k, (r[1] + 26.0) * k, size, c.text);
        let under = if self.shift != 0 {
            format!("{}{}", if self.shift > 0 { "+" } else { "−" }, say::span(self.shift.abs()))
        } else if note.is_empty() {
            self.chosen.country.clone()
        } else {
            note
        };
        let room = r[2] - 46.0 - 36.0 - 8.0 - self.temp(&self.chosen).map_or(0.0, |t| i.width(&t, Weight::Text, 12.5));
        i.put(&mut p, &i.clip(&under, Weight::Text, 11.5 * k, room * k), Weight::Text, (r[0] + 46.0) * k, (r[1] + 43.0) * k, 11.5 * k, if self.shift != 0 { c.accent } else { c.dim });
        i.right(&mut p, &time, Weight::Light, edge, (r[1] + 29.0) * k, big, c.text);
        if let Some(t) = self.temp(&self.chosen) {
            i.right(&mut p, &t, Weight::Text, edge, (r[1] + 46.0) * k, 12.5 * k, c.dim);
        }
        let s = star();
        let on = self.starred().is_some();
        let col = if on {
            c.accent.mix(Color::WHITE, 0.15)
        } else if self.over == Spot::Star {
            c.text
        } else {
            c.faint
        };
        sign(&mut p, Sign::Star(on), (s[0] + s[2] / 2.0) * k, (s[1] + s[3] / 2.0) * k, 19.0 * k, col);
        if self.wide {
            self.paint_ahead(&mut p, f);
        }
        for (n, city) in self.favs.iter().enumerate() {
            let r = self.row(n);
            let y = r[1] + r[3] / 2.0;
            if matches!(self.over, Spot::Row(m) | Spot::Drop(m) if m == n) {
                bar(&mut p, z([r[0] + 1.5, r[1] + 1.5, r[2] - 3.0, r[3] - 3.0]), 14.0 * k, c.text.alpha(0.06));
            }
            self.weather_sign(&mut p, city, (r[0] + 24.0) * k, y * k, 21.0 * k);
            let (time, _, _) = self.times(city);
            let mut end = r[0] + r[2] - 14.0;
            if matches!(self.over, Spot::Row(m) | Spot::Drop(m) if m == n) {
                sign(&mut p, Sign::Close, (end - 1.0) * k, y * k, 13.0 * k, if self.over == Spot::Drop(n) { c.text } else { c.faint });
                end -= 16.0;
            }
            i.right(&mut p, &time, Weight::Text, end * k, (y + 5.2) * k, 15.0 * k, c.text);
            let wide = i.width(&time, Weight::Text, 15.0 * k) / k + 10.0;
            let mut left = end - wide;
            if let Some(t) = self.temp(city) {
                i.right(&mut p, &t, Weight::Text, left * k, (y + 4.8) * k, 12.5 * k, c.dim);
                left -= i.width(&t, Weight::Text, 12.5 * k) / k + 8.0;
            }
            let from = r[0] + 43.0;
            i.put(&mut p, &i.clip(&city.name, Weight::Bold, 13.0 * k, (left - from) * k), Weight::Bold, from * k, (y + 4.8) * k, 13.0 * k, c.text);
        }
        p
    }
}

impl Widget for World {
    fn size(&self) -> (f32, f32) {
        let end = match &self.search {
            Some(s) => {
                let r = hits(s.hits.len());
                r[1] + r[3]
            }
            None if self.favs.is_empty() => HEAD + HEAD_H + if self.wide { GAP + AHEAD_H } else { 0.0 },
            None => {
                let r = self.row(self.favs.len() - 1);
                r[1] + r[3]
            }
        };
        (W, end + 16.0)
    }
    fn glass(&mut self, f: Frost) {
        self.frost = Some(f);
        self.panes = None;
        self.still = None;
    }
    fn draw(&mut self) -> Pixmap {
        let Some(f) = self.frost.take() else { return Pixmap::new(1, 1).expect("одна точка") };
        let still = self.still.take().unwrap_or_else(|| {
            let cards = self.cards();
            let glass = self.panes.take().filter(|g| g.0 == cards).map_or_else(|| self.glasses(&f), |g| g.1);
            let p = self.compose(&f, glass.clone());
            self.panes = Some((cards, glass));
            p
        });
        let mut p = still.clone();
        self.still = Some(still);
        let (k, b) = (f.k, self.ball(f.k));
        let c = Paints { line: if f.palette.dark { Color::WHITE } else { f.palette.text }, accent: f.palette.accent.mix(Color::WHITE, if f.palette.dark { 0.25 } else { 0.0 }) };
        globe::draw(&mut p, &b, self.skin, self.night.then(|| globe::sun(self.now())), &c, k);
        for v in self.favs.iter().filter(|v| !v.same(&self.chosen)) {
            globe::mark(&mut p, &b, vec(v.lon, v.lat), false, &c, k);
        }
        globe::mark(&mut p, &b, vec(self.chosen.lon, self.chosen.lat), true, &c, k);
        f.gleam(&mut p, b.x, b.y, b.r);
        let (x, y) = ((FIND[0] + FIND[2] / 2.0) * k, (FIND[1] + FIND[3] / 2.0) * k);
        f.pane(&mut p, [x - 14.0 * k, y - 14.0 * k, 28.0 * k, 28.0 * k], 14.0 * k, None);
        let on = self.over == Spot::Find;
        sign(&mut p, if self.search.is_some() { Sign::Close } else { Sign::Search }, x, y, 16.0 * k, if on { f.palette.text } else { f.palette.dim });
        self.frost = Some(f);
        p
    }
    fn start(&mut self, cx: &mut Cx) {
        self.fly(cx);
        if let Some(h) = say::from() {
            (h.town)();
        }
        // Сначала пусть ответит панель.
        cx.timer(AIR, Some(1500));
        Self::tick(cx);
    }
    /// Щелчок по карточке города раскрывает прогноз.
    fn tap(&mut self, x: f32, y: f32, cx: &mut Cx) {
        if self.spot(x, y) == Spot::Head {
            self.unfold(cx);
        }
    }
    fn rest(&mut self, on: bool, cx: &mut Cx) {
        self.rests = on;
        if on {
            self.motion = Motion::Still;
            for t in [TICK, SPIN, AIR, BACK, WAIT] {
                cx.timer(t, None);
            }
            self.shift = 0;
        } else {
            self.fresh(cx);
        }
    }
    fn press(&mut self, x: f32, y: f32, _: &mut Cx) -> bool {
        self.held = self.spot(x, y);
        self.grab = (x, y);
        self.moved = false;
        if self.held == Spot::Ball {
            // Снова сама — когда отпустят и отведут указатель.
            self.motion = Motion::Still;
            self.last = vec![(x, y, Instant::now())];
        }
        // За карточку с городом виджет двигают.
        !matches!(self.held, Spot::Head | Spot::None)
    }
    fn drag(&mut self, x: f32, y: f32, cx: &mut Cx) {
        if self.held != Spot::Ball {
            return;
        }
        self.moved |= (x - self.grab.0).hypot(y - self.grab.1) > 4.0;
        if self.moved {
            let (a, b, _) = *self.last.last().unwrap_or(&(x, y, Instant::now()));
            self.turn = self.turn.roll(x - a, y - b, R);
            self.last.push((x, y, Instant::now()));
            if self.last.len() > 6 {
                self.last.remove(0);
            }
            cx.redraw();
        }
    }
    fn release(&mut self, x: f32, y: f32, cx: &mut Cx) {
        let held = std::mem::replace(&mut self.held, Spot::None);
        if held == Spot::Ball {
            if !self.moved {
                if let Some(c) = self.ball(1.0).pick(x, y).and_then(places::nearest) {
                    self.stop(cx);
                    self.choose(c.clone(), cx);
                }
                return;
            }
            // Брошенная планета ещё катится. Если палец перед этим замер — нет.
            if let (Some(a), Some(b)) = (self.last.first(), self.last.last()) {
                let t = (b.2 - a.2).as_secs_f32();
                if t > 0.005 && b.2.elapsed().as_millis() < 60 && crate::win::moves() {
                    let (vx, vy) = ((b.0 - a.0) / t, (b.1 - a.1) / t);
                    if vx.hypot(vy) > 40.0 {
                        self.motion = Motion::Free(vx.clamp(-1600.0, 1600.0), vy.clamp(-900.0, 900.0), Instant::now());
                        cx.timer(SPIN, Some(15));
                    }
                }
            }
            return;
        }
        if held != self.spot(x, y) {
            return;
        }
        match held {
            Spot::Find if self.search.is_some() => self.stop(cx),
            Spot::Find => self.look(cx),
            Spot::Star => self.toggle(cx),
            Spot::Row(n) => {
                if let Some(c) = self.favs.get(n).cloned() {
                    self.choose(c, cx);
                }
            }
            Spot::Drop(n) if n < self.favs.len() => {
                self.favs.remove(n);
                self.save();
                self.still = None;
                self.over = Spot::None;
                cx.resize();
            }
            Spot::Hit(n) => self.take(n, cx),
            _ => {}
        }
    }
    fn over(&mut self, at: Option<(f32, f32)>, cx: &mut Cx) {
        let new = at.map_or(Spot::None, |(x, y)| self.spot(x, y));
        if new != self.over {
            let quiet = |s: Spot| matches!(s, Spot::Ball | Spot::None | Spot::Head);
            if !(quiet(new) && quiet(self.over)) {
                self.still = None;
                if let (Spot::Hit(n), Some(s)) = (new, &mut self.search) {
                    s.on = n;
                }
                cx.redraw();
            }
            self.over = new;
        }
    }
    /// Колёсико двигает время: видно, который час будет там, когда здесь станет столько-то.
    fn wheel(&mut self, n: f32, _: f32, _: f32, cx: &mut Cx) {
        if self.search.is_some() {
            return;
        }
        self.shift = (self.shift + (n.signum() as i64) * 1800).clamp(-86400, 86400);
        self.still = None;
        cx.timer(BACK, Some(8000));
        cx.redraw();
    }
    fn timer(&mut self, id: usize, cx: &mut Cx) {
        match id {
            TICK => {
                self.still = None;
                Self::tick(cx);
                cx.redraw();
            }
            SPIN => {
                match self.motion {
                    Motion::Still => {}
                    Motion::Drift(since, v) => {
                        let dt = since.elapsed().as_secs_f32().min(0.2);
                        // Под указателем замирает, иначе в город не попасть.
                        let to = if self.over == Spot::Ball || self.search.is_some() || !drifts() { 0.0 } else { crate::SPEED.load(std::sync::atomic::Ordering::Relaxed) as f32 / 10.0 };
                        let v = v + (to - v) * (1.0 - (-3.0 * dt).exp());
                        self.turn.lon = globe::wrap(self.turn.lon - v * dt);
                        self.look = (self.look + 1) % 20;
                        self.motion = if v < 0.05 && to == 0.0 || self.look == 0 && !seen() { Motion::Still } else { Motion::Drift(Instant::now(), v) };
                    }
                    Motion::Free(vx, vy, since) => {
                        let dt = since.elapsed().as_secs_f32().min(0.05);
                        self.turn = self.turn.roll(vx * dt, vy * dt, R);
                        let slow = (-2.1 * dt).exp();
                        let (vx, vy) = (vx * slow, vy * slow);
                        self.motion = if vx.hypot(vy) < 5.0 { Motion::Still } else { Motion::Free(vx, vy, Instant::now()) };
                    }
                    Motion::To(from, to, since) => {
                        let t = (since.elapsed().as_secs_f32() / 0.9).min(1.0);
                        self.turn = from.toward(to, 1.0 - (1.0 - t).powi(3));
                        if t >= 1.0 {
                            self.motion = Motion::Still;
                        }
                    }
                }
                if matches!(self.motion, Motion::Still) {
                    cx.timer(SPIN, None);
                    self.idle(4000, cx);
                }
                cx.redraw();
            }
            AIR => {
                self.weather(cx);
            }
            WAIT if !drifts() || !matches!(self.motion, Motion::Still) => cx.timer(WAIT, None),
            // Пока крутиться незачем, таймер просто заглянет ещё раз.
            WAIT if self.held == Spot::None && self.over != Spot::Ball && self.search.is_none() && seen() => {
                cx.timer(WAIT, None);
                self.motion = Motion::Drift(Instant::now(), 0.0);
                cx.timer(SPIN, Some(FRAME));
            }
            BACK => {
                cx.timer(BACK, None);
                self.shift = 0;
                self.still = None;
                cx.redraw();
            }
            ASK => {
                cx.timer(ASK, None);
                if let Some(q) = self.search.as_ref().map(|s| s.q.clone()).filter(|q| q.trim().chars().count() > 1) {
                    cx.job(move || {
                        let all = places::ask(&q);
                        News::Cities(q, all)
                    });
                }
            }
            _ => {}
        }
    }
    fn typed(&mut self, _: usize, text: &str, cx: &mut Cx) {
        if let Some(s) = &mut self.search {
            s.q = text.into();
            s.hits = places::find(text);
            s.on = 0;
            s.waits = text.trim().chars().count() > 1;
            // Сеть спрашивается, когда перестали печатать.
            cx.timer(ASK, Some(350));
            self.still = None;
            cx.resize();
        }
    }
    fn arrow(&mut self, _: usize, down: bool, cx: &mut Cx) {
        if let Some(s) = self.search.as_mut().filter(|s| !s.hits.is_empty()) {
            s.on = if down { s.on + 1 } else { s.on + s.hits.len() - 1 } % s.hits.len();
            self.still = None;
            cx.redraw();
        }
    }
    fn enter(&mut self, _: usize, _: &str, cx: &mut Cx) {
        let on = self.search.as_ref().map_or(0, |s| s.on);
        self.take(on, cx);
    }
    fn left(&mut self, _: usize, _: &str, cx: &mut Cx) {
        // Щелчок по найденному городу тоже забирает клавиатуру у поля: список ещё нужен.
        if !matches!(self.over, Spot::Hit(_) | Spot::Find) {
            self.stop(cx);
        }
    }
    fn got(&mut self, r: Box<dyn Any + Send>, cx: &mut Cx) {
        match r.downcast::<News>().map(|n| *n) {
            Ok(News::Air(v)) => {
                if v.is_empty() {
                    // Сети нет: спросить ещё раз раньше обычного.
                    cx.timer(AIR, Some(2 * 60_000));
                }
                self.air.extend(v);
                let now = crate::win::clock_now().0;
                self.air.retain(|_, l| now - l.at < 6 * 3600);
                let all: serde_json::Map<String, Value> = self.air.iter().map(|(k, l)| (k.clone(), l.save())).collect();
                host::write("air.json", &json!({ "air": all }).to_string());
            }
            Ok(News::Cities(q, all)) => {
                let Some(s) = self.search.as_mut().filter(|s| s.q == q) else { return };
                s.waits = false;
                for c in all {
                    if s.hits.len() < 6 && !s.hits.iter().any(|o| o.same(&c)) {
                        s.hits.push(c);
                    }
                }
                self.still = None;
                return cx.resize();
            }
            Err(_) => return,
        }
        self.still = None;
        cx.redraw();
    }
    fn told(&mut self, text: &str, cx: &mut Cx) {
        let v: Value = serde_json::from_str(text).unwrap_or_default();
        self.town = Local::load(&v["town"]);
        let source = v["source"].as_str().unwrap_or("").to_string();
        if std::mem::replace(&mut self.source, source.clone()) != source && !self.rests {
            // Не сразу: при запуске этот же вопрос уже ждёт своей очереди.
            cx.timer(AIR, Some(300));
        }
        self.still = None;
        cx.redraw();
    }
    fn menu(&mut self, x: f32, y: f32) -> Vec<Item> {
        let mut all = vec![];
        if let Spot::Row(n) | Spot::Drop(n) = self.spot(x, y) {
            all.push(Item::new(FAV + n, tr("Remove the city from the desktop")));
            all.push(Item::line());
        } else {
            all.push(Item::check(FAV + 99, format!("{} — {}", self.chosen.name, tr("on the desktop")), self.starred().is_some()));
        }
        all.push(Item::check(WIDE, tr("Forecast"), self.wide));
        all.push(Item::new(SEARCH, tr("Find a city")));
        all.push(Item::new(HOME, tr("Back to my city")));
        all.push(Item::line());
        all.push(Item::check(NET, tr("Points and lines"), self.skin == Skin::Net));
        all.push(Item::check(SOLID, tr("Solid land"), self.skin == Skin::Solid));
        all.push(Item::check(NIGHT, tr("Day and night"), self.night));
        all.push(Item::check(TURN, tr("Turns by itself"), crate::TURNS.load(std::sync::atomic::Ordering::Relaxed)));
        all
    }
    fn chose(&mut self, id: usize, cx: &mut Cx) {
        match id {
            NET => self.skin = Skin::Net,
            SOLID => self.skin = Skin::Solid,
            NIGHT => self.night ^= true,
            TURN => {
                if let Some(h) = say::from() {
                    (h.turn)();
                }
                return;
            }
            HOME => return self.choose(self.home.clone(), cx),
            SEARCH => return self.look(cx),
            WIDE => return self.unfold(cx),
            n if n == FAV + 99 => return self.toggle(cx),
            n if n >= FAV && n - FAV < self.favs.len() => {
                self.favs.remove(n - FAV);
                self.still = None;
                self.save();
                return cx.resize();
            }
            _ => return,
        }
        self.save();
        cx.redraw();
    }
    fn fresh(&mut self, cx: &mut Cx) {
        if self.rests {
            return;
        }
        self.still = None;
        Self::tick(cx);
        // После сна погода устарела.
        cx.timer(AIR, Some(4000));
        if matches!(self.motion, Motion::Still) {
            self.idle(1500, cx);
        }
        cx.redraw();
    }
}
impl World {
    fn take(&mut self, n: usize, cx: &mut Cx) {
        if let Some(c) = self.search.as_ref().and_then(|s| s.hits.get(n)).cloned() {
            self.stop(cx);
            self.choose(c, cx);
        }
    }
}

pub fn run() {
    if let Some(s) = World::spec() {
        host::run(s);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::RgbaImage;

    fn full(k: f32) -> (World, Pixmap) {
        let fav: Vec<City> = places::cities().iter().filter(|c| c.known).step_by(7).take(LIMIT).cloned().collect();
        let home = home();
        let mut w = World {
            ink: host::ink().unwrap(),
            frost: None,
            panes: None,
            still: None,
            turn: Turn { lon: 40.0, lat: 20.0 },
            motion: Motion::Still,
            skin: Skin::Net,
            night: true,
            chosen: home.clone(),
            home,
            favs: fav,
            air: HashMap::new(),
            town: None,
            source: String::new(),
            search: None,
            over: Spot::None,
            held: Spot::None,
            grab: (0.0, 0.0),
            last: vec![],
            moved: false,
            wide: true,
            rests: false,
            look: 0,
            shift: 0,
        };
        w.glass(behind(&w, k));
        let p = w.draw();
        (w, p)
    }
    fn behind(w: &World, k: f32) -> Frost {
        let (a, b) = w.size();
        let (a, b) = ((a * k).round() as u32, (b * k).round() as u32);
        let wall = RgbaImage::from_fn(a, b, |x, y| image::Rgba([(x * 255 / a) as u8, (y * 255 / b) as u8, ((x / 9 + y / 7) % 2 * 90) as u8, 255]));
        Frost::new(a, b, k, crate::sheet::CLEAR, Some(&wall))
    }

    /// Стекло хранится между кадрами, но устаревшего на экране быть не должно.
    #[test]
    fn kept_glass_is_the_same_as_new() {
        let (mut w, _) = full(1.0);
        // Чтобы посреди проверки не сменилась минута, сравнивается только стекло и размер.
        for (wide, left) in [(true, 8), (false, 8), (false, 3), (true, 0)] {
            w.wide = wide;
            w.favs.truncate(left);
            let f = behind(&w, 1.0);
            w.glass(f);
            w.draw();
            w.over = Spot::Row(0);
            w.still = None;
            w.draw();
            let f = w.frost.take().unwrap();
            let kept = w.panes.as_ref().unwrap();
            assert_eq!(kept.0, w.cards());
            assert!(kept.1.data() == w.glasses(&f).data(), "{wide} {left}");
        }
    }

    /// Картинка для README: `PLANET=out.png cargo test -p smooth-desk -- --ignored portrait`.
    #[test]
    #[ignore = "рисует картинку"]
    fn portrait() {
        const K: f32 = 1.5;
        say::help(say::Help {
            tr: |s| s,
            code: || "en",
            month_year: |y, m| format!("{m:02}.{y}"),
            long_date: |y, m, d| format!("{d:02}.{m:02}.{y}"),
            weekday_short: |_| "",
            plural: |n, _, many| format!("{n} {many}"),
            span: |s| format!("{}h", s / 3600),
            get: |_| None,
            weather: |_| vec![],
            town: || (),
            tell: |_| false,
            digest: false,
            world: || (),
            turn: || {},
            liquid: std::env::var("LIQUID").ok().and_then(|v| v.parse().ok()),
            turns: false,
            speed: 8.0,
            font: None,
            half: false,
            fahrenheit: false,
            home: None,
        });
        let (mut w, _) = full(K);
        w.wide = false;
        let (a, h) = w.size();
        let (a, h) = ((a * K).round() as u32, ((h - (LIMIT - 2) as f32 * (ROW + GAP)) * K).round() as u32);
        // Ночное небо над грядами гор.
        let ridge = |x: f32, s: f32, up: f32| (0..6).map(|i| ((x / s + i as f32 * 1.7) * (1.9f32).powi(i)).sin() / (1.75f32).powi(i)).sum::<f32>() * up;
        let hills = [(0.52, 520.0, 46.0, [44, 42, 96]), (0.66, 380.0, 40.0, [33, 36, 78]), (0.82, 300.0, 34.0, [23, 27, 58])];
        let wide = 4 * a;
        let sky = RgbaImage::from_fn(wide, h, |x, y| {
            let (fx, fy) = (x as f32, y as f32 / h as f32);
            let mut c = [34.0 + 34.0 * fx / wide as f32, 38.0 - 6.0 * fy, 104.0 + 30.0 * fy].map(|v: f32| v as u8);
            for (at, s, up, col) in hills {
                if y as f32 > h as f32 * at - ridge(fx, s, up) {
                    c = col;
                }
            }
            image::Rgba([c[0], c[1], c[2], 255])
        });
        let mut all = Pixmap::new(wide, h).unwrap();
        all.data_mut().copy_from_slice(sky.as_raw());
        let find = |n: &str| places::cities().iter().find(|c| c.zone == n && c.known).cloned().unwrap();
        for (n, (zone, turn, skin)) in [
            ("Europe/Moscow", Turn { lon: 38.0, lat: 14.0 }, Skin::Net),
            ("America/New_York", Turn { lon: -78.0, lat: 14.0 }, Skin::Net),
            ("Asia/Tokyo", Turn { lon: 112.0, lat: 12.0 }, Skin::Net),
            ("Europe/London", Turn { lon: 18.0, lat: 22.0 }, Skin::Solid),
        ]
        .into_iter()
        .enumerate()
        {
            (w.turn, w.skin, w.chosen) = (turn, skin, find(zone));
            w.favs = ["Asia/Tokyo", "Europe/Paris", "America/Los_Angeles"].into_iter().filter(|z| *z != zone).take(2).map(find).collect();
            let (x, tall) = (n as u32 * a, (w.size().1 * K).round() as u32);
            let part = RgbaImage::from_fn(a, tall, |i, j| *sky.get_pixel(x + i, j.min(h - 1)));
            w.glass(Frost::new(a, tall, K, crate::sheet::CLEAR, Some(&part)));
            let p = w.draw();
            all.draw_pixmap(x as i32, 0, p.as_ref(), &tiny_skia::PixmapPaint::default(), tiny_skia::Transform::identity(), None);
        }
        all.save_png(std::env::var("PLANET").unwrap()).unwrap();
        std::process::exit(0);
    }

    /// Сколько уходит на кадр: `cargo test --release -p smooth-desk -- --ignored --nocapture how_long`.
    #[test]
    #[ignore = "меряет время"]
    fn how_long() {
        for k in [1.0, 1.5, 2.5] {
            let (mut w, _) = full(k);
            let time = |f: &mut dyn FnMut(usize)| {
                let t = Instant::now();
                (0..10).for_each(|n| f(n));
                t.elapsed().as_secs_f32() * 100.0
            };
            let over = time(&mut |n| {
                w.over = Spot::Row(n % LIMIT);
                w.still = None;
                w.draw();
            });
            let spin = time(&mut |n| {
                w.turn.lon = n as f32;
                w.draw();
            });
            let drag = time(&mut |_| {
                let f = behind(&w, k);
                w.glass(f);
                w.draw();
            });
            println!("k={k} {:?}: hover {over:.1} ms, spin {spin:.1} ms, drag {drag:.1} ms", w.size());
        }
    }
}
