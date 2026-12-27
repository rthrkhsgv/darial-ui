//! Календарь на столе: в любой день прямо здесь ставят дело, событие, будильник или день рождения.
mod feasts;
mod ring;
mod store;

use crate::days::{self, Day};
use crate::host::{self, Cx, Field, Item as Line, Spec, Widget};
use crate::ink::{bar, dot, ring as circle, sign, Ink, Sign, Weight};
use crate::say::{self, clock, plural, tr};
use crate::sheet::Frost;
use feasts::{Feast, Work, Year};
use serde_json::Value;
use smooth_shapes::color::{rgb, Color};
use std::any::Any;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use store::{Book, Every, Item, Kind};
use tiny_skia::Pixmap;
use windows::core::*;

pub const CLASS: PCWSTR = w!("SmoothCalendar");
pub const FILE: &str = "calendar.json";

const M: f32 = 14.0;
const IN: f32 = 14.0;
const CELL: (f32, f32) = (43.0, 35.0);
const WIDE: f32 = CELL.0 * 7.0 + IN * 2.0;
const W: f32 = WIDE + M * 2.0;
const GRID: f32 = M + 84.0;
const BELOW: f32 = GRID + CELL.1 * 6.0 + 10.0;
const LIST: f32 = BELOW + 54.0;
const ROW: f32 = 30.0;
const ADD_H: f32 = 46.0;
const SHOWN: usize = 5;

const TICK: usize = 1;
/// Пункты меню.
const TODAY: usize = 1;
const FEASTS: usize = 2;
const LOCAL: usize = 3;
const WAKE: usize = 4;
const ADD: usize = 10;
const EDIT: usize = 20;
const DELETE: usize = 21;
const TOMORROW: usize = 22;
const NOTIME: usize = 23;
const EVERY: usize = 30;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Spot {
    None,
    Prev,
    Next,
    Title,
    Cell(usize),
    Row(usize),
    Check(usize),
    Drop(usize),
    New(usize),
    Close,
}
/// Что показано под днём: своё или из панели, где его и правят.
enum Shown {
    Own(Item),
    Other(String, Option<u16>, Kind, bool),
}
/// Событие панели или чужого календаря, в секундах по местному времени.
#[derive(Clone, PartialEq)]
struct Foreign {
    title: String,
    start: i64,
    end: i64,
    all_day: bool,
}
impl Foreign {
    fn falls(&self, d: Day) -> bool {
        let (a, b) = (d.number() * 86400, (d.number() + 1) * 86400);
        self.start < b && (self.end > a || self.start >= a)
    }
}
struct News(String, i32, Option<Year>);

pub struct Calendar {
    ink: Rc<Ink>,
    frost: Option<Frost>,
    /// Одно стекло без надписей и высота, для которой оно: под мышью меняются только надписи.
    pane: Option<(f32, Pixmap)>,
    book: Book,
    years: HashMap<(String, i32), (Year, i64)>,
    asked: HashSet<(String, i32)>,
    country: String,
    near_ossetia: bool,
    /// Первое число показанного месяца.
    month: Day,
    day: Day,
    over: Spot,
    held: Spot,
    /// Что сейчас вписывают: новое этого вида или правка.
    typing: Option<(Kind, Option<u64>)>,
    top: usize,
    /// Дела и события самой панели.
    todos: Vec<(String, bool, Day)>,
    events: Vec<Foreign>,
    rests: bool,
    /// Что пришло за время игры.
    waiting: Vec<(u64, Day)>,
}

fn now() -> (Day, i64) {
    let (u, o) = crate::win::clock_now();
    let l = u + o;
    (Day::of(l.div_euclid(86400)), l.div_euclid(60))
}
fn inside(r: [f32; 4], x: f32, y: f32) -> bool {
    x >= r[0] && y >= r[1] && x < r[0] + r[2] && y < r[1] + r[3]
}
fn colour(k: Kind) -> Color {
    match k {
        Kind::Todo => rgb(0x6fb1ff),
        Kind::Event => rgb(0x8fdc9a),
        Kind::Alarm => rgb(0xffb65c),
        Kind::Birthday => rgb(0xff8fc0),
    }
}
fn picture(k: Kind) -> Sign {
    match k {
        Kind::Todo => Sign::Check,
        Kind::Event => Sign::Flag,
        Kind::Alarm => Sign::Bell,
        Kind::Birthday => Sign::Cake,
    }
}
fn named(k: Kind) -> &'static str {
    match k {
        Kind::Todo => tr("To-do"),
        Kind::Event => tr("Event"),
        Kind::Alarm => tr("Alarm"),
        Kind::Birthday => tr("Birthday"),
    }
}
fn hint(k: Kind) -> &'static str {
    match k {
        Kind::Todo => tr("Buy milk"),
        Kind::Event => tr("18:30 Dinner"),
        Kind::Alarm => tr("7:00 Get up"),
        Kind::Birthday => tr("Mum 1970"),
    }
}
fn country() -> String {
    use windows::Win32::System::Registry::*;
    let mut b = [0u16; 16];
    let mut n = size_of_val(&b) as u32;
    let ok = unsafe { RegGetValueW(HKEY_CURRENT_USER, w!(r"Control Panel\International\Geo"), w!("Name"), RRF_RT_REG_SZ, None, Some(b.as_mut_ptr() as _), Some(&mut n)) }.is_ok();
    let s = String::from_utf16_lossy(&b).trim_end_matches('\0').to_uppercase();
    if ok && s.len() == 2 {
        s
    } else if matches!(say::code(), "ru" | "os") {
        "RU".into()
    } else {
        String::new()
    }
}

impl Calendar {
    fn spec() -> Option<Spec> {
        let (today, minute) = now();
        let mut book = Book::parse(&host::read(FILE).unwrap_or_default());
        if book.seen == 0 {
            book.seen = minute;
        }
        let near = say::from().and_then(|h| h.home.as_ref()).is_some_and(|(_, lat, lon)| (lat - 43.0).abs() < 0.9 && (lon - 44.3).abs() < 1.0);
        let c = Calendar {
            ink: host::ink()?,
            frost: None,
            pane: None,
            book,
            years: feasts::remembered(),
            asked: HashSet::new(),
            country: country(),
            near_ossetia: near,
            month: Day { d: 1, ..today },
            day: today,
            over: Spot::None,
            held: Spot::None,
            typing: None,
            top: 0,
            todos: vec![],
            events: vec![],
            rests: false,
            waiting: vec![],
        };
        Some(Spec { class: CLASS, title: "Calendar", file: Some("calendar.txt"), remove: "Remove the calendar", first: (14.0, 190.0), widget: Box::new(c) })
    }
    fn save(&self) {
        host::write(FILE, &self.book.text());
    }
    /// Дела и события, которые заведены в самой панели.
    fn neighbours(&mut self) {
        let list = |f: &str| host::read(f).and_then(|s| serde_json::from_str::<Value>(&s).ok()).and_then(|v| v.as_array().cloned()).unwrap_or_default();
        let day = |v: &Value| v.as_str().and_then(Day::parse).or_else(|| Some(Day::new(v["y"].as_i64()? as i32, v["m"].as_i64()? as u8, v["d"].as_i64()? as u8)));
        self.todos = list("todos.json").iter().filter_map(|t| Some((t["text"].as_str()?.to_string(), t["done"].as_bool()?, day(&t["day"])?))).collect();
        let both = list("events.json").into_iter().chain(list("feeds.json"));
        self.events = both
            .filter_map(|t| {
                let start = t["start"].as_i64()?;
                Some(Foreign { title: t["title"].as_str()?.into(), start, end: t["end"].as_i64().unwrap_or(start), all_day: t["all_day"].as_bool().unwrap_or(false) })
            })
            .collect();
    }
    fn local(&self) -> bool {
        self.country == "RU" && self.book.local.unwrap_or(self.near_ossetia)
    }
    fn year(&self, y: i32) -> Year {
        self.years.get(&(self.country.clone(), y)).map(|x| x.0.clone()).unwrap_or_else(|| feasts::known(&self.country, y))
    }
    fn feasts(&self, y: i32) -> Vec<Feast> {
        if !self.book.feasts {
            return vec![];
        }
        let mut v = self.year(y).feasts;
        if self.local() {
            // Свой праздник в тот же день идёт первым.
            let mut own = feasts::ossetia(y);
            own.append(&mut v);
            v = own;
        }
        v
    }
    /// Праздники показанных лет, если их ещё не спрашивали или спрашивали давно.
    fn ask(&mut self, cx: &mut Cx) {
        if self.country.is_empty() || !self.book.feasts || self.rests {
            return;
        }
        let at = crate::win::clock_now().0;
        for y in [self.month.y, self.month.months(1).y] {
            let key = (self.country.clone(), y);
            let fresh = self.years.get(&key).is_some_and(|x| at - x.1 < 20 * 86400);
            if !fresh && self.asked.insert(key) {
                let cc = self.country.clone();
                cx.job(move || {
                    let got = feasts::ask(&cc, y);
                    News(cc, y, got)
                });
            }
        }
    }
    fn first_cell(&self) -> Day {
        self.month.plus(-(self.month.weekday() as i64))
    }
    fn list(&self) -> Vec<Shown> {
        let mut v: Vec<Shown> = self.book.on(self.day).into_iter().cloned().map(Shown::Own).collect();
        v.extend(self.todos.iter().filter(|t| t.2 == self.day).map(|t| Shown::Other(t.0.clone(), None, Kind::Todo, t.1)));
        let first = self.day.number() * 86400;
        v.extend(self.events.iter().filter(|e| e.falls(self.day)).map(|e| {
            let time = (!e.all_day && e.start >= first).then(|| (e.start.rem_euclid(86400) / 60) as u16);
            Shown::Other(e.title.clone(), time, Kind::Event, false)
        }));
        v
    }
    fn rows(&self) -> usize {
        self.list().len().min(SHOWN)
    }
    fn add_y(&self) -> f32 {
        LIST + self.rows() as f32 * ROW + if self.rows() > 0 { 8.0 } else { 0.0 }
    }
    fn end(&self) -> f32 {
        self.add_y() + ADD_H + 32.0
    }
    fn own(&self, n: usize) -> Option<u64> {
        match self.list().get(n + self.top)? {
            Shown::Own(i) => Some(i.id),
            _ => None,
        }
    }
    fn spot(&self, x: f32, y: f32) -> Spot {
        let right = M + WIDE;
        if y < GRID - 24.0 && y > M {
            return if inside([right - 76.0, M + 10.0, 32.0, 32.0], x, y) {
                Spot::Prev
            } else if inside([right - 42.0, M + 10.0, 32.0, 32.0], x, y) {
                Spot::Next
            } else if x < M + 200.0 && y < M + 50.0 && self.away() {
                Spot::Title
            } else {
                Spot::None
            };
        }
        let (gx, gy) = (x - M - IN, y - GRID);
        if gx >= 0.0 && gx < CELL.0 * 7.0 && gy >= 0.0 && gy < CELL.1 * 6.0 {
            return Spot::Cell((gy / CELL.1) as usize * 7 + (gx / CELL.0) as usize);
        }
        if y >= LIST && y < LIST + self.rows() as f32 * ROW && x > M && x < right {
            let n = ((y - LIST) / ROW) as usize;
            let todo = matches!(self.list().get(n + self.top), Some(Shown::Own(i)) if i.kind == Kind::Todo);
            return if todo && x < M + IN + 24.0 {
                Spot::Check(n)
            } else if x > right - IN - 20.0 && self.own(n).is_some() {
                Spot::Drop(n)
            } else {
                Spot::Row(n)
            };
        }
        let a = self.add_y();
        if y >= a && y < a + ADD_H && x > M + IN && x < right - IN {
            if self.typing.is_some() {
                return if x > right - IN - 34.0 { Spot::Close } else { Spot::None };
            }
            return Spot::New((((x - M - IN) / (CELL.0 * 7.0 / 4.0)) as usize).min(3));
        }
        Spot::None
    }
    /// Показан не сегодняшний день.
    fn away(&self) -> bool {
        let t = now().0;
        self.day != t || (self.month.y, self.month.m) != (t.y, t.m)
    }
    fn go(&mut self, d: Day, cx: &mut Cx) {
        self.day = d;
        self.month = Day { d: 1, ..d };
        self.top = 0;
        self.ask(cx);
        cx.resize();
    }
    fn turn(&mut self, n: i32, cx: &mut Cx) {
        self.month = self.month.months(n);
        self.ask(cx);
        cx.redraw();
    }
    fn begin(&mut self, k: Kind, id: Option<u64>, cx: &mut Cx) {
        self.typing = Some((k, id));
        let text = id.and_then(|id| self.book.items.iter().find(|i| i.id == id)).map_or(String::new(), |i| {
            let t = i.time.filter(|_| k != Kind::Birthday).map_or(String::new(), |t| format!("{}:{:02} ", t / 60, t % 60));
            format!("{t}{}{}", i.title, if i.born { format!(" {}", i.day.y) } else { String::new() })
        });
        let p = self.frost.as_ref().map(|f| f.palette);
        let (back, ink) = p.map_or((Color::BLACK, Color::WHITE), |p| (p.solid.mix(p.text, 0.10), p.text));
        cx.redraw();
        cx.field(Some(Field { id: 1, at: [M + IN + 38.0, self.add_y() + 5.0, CELL.0 * 7.0 - 76.0, 32.0], text, hint: hint(k).into(), size: 14.0, back, ink }));
    }
    fn finish(&mut self, s: &str, cx: &mut Cx) {
        let Some((k, id)) = self.typing.take() else { return };
        let today = now().0;
        match id {
            Some(id) => self.book.edit(id, s, today),
            None => {
                self.book.add(k, s, self.day, today);
            }
        }
        self.save();
        cx.resize();
    }
    fn remove(&mut self, id: u64, cx: &mut Cx) {
        self.book.items.retain(|i| i.id != id);
        self.top = self.top.min(self.list().len().saturating_sub(SHOWN));
        self.save();
        cx.resize();
    }
    /// Напоминания, которым пришло время.
    fn check(&mut self, cx: &mut Cx) {
        let (today, minute) = now();
        let mut due = self.book.due(minute);
        let any = !due.is_empty();
        if self.rests {
            // Посреди игры звонит только будильник, остальное подождёт.
            let alarm = |id: u64| self.book.items.iter().any(|i| i.id == id && i.kind == Kind::Alarm);
            let (ring, wait): (Vec<_>, Vec<_>) = due.into_iter().partition(|d| alarm(d.0));
            self.waiting.extend(wait);
            due = ring;
        } else {
            due.splice(0..0, std::mem::take(&mut self.waiting));
        }
        for (n, (id, day)) in due.iter().enumerate() {
            let Some(i) = self.book.items.iter_mut().find(|i| i.id == *id) else { continue };
            i.later = None;
            let when = days_minutes(*day, i);
            // Проспавший полчаса будильник уже никого не разбудит.
            let late = minute - when > 30 && i.kind != Kind::Birthday;
            if let Some((s, text)) = ring::spec(i, *day, late, n) {
                say::tell(text);
                cx.open(s);
            }
        }
        // В девять вечера — что будет завтра. Один раз за день.
        if say::from().is_some_and(|h| h.digest) && minute.rem_euclid(1440) >= 21 * 60 && self.book.told < today.number() {
            self.book.told = today.number();
            let d = today.plus(1);
            let list: Vec<String> = self.lines(d);
            if !list.is_empty() {
                say::tell(format!("{}\n{}", say::long_date(d.y, d.m, d.d), list.join("\n")));
            }
            self.save();
        }
        if any {
            self.save();
        }
        self.wake();
    }
    /// Всё на день словами, для сообщения.
    fn lines(&self, d: Day) -> Vec<String> {
        let time = |t: Option<u16>| t.map_or(String::new(), |t| format!("{} ", clock(t as u32 / 60, t as u32 % 60)));
        let mut v: Vec<String> = self.book.on(d).into_iter().filter(|i| !i.is_done(d)).map(|i| format!("• {}{}", time(i.time), self.titled(i, d))).collect();
        v.extend(self.todos.iter().filter(|t| t.2 == d && !t.1).map(|t| format!("• {}", t.0)));
        v.extend(self.events.iter().filter(|e| e.falls(d)).map(|e| format!("• {}{}", time((!e.all_day).then(|| (e.start.rem_euclid(86400) / 60) as u16)), e.title)));
        v
    }
    /// Завести часы самого компьютера, чтобы он проснулся к ближайшему будильнику.
    fn wake(&self) {
        let (_, minute) = now();
        let next = self.book.items.iter().filter(|i| i.kind == Kind::Alarm).filter_map(|i| i.next(minute)).min();
        crate::win::wake_at(next.filter(|_| self.book.wake).map(|m| m * 60 - crate::win::clock_now().1));
    }
    fn answers(&mut self) {
        let (_, minute) = now();
        for (id, a) in ring::answers() {
            if let Some(i) = self.book.items.iter_mut().find(|i| i.id == id) {
                match a {
                    ring::Answer::Later(m) => i.later = Some(minute + m),
                    ring::Answer::Done(d) if i.kind == Kind::Todo && !i.is_done(d) => i.toggle(d),
                    ring::Answer::Done(_) => {}
                }
            }
        }
        self.save();
    }
    fn tick(cx: &mut Cx) {
        cx.timer(TICK, Some(60_120 - crate::win::clock_ms() as u32 % 60_000));
    }
    /// «сегодня», «завтра», «через 9 дней».
    fn distance(d: Day, today: Day) -> String {
        match d.number() - today.number() {
            0 => tr("today").into(),
            1 => tr("tomorrow").into(),
            -1 => tr("yesterday").into(),
            n if n > 0 => tr("in {}").replace("{}", &plural(n as u64, "day", "days")),
            n => tr("{} ago").replace("{}", &plural(-n as u64, "day", "days")),
        }
    }
    fn card(&self, f: &Frost) -> Pixmap {
        let k = f.k;
        let (w, h) = self.size();
        let mut p = Pixmap::new((w * k).round() as u32, (h * k).round() as u32).expect("размер больше нуля");
        f.pane(&mut p, [M * k, M * k, WIDE * k, (self.end() - M) * k], 24.0 * k, None);
        p
    }
    /// Всё, что на стекле `p`.
    fn paint(&self, f: &Frost, mut p: Pixmap) -> Pixmap {
        let k = f.k;
        let c = f.palette;
        let i = &self.ink;
        let red = if c.dark { rgb(0xff8a80) } else { rgb(0xc62f2f) };
        let (today, minute) = now();
        let right = M + WIDE;

        // Месяц и стрелки.
        let title = say::month_year(self.month.y, self.month.m);
        let title = title.chars().next().map_or(String::new(), |a| a.to_uppercase().collect::<String>() + &title[a.len_utf8()..]);
        let end = i.put(&mut p, &title, Weight::Bold, (M + IN + 6.0) * k, (M + 33.0) * k, 19.0 * k, c.text);
        if self.away() {
            let on = self.over == Spot::Title;
            let t = tr("Today");
            let wide = i.width(t, Weight::Text, 11.0 * k);
            if end + wide + 34.0 * k < (right - 78.0) * k {
                bar(&mut p, [end + 10.0 * k, (M + 16.0) * k, wide + 16.0 * k, 21.0 * k], 10.5 * k, c.accent.alpha(if on { 0.42 } else { 0.26 }));
                i.put(&mut p, t, Weight::Text, end + 18.0 * k, (M + 30.5) * k, 11.0 * k, c.text);
            }
        }
        for (s, x, spot) in [(Sign::Left, right - 60.0, Spot::Prev), (Sign::Right, right - 26.0, Spot::Next)] {
            if self.over == spot {
                dot(&mut p, x * k, (M + 26.0) * k, 14.0 * k, c.text.alpha(0.10));
            }
            sign(&mut p, s, x * k, (M + 26.0) * k, 19.0 * k, if self.over == spot { c.text } else { c.dim });
        }
        for n in 0..7 {
            let col = if n > 4 { red.alpha(0.75) } else { c.faint };
            i.mid(&mut p, say::weekday_short(n), Weight::Text, (M + IN + (n as f32 + 0.5) * CELL.0) * k, (GRID - 8.0) * k, 11.0 * k, col);
        }

        // Дни.
        let first = self.first_cell();
        let years: HashMap<i32, (Year, Vec<Feast>)> = [first.y, first.plus(41).y].into_iter().map(|y| (y, (self.year(y), self.feasts(y)))).collect();
        for n in 0..42 {
            let d = first.plus(n as i64);
            let (x, y) = ((M + IN + ((n % 7) as f32 + 0.5) * CELL.0) * k, (GRID + ((n / 7) as f32 + 0.5) * CELL.1) * k);
            let here = d.m == self.month.m;
            let (year, feasts) = &years[&d.y];
            let feast = feasts.iter().any(|f| f.day == d);
            let off = if self.book.feasts {
                year.work(d)
            } else if d.weekday() > 4 {
                Work::Off
            } else {
                Work::Work
            };
            let r = 14.5 * k;
            if d == self.day && d != today {
                dot(&mut p, x, y - 1.5 * k, r, c.text.alpha(0.13));
                circle(&mut p, x, y - 1.5 * k, r, 1.1 * k, c.text.alpha(0.30));
            } else if self.over == Spot::Cell(n) {
                dot(&mut p, x, y - 1.5 * k, r, c.text.alpha(0.08));
            }
            if d == today {
                dot(&mut p, x, y - 1.5 * k, r, c.accent.alpha(0.88));
                if d == self.day {
                    circle(&mut p, x, y - 1.5 * k, r + 2.0 * k, 1.2 * k, c.accent.alpha(0.55));
                }
            }
            let a = if here { 1.0 } else { 0.32 };
            let col = if d == today {
                if c.accent.luminance() > 0.45 {
                    Color::BLACK
                } else {
                    Color::WHITE
                }
            } else if off == Work::Off {
                red.alpha(a)
            } else {
                c.text.alpha(a)
            };
            i.mid(&mut p, &d.d.to_string(), if d == today || feast { Weight::Bold } else { Weight::Text }, x, y + 3.4 * k, 14.0 * k, col);
            // Точки: по одной на вид, и праздник, который не выходной.
            let mut kinds: Vec<Color> = vec![];
            for item in self.book.on(d) {
                // Ежедневное ничего не говорит о дне, точки стояли бы везде.
                if !item.is_done(d) && !matches!(item.every, Every::Day | Every::Workday) && !kinds.contains(&colour(item.kind)) {
                    kinds.push(colour(item.kind));
                }
            }
            if self.todos.iter().any(|t| t.2 == d && !t.1) && !kinds.contains(&colour(Kind::Todo)) {
                kinds.push(colour(Kind::Todo));
            }
            if self.events.iter().any(|e| e.falls(d)) && !kinds.contains(&colour(Kind::Event)) {
                kinds.push(colour(Kind::Event));
            }
            if feast && kinds.len() < 4 {
                kinds.push(red);
            }
            let from = x - (kinds.len() as f32 - 1.0) * 2.6 * k;
            for (m, col) in kinds.iter().enumerate() {
                dot(&mut p, from + m as f32 * 5.2 * k, y + 15.6 * k, 1.7 * k, col.alpha(if here { 1.0 } else { 0.4 }));
            }
        }

        // Выбранный день.
        bar(&mut p, [(M + IN) * k, (BELOW - 4.0) * k, CELL.0 * 7.0 * k, 1.0 * k], 0.0, c.text.alpha(0.12));
        let long = say::long_date(self.day.y, self.day.m, self.day.d);
        let long = long.chars().next().map_or(String::new(), |a| a.to_uppercase().collect::<String>() + &long[a.len_utf8()..]);
        let far = Self::distance(self.day, today);
        let left = (M + IN + 4.0) * k;
        let edge = (right - IN - 4.0) * k;
        i.right(&mut p, &far, Weight::Text, edge, (BELOW + 19.0) * k, 11.5 * k, c.dim);
        let room = edge - left - i.width(&far, Weight::Text, 11.5 * k) - 8.0 * k;
        i.put(&mut p, &i.clip(&long, Weight::Bold, 14.0 * k, room), Weight::Bold, left, (BELOW + 19.0) * k, 14.0 * k, c.text);
        let phase = days::moon(self.day);
        self.moon(&mut p, phase, edge - 7.0 * k, (BELOW + 34.0) * k, 6.6 * k, &c);
        let names: Vec<String> = self.feasts(self.day.y).into_iter().filter(|f| f.day == self.day).map(|f| f.name).collect();
        let work = self.year(self.day.y).work(self.day);
        let (line, col) = if !names.is_empty() {
            (names.join(", "), red)
        } else if self.book.feasts && work == Work::Short {
            (tr("Working day, one hour shorter").into(), c.dim)
        } else if self.book.feasts && work == Work::Off && self.day.weekday() < 5 {
            (tr("Day off, moved from another day").into(), red)
        } else if self.book.feasts && work == Work::Work && self.day.weekday() > 4 {
            (tr("Working day, although a weekend").into(), c.dim)
        } else {
            (format!("{} · {}", tr(days::moon_name(phase)), tr("week {}").replace("{}", &self.day.week().to_string())), c.dim)
        };
        i.put(&mut p, &i.clip(&line, Weight::Text, 12.0 * k, edge - left - 26.0 * k), Weight::Text, left, (BELOW + 38.0) * k, 12.0 * k, col);

        // Что записано.
        let list = self.list();
        for (n, item) in list.iter().skip(self.top).take(SHOWN).enumerate() {
            let y = LIST + n as f32 * ROW;
            let over = matches!(self.over, Spot::Row(m) | Spot::Check(m) | Spot::Drop(m) if m == n);
            if over {
                bar(&mut p, [(M + IN - 4.0) * k, (y + 1.0) * k, (CELL.0 * 7.0 + 8.0) * k, (ROW - 2.0) * k], 9.0 * k, c.text.alpha(0.07));
            }
            let my = (y + ROW / 2.0) * k;
            let (kind, title, time, done, every) = match item {
                Shown::Own(o) => (o.kind, self.caption(o), o.time, o.is_done(self.day), o.every != Every::Once && o.kind != Kind::Birthday),
                Shown::Other(t, time, kind, done) => (*kind, t.clone(), *time, *done, false),
            };
            let x = (M + IN + 12.0) * k;
            if kind == Kind::Todo {
                let col = colour(kind);
                if done {
                    dot(&mut p, x, my, 7.6 * k, col.alpha(0.85));
                    sign(&mut p, Sign::Check, x, my, 11.0 * k, Color::BLACK.alpha(0.8));
                } else {
                    circle(&mut p, x, my, 7.0 * k, 1.5 * k, col.alpha(if self.over == Spot::Check(n) { 1.0 } else { 0.8 }));
                }
            } else {
                sign(&mut p, picture(kind), x, my, 17.0 * k, colour(kind));
            }
            let mut end = edge;
            if over && matches!(item, Shown::Own(_)) {
                sign(&mut p, Sign::Close, end - 5.0 * k, my, 12.0 * k, if self.over == Spot::Drop(n) { c.text } else { c.faint });
                end -= 18.0 * k;
            }
            if let Some(t) = time {
                let t = clock(t as u32 / 60, t as u32 % 60);
                i.right(&mut p, &t, Weight::Text, end, my + 4.4 * k, 12.5 * k, c.dim);
                end -= i.width(&t, Weight::Text, 12.5 * k) + 8.0 * k;
            }
            if every {
                sign(&mut p, Sign::Repeat, end - 6.0 * k, my, 12.0 * k, c.faint);
                end -= 18.0 * k;
            }
            let from = (M + IN + 28.0) * k;
            let text = i.clip(&title, Weight::Text, 13.0 * k, end - from);
            let stop = i.put(&mut p, &text, Weight::Text, from, my + 4.6 * k, 13.0 * k, if done { c.faint } else { c.text });
            if done {
                bar(&mut p, [from, my - 0.2 * k, stop - from, 1.2 * k], 0.0, c.faint);
            }
        }
        if list.len() > SHOWN {
            // Полоска прокрутки.
            let all = SHOWN as f32 * ROW - 6.0;
            let part = all * SHOWN as f32 / list.len() as f32;
            let at = (all - part) * self.top as f32 / (list.len() - SHOWN) as f32;
            bar(&mut p, [(right - 7.0) * k, (LIST + 3.0 + at) * k, 2.6 * k, part * k], 1.3 * k, c.text.alpha(0.25));
        }

        // Добавить.
        let y = self.add_y();
        let wide = CELL.0 * 7.0;
        if let Some((kind, _)) = self.typing {
            bar(&mut p, [(M + IN) * k, y * k, wide * k, 42.0 * k], 13.0 * k, c.solid.mix(c.text, 0.10));
            sign(&mut p, picture(kind), (M + IN + 20.0) * k, (y + 21.0) * k, 18.0 * k, colour(kind));
            sign(&mut p, Sign::Close, (right - IN - 18.0) * k, (y + 21.0) * k, 14.0 * k, if self.over == Spot::Close { c.text } else { c.dim });
        } else {
            for (n, kind) in Kind::ALL.into_iter().enumerate() {
                let cell = wide / 4.0;
                let x = M + IN + n as f32 * cell;
                let on = self.over == Spot::New(n);
                bar(&mut p, [(x + 2.0) * k, y * k, (cell - 4.0) * k, 42.0 * k], 12.0 * k, c.text.alpha(if on { 0.13 } else { 0.06 }));
                let cx = (x + cell / 2.0) * k;
                sign(&mut p, picture(kind), cx, (y + 14.0) * k, 17.0 * k, colour(kind));
                let t = named(kind);
                let size = i.fit(t, Weight::Text, 10.5 * k, (cell - 10.0) * k);
                i.mid(&mut p, t, Weight::Text, cx, (y + 34.5) * k, size, if on { c.text } else { c.dim });
            }
        }

        // Внизу: ближайшее и сколько прошло от года.
        let y = y + ADD_H + 14.0;
        let days = if days::leap(today.y) { 366.0 } else { 365.0 };
        let part = today.of_year() as f32 / days;
        let year = format!("{} · {}%", today.y, (part * 100.0).round() as i32);
        i.right(&mut p, &year, Weight::Text, edge, (y + 1.0) * k, 11.0 * k, c.faint);
        let next = self.book.next(minute).map_or_else(
            || tr("Click a day and choose what to put there").to_string(),
            |(o, at)| {
                let gone = at - minute;
                let when = if o.kind == Kind::Birthday || gone >= 1440 { Self::distance(Day::of(at.div_euclid(1440)), today) } else { tr("in {}").replace("{}", &say::span(gone * 60)) };
                format!("{} · {when}", self.caption(o))
            },
        );
        i.put(&mut p, &i.clip(&next, Weight::Text, 11.0 * k, edge - left - i.width(&year, Weight::Text, 11.0 * k) - 12.0 * k), Weight::Text, left, (y + 1.0) * k, 11.0 * k, c.dim);
        let y = (y + 9.0) * k;
        bar(&mut p, [left, y, edge - left, 2.4 * k], 1.2 * k, c.text.alpha(0.10));
        bar(&mut p, [left, y, (edge - left) * part, 2.4 * k], 1.2 * k, c.accent.alpha(0.8));
        p
    }
    fn caption(&self, i: &Item) -> String {
        self.titled(i, if i.falls(self.day) { self.day } else { now().0 })
    }
    fn titled(&self, i: &Item, day: Day) -> String {
        match i.age(day) {
            Some(a) => format!("{} · {}", i.title, plural(a as u64, "year old", "years old")),
            None if i.title.is_empty() => named(i.kind).into(),
            None => i.title.clone(),
        }
    }
    /// Луна такой, какой она будет в этот день.
    fn moon(&self, p: &mut Pixmap, phase: f32, x: f32, y: f32, r: f32, c: &smooth_shapes::color::Palette) {
        dot(p, x, y, r, c.text.alpha(0.16));
        let mut b = tiny_skia::PathBuilder::new();
        // Освещён правый край, пока луна растёт, и левый, когда убывает.
        let (side, t) = if phase < 0.5 { (1.0, phase * 2.0) } else { (-1.0, 2.0 - phase * 2.0) };
        let bulge = -(t * std::f32::consts::PI).cos();
        for n in 0..=24 {
            let a = (n as f32 / 24.0 - 0.5) * std::f32::consts::PI;
            let (px, py) = (x + side * a.cos() * r, y + a.sin() * r);
            if n == 0 {
                b.move_to(px, py)
            } else {
                b.line_to(px, py)
            }
        }
        for n in (0..=24).rev() {
            let a = (n as f32 / 24.0 - 0.5) * std::f32::consts::PI;
            b.line_to(x - side * a.cos() * r * bulge, y + a.sin() * r);
        }
        b.close();
        if let Some(b) = b.finish() {
            crate::ink::fill(p, &b, rgb(0xf3ecd2));
        }
    }
}
fn days_minutes(d: Day, i: &Item) -> i64 {
    store::minutes(d, i.time.map_or(540, |t| t as i64))
}

impl Widget for Calendar {
    fn size(&self) -> (f32, f32) {
        (W, self.end() + 16.0)
    }
    fn glass(&mut self, f: Frost) {
        self.frost = Some(f);
        self.pane = None;
    }
    fn draw(&mut self) -> Pixmap {
        let Some(f) = &self.frost else { return Pixmap::new(1, 1).expect("одна точка") };
        let end = self.end();
        if self.pane.as_ref().is_none_or(|p| p.0 != end) {
            self.pane = Some((end, self.card(f)));
        }
        let glass = self.pane.as_ref().map(|p| p.1.clone()).expect("только что нарисовано");
        self.paint(f, glass)
    }
    fn start(&mut self, cx: &mut Cx) {
        self.neighbours();
        self.ask(cx);
        self.check(cx);
        Self::tick(cx);
        cx.resize();
    }
    fn press(&mut self, x: f32, y: f32, _: &mut Cx) -> bool {
        self.held = self.spot(x, y);
        self.held != Spot::None
    }
    fn release(&mut self, x: f32, y: f32, cx: &mut Cx) {
        let held = std::mem::replace(&mut self.held, Spot::None);
        if held != self.spot(x, y) {
            return;
        }
        match held {
            Spot::Prev => self.turn(-1, cx),
            Spot::Next => self.turn(1, cx),
            Spot::Title => self.go(now().0, cx),
            Spot::Cell(n) => {
                let d = self.first_cell().plus(n as i64);
                // Второй щелчок по тому же дню сразу начинает дело.
                if d == self.day && self.typing.is_none() {
                    self.begin(Kind::Todo, None, cx)
                } else {
                    self.go(d, cx)
                }
            }
            Spot::New(n) => self.begin(Kind::ALL[n], None, cx),
            Spot::Check(n) => {
                if let Some(id) = self.own(n) {
                    let d = self.day;
                    if let Some(i) = self.book.items.iter_mut().find(|i| i.id == id) {
                        i.toggle(d);
                    }
                    self.save();
                    cx.redraw();
                }
            }
            Spot::Drop(n) => {
                if let Some(id) = self.own(n) {
                    self.remove(id, cx);
                }
            }
            Spot::Row(n) => {
                if let Some(id) = self.own(n) {
                    let kind = self.book.items.iter().find(|i| i.id == id).map_or(Kind::Todo, |i| i.kind);
                    self.begin(kind, Some(id), cx);
                }
            }
            Spot::Close | Spot::None => {}
        }
    }
    fn over(&mut self, at: Option<(f32, f32)>, cx: &mut Cx) {
        let new = at.map_or(Spot::None, |(x, y)| self.spot(x, y));
        if new != self.over {
            self.over = new;
            cx.redraw();
        }
    }
    fn wheel(&mut self, n: f32, _: f32, y: f32, cx: &mut Cx) {
        let all = self.list().len();
        if y >= LIST && all > SHOWN {
            self.top = (self.top as i32 - n.signum() as i32).clamp(0, (all - SHOWN) as i32) as usize;
            cx.redraw();
        } else if y < BELOW {
            self.turn(-n.signum() as i32, cx);
        }
    }
    fn timer(&mut self, _: usize, cx: &mut Cx) {
        let was = Day::of(self.book.seen.div_euclid(1440));
        let today = now().0;
        // В полночь календарь переходит на новый день сам, если смотрели на сегодня.
        if was != today && self.day == was {
            self.go(today, cx);
        }
        let old = (self.todos.len(), self.events.len());
        self.neighbours();
        if old != (self.todos.len(), self.events.len()) {
            cx.resize();
        }
        self.check(cx);
        Self::tick(cx);
        cx.redraw();
    }
    fn enter(&mut self, _: usize, s: &str, cx: &mut Cx) {
        self.finish(s, cx);
        cx.field(None);
    }
    /// Щёлкнули мимо: написанное не пропадает. Esc присылает пустую строку.
    fn left(&mut self, _: usize, s: &str, cx: &mut Cx) {
        if s.trim().is_empty() || self.over == Spot::Close {
            self.typing = None;
            cx.redraw();
        } else {
            self.finish(s, cx);
        }
    }
    fn got(&mut self, r: Box<dyn Any + Send>, cx: &mut Cx) {
        let Ok(n) = r.downcast::<News>() else { return };
        let News(cc, y, got) = *n;
        match got {
            Some(l) => {
                self.years.insert((cc, y), (l, crate::win::clock_now().0));
                feasts::remember(&self.years);
                cx.redraw();
            }
            // Сети не было: спросить снова, когда опять заглянут.
            None => {
                self.asked.remove(&(cc, y));
            }
        }
    }
    fn menu(&mut self, x: f32, y: f32) -> Vec<Line> {
        let s = self.spot(x, y);
        if let Spot::Row(n) | Spot::Check(n) | Spot::Drop(n) = s {
            if let Some(i) = self.own(n).and_then(|id| self.book.items.iter().find(|i| i.id == id)) {
                let base = 1000 * i.id as usize;
                let mut v = vec![Line::new(base + EDIT, tr("Edit"))];
                if i.kind != Kind::Birthday {
                    v.push(Line::more(tr("Repeat"), Every::ALL.iter().enumerate().map(|(n, e)| Line::check(base + EVERY + n, tr(e.2), e.0 == i.every)).collect()));
                    v.push(Line::new(base + TOMORROW, tr("Move to the next day")));
                }
                if i.time.is_some() && matches!(i.kind, Kind::Todo | Kind::Event) {
                    v.push(Line::new(base + NOTIME, tr("Without a time")));
                }
                v.push(Line::line());
                v.push(Line::new(base + DELETE, tr("Delete")));
                return v;
            }
        }
        if let Spot::Cell(n) = s {
            self.day = self.first_cell().plus(n as i64);
        }
        let mut v: Vec<Line> = Kind::ALL.into_iter().enumerate().map(|(n, k)| Line::new(ADD + n, named(k))).collect();
        v.push(Line::line());
        v.push(Line::new(TODAY, tr("Today")));
        v.push(Line::check(WAKE, tr("Wake the computer for alarms"), self.book.wake));
        v.push(Line::check(FEASTS, tr("Holidays"), self.book.feasts));
        if self.country == "RU" {
            v.push(Line { grey: !self.book.feasts, ..Line::check(LOCAL, tr("Holidays of Ossetia"), self.local()) });
        }
        v
    }
    fn chose(&mut self, id: usize, cx: &mut Cx) {
        let today = now().0;
        if id >= 1000 {
            let (item, what) = ((id / 1000) as u64, id % 1000);
            match what {
                EDIT => {
                    let kind = self.book.items.iter().find(|i| i.id == item).map_or(Kind::Todo, |i| i.kind);
                    return self.begin(kind, Some(item), cx);
                }
                DELETE => return self.remove(item, cx),
                _ => {}
            }
            let shown = self.day;
            if let Some(i) = self.book.items.iter_mut().find(|i| i.id == item) {
                match what {
                    TOMORROW => {
                        i.day = if i.every == Every::Once { shown.max(today.plus(-1)).plus(1) } else { i.day.plus(1) };
                        i.done.clear();
                    }
                    NOTIME => i.time = None,
                    n => i.every = Every::ALL.get(n - EVERY).map_or(i.every, |e| e.0),
                }
            }
            self.save();
            return cx.resize();
        }
        match id {
            TODAY => return self.go(today, cx),
            FEASTS => {
                self.book.feasts ^= true;
                self.ask(cx);
            }
            LOCAL => self.book.local = Some(!self.local()),
            WAKE => {
                self.book.wake ^= true;
                self.wake();
            }
            n if (ADD..ADD + 4).contains(&n) => return self.begin(Kind::ALL[n - ADD], None, cx),
            _ => return,
        }
        self.save();
        cx.redraw();
    }
    fn rest(&mut self, on: bool, cx: &mut Cx) {
        self.rests = on;
        if !on {
            self.fresh(cx);
        }
    }
    fn fresh(&mut self, cx: &mut Cx) {
        self.answers();
        self.neighbours();
        self.check(cx);
        Self::tick(cx);
        cx.resize();
    }
}

/// Что из записанного здесь приходится на день: начало в минутах, если назначено, и название. Для панели.
pub fn agenda(text: &str, y: i32, m: u8, d: u8) -> Vec<(Option<u16>, String)> {
    let day = Day::new(y, m, d);
    let book = Book::parse(text);
    book.on(day).into_iter().filter(|i| !i.is_done(day)).map(|i| (i.time, if i.title.is_empty() { named(i.kind).to_string() } else { i.title.clone() })).collect()
}

pub fn run() {
    if let Some(s) = Calendar::spec() {
        host::run(s);
    }
}
