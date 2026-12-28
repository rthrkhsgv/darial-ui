//! The panels that open above the smaller islands.
use super::bar::*;
use crate::state::*;
use crate::ui::*;
use smooth_core::color::{rgb, Color};
use smooth_core::config::{Count, Island, Seat};
use smooth_core::date::{Date, DAY};
use smooth_core::forecast::{Origin, Source};
use smooth_core::i18n::{capital, plural, span, tr, weekday, weekday_short};
use smooth_core::usage::{seats, Plan, Window};
use smooth_core::{rect, Rect};
use smooth_platform::media::{Button, Cmd, Player};
use smooth_platform::wins::Win;
use std::collections::VecDeque;

const PAD: f32 = 18.0;
const TOP: usize = 6;
const TRANSPORT: f32 = 44.0;
/// One window among those of an app.
pub const PREVIEW: (f32, f32) = (230.0, 170.0);

pub fn size(st: &State, ctx: Ctx, w: &What) -> (f32, f32) {
    let max = ctx.h - 90.0;
    match w {
        What::Weather => (400.0, (DAYS + DAY_ROW * 5.0 + foot(st) + 6.0).min(max)),
        What::Windows(id) => {
            let n = st.windows_on(id, ctx.monitor).len().max(1);
            let cols = n.min(4) as f32;
            let keys = if preview_player(st, id).is_some() { TRANSPORT } else { 0.0 };
            (cols * 236.0 + 20.0, (n.div_ceil(4) as f32 * 176.0 + 20.0 + keys).min(max))
        }
        What::Widget(i) => match i {
            Island::Memory | Island::Cpu => (340.0, PAD * 2.0 + 30.0 + 92.0 + 34.0 + TOP as f32 * 38.0),
            Island::Gpu => (340.0, PAD * 2.0 + 30.0 + 80.0),
            Island::Network => (340.0, PAD * 2.0 + 30.0 + 150.0 + 66.0),
            Island::Disk => (330.0, PAD * 2.0 + 34.0 + st.stats.disks.len().max(1) as f32 * 72.0 + 40.0),
            Island::Ai => (404.0, (PAD * 2.0 + 34.0 + if plans(st).next().is_none() { 210.0 } else { plans_height(st) - 10.0 }).min(max).min(620.0)),
            Island::Github => (400.0, 260.0),
            Island::News => (600.0f32.min(ctx.w - 40.0), 720.0f32.min(max)),
            Island::Rates => (340.0, (PAD * 2.0 + 34.0 + st.cfg.rates.codes.len().max(2) as f32 * RATE + 34.0).min(max)),
            Island::Matches => (440.0, 560.0f32.min(max)),
            Island::ScreenTime => (350.0, PAD * 2.0 + 40.0 + 60.0 + 118.0 + 8.0 + 6.0 * 38.0),
            Island::Wallpaper => (440.0, 460.0f32.min(max)),
            Island::Apps => {
                let n = st.tasks_on(ctx.monitor).len().saturating_sub(ctx.apps).max(1);
                (n.min(5) as f32 * 84.0 + 24.0, (n.div_ceil(5) as f32 * 86.0 + 24.0).min(max))
            }
            _ => (300.0, 200.0),
        },
        _ => (300.0, 200.0),
    }
}

fn title(ui: &mut Ui, a: &mut Rect, s: &str, right: &str) {
    let mut h = a.cut_top(24.0);
    a.cut_top(6.0);
    let w = ui.p.measure(right, 12.5, 400) + 4.0;
    ui.right(right, h.cut_right(w), 12.5, 400, ui.c.dim);
    ui.text(s, h, 15.0, 600, ui.c.text);
}

/// The load now, and over the last readings.
fn load(ui: &mut Ui, a: &mut Rect, now: Option<f32>, past: &VecDeque<f32>) {
    let c = ui.c;
    let mut r = a.cut_top(80.0);
    ui.card(r);
    r = r.inset(14.0, 12.0);
    ui.text(&reading(now), r.cut_left(86.0), 26.0, 600, c.text);
    // Grows from the right: what was not measured is left empty.
    let h: Vec<f32> = past.iter().copied().collect();
    let r = r.cut_right(r.w * h.len().saturating_sub(1) as f32 / 59.0);
    ui.p.chart(r, &h, 2.0, load_color(&c, now.unwrap_or(0.0)), true);
}

pub fn draw(ui: &mut Ui, w: &What) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(PAD, PAD);
    let i = match w {
        What::Weather => return weather(ui),
        What::Windows(id) => return app_windows(ui, id),
        What::Carried(h) => {
            if let Some(w) = st.wins.iter().find(|w| w.hwnd == *h) {
                preview(ui, w, ui.p.area(), false, None);
            }
            return;
        }
        What::Widget(i) => *i,
        _ => return,
    };
    match i {
        Island::Memory => {
            let s = &st.stats;
            let v = if s.mem_total > 0 { s.mem_used as f32 / s.mem_total as f32 } else { 0.0 };
            title(ui, &mut a, tr("Memory"), &format!("{} / {}", bytes(s.mem_used), bytes(s.mem_total)));
            big(ui, &mut a, v, tr("in use"));
            top(ui, a, true);
        }
        Island::Cpu => {
            title(ui, &mut a, tr("Processor"), "");
            load(ui, &mut a, Some(st.stats.cpu), &st.cpu);
            a.cut_top(12.0);
            top(ui, a, false);
        }
        Island::Gpu => {
            title(ui, &mut a, tr("Graphics card"), "");
            load(ui, &mut a, st.stats.gpu, &st.gpu);
        }
        Island::Network => {
            title(ui, &mut a, tr("Network"), if st.net.name.is_empty() { tr("Not connected") } else { &st.net.name });
            let r = a.cut_top(138.0);
            a.cut_top(12.0);
            ui.card(r);
            let peak = st.traffic.iter().flat_map(|t| [t.0, t.1]).fold(64.0 * 1024.0, f32::max);
            for (k, col) in [(0, c.accent), (1, c.good)] {
                let mut h: Vec<f32> = st.traffic.iter().map(|t| if k == 0 { t.0 } else { t.1 } / peak).collect();
                while h.len() < 60 {
                    h.insert(0, 0.0);
                }
                ui.p.chart(r.inset(12.0, 16.0), &h, 2.0, col, k == 0);
            }
            ui.right(&speed(peak as f64), rect(r.x, r.y + 5.0, r.w - 10.0, 14.0), 10.5, 400, c.faint);
            for (r, (l, v, col)) in a.columns(2, 10.0).into_iter().zip([(tr("Download"), st.stats.down, c.accent), (tr("Upload"), st.stats.up, c.good)]) {
                ui.card(r);
                ui.p.circle(r.x + 17.0, r.y + 21.0, 4.0, col);
                ui.text(l, rect(r.x + 28.0, r.y + 11.0, r.w - 34.0, 18.0), 12.0, 400, c.dim);
                ui.text(&speed(v), rect(r.x + 14.0, r.y + 31.0, r.w - 20.0, 22.0), 15.0, 600, c.text);
            }
        }
        Island::Disk => {
            title(ui, &mut a, tr("Disks"), "");
            a.cut_top(4.0);
            for d in &st.stats.disks {
                let r = a.cut_top(72.0).inset(0.0, 4.0);
                ui.card(r);
                let mut q = r.inset(14.0, 11.0);
                let name = if d.label.is_empty() { format!("{} {}:", tr("Disk"), d.letter) } else { format!("{} ({}:)", d.label, d.letter) };
                let mut t = q.cut_top(20.0);
                ui.right(&format!("{} · {}", tr("{} active").replace("{}", &percent(d.busy)), tr("{} free").replace("{}", &bytes(d.free))), t.cut_right(180.0), 12.0, 400, c.dim);
                ui.text(&name, t, 13.0, 600, c.text);
                let b = rect(q.x, q.bottom() - 10.0, q.w, 7.0);
                let v = 1.0 - d.free as f32 / d.total.max(1) as f32;
                ui.p.fill(b, 3.5, c.track);
                ui.p.fill(rect(b.x, b.y, (b.w * v).max(7.0), b.h), 3.5, load_color(&c, v));
                ui.spot(r, &name, 16.0, Act::Url(format!("{}:\\", d.letter)));
            }
            a.cut_top(6.0);
            ui.button(a.cut_top(34.0), None, tr("Free up space"), Kind::Normal, Act::Url("ms-settings:storagesense".into()));
        }
        Island::Ai => limits(ui, a),
        Island::Github => github(ui, a),
        Island::News => news(ui, a),
        Island::Rates => rates(ui, a),
        Island::Matches => matches(ui, a),
        Island::ScreenTime => screen(ui, a),
        Island::Wallpaper => {
            title(ui, &mut a, tr("Wallpaper"), "");
            a.cut_top(4.0);
            let foot = a.cut_bottom(34.0);
            a.cut_bottom(10.0);
            ui.button(foot, None, tr("Personalisation"), Kind::Normal, Act::Url("ms-settings:personalization-background".into()));
            ui.out.body = Some((a, st.wallpapers.len().div_ceil(3) as f32 * 88.0));
        }
        Island::Apps => {
            let tasks = st.tasks_on(ui.ctx.monitor);
            let rest = &tasks[ui.ctx.apps.min(tasks.len())..];
            for (n, t) in rest.iter().enumerate() {
                let r = rect(12.0 + (n % 5) as f32 * 84.0, 12.0 + (n / 5) as f32 * 86.0, 84.0, 86.0).inset(2.0, 2.0);
                let name = st.app_name(&t.id);
                let s = ui.spot(r, &name, 14.0, Act::App(t.id.clone()));
                s.alt = Act::Open(What::Menu(Menu::App(t.id.clone())));
                ui.picture(&IconRef::App(t.id.clone()), rect(r.cx() - 18.0, r.y + 12.0, 36.0, 36.0));
                ui.center(&name, rect(r.x + 4.0, r.bottom() - 26.0, r.w - 8.0, 18.0), 11.5, 400, c.text);
                if !t.windows.is_empty() {
                    let col = if st.alert(t) { c.warn } else { c.accent };
                    ui.p.fill(rect(r.cx() - 3.0, r.y + 51.0, 6.0, 3.0), 1.5, col);
                }
            }
        }
        _ => {}
    }
}

fn big(ui: &mut Ui, a: &mut Rect, v: f32, what: &str) {
    let c = ui.c;
    let r = a.cut_top(80.0);
    a.cut_top(12.0);
    ui.card(r);
    let mut q = r.inset(16.0, 0.0);
    let ring = q.cut_left(56.0);
    ui.p.ring(ring.cx(), ring.cy(), 24.0, 6.0, v, load_color(&c, v), c.track);
    q.cut_left(16.0);
    ui.text(&percent(v), rect(q.x, q.cy() - 25.0, q.w, 32.0), 26.0, 600, c.text);
    ui.text(what, rect(q.x, q.cy() + 7.0, q.w, 18.0), 12.5, 400, c.dim);
}

/// Small loads with a digit after the point, or everything would be 0%.
fn share(v: f32) -> String {
    let p = v * 100.0;
    smooth_core::i18n::percent(if p < 9.95 { tenths(p as f64) } else { format!("{p:.0}") })
}
fn top(ui: &mut Ui, mut a: Rect, memory: bool) {
    let (st, c) = (ui.st, ui.c);
    ui.text(if memory { tr("Takes the most memory") } else { tr("Works the hardest") }, a.cut_top(28.0), 12.5, 600, c.dim);
    a.cut_top(6.0);
    let self_pid = std::process::id();
    for p in st.top.iter().take(TOP) {
        let mut r = a.cut_top(38.0);
        // Explorer is also the desktop, and Smooth should not offer to end itself.
        let exe_lower = p.exe.to_ascii_lowercase();
        let killable = !exe_lower.ends_with("\\explorer.exe") && !p.pids.contains(&self_pid) && !p.pids.is_empty();
        if killable {
            let s = ui.spot(r, &st.app_name(&p.exe), 10.0, Act::None);
            s.alt = Act::Open(What::Menu(Menu::Process(p.exe.clone(), p.pids.clone())));
        }
        ui.picture(&IconRef::App(p.exe.clone()), r.cut_left(26.0).center(24.0, 24.0));
        r.cut_left(10.0);
        ui.right(&if memory { bytes(p.memory) } else { share(p.cpu) }, r.cut_right(74.0), 12.5, 600, c.text);
        ui.text(&st.app_name(&p.exe), r, 13.0, 400, c.text);
    }
}

/// How tall the sky is at the top of the weather, and where the days begin.
const SKY: f32 = 170.0;
const DAYS: f32 = 342.0;
const CREDIT: f32 = 18.0;
/// The sources, and whose weather it is.
fn foot(st: &State) -> f32 {
    let yandex = st.weathers.iter().any(|w| w.1.from == Origin::Yandex);
    34.0 + 8.0 + CREDIT * (1 + yandex as u8) as f32 + 8.0
}
const DAY_ROW: f32 = 28.0;

/// The colour of a temperature, from violet frost to red heat.
fn warmth(t: f32) -> Color {
    const AT: [(f32, u32); 7] = [(-20.0, 0x8f7bff), (-8.0, 0x5b8dff), (2.0, 0x4cc2ff), (11.0, 0x4bd3a0), (19.0, 0xffd45e), (27.0, 0xff9f4a), (35.0, 0xff5f57)];
    let n = AT.iter().position(|a| a.0 > t).unwrap_or(AT.len() - 1).max(1);
    let (a, b) = (AT[n - 1], AT[n]);
    rgb(a.1).mix(rgb(b.1), ((t - a.0) / (b.0 - a.0)).clamp(0.0, 1.0))
}

fn weather(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let Some(w) = &st.weather else { return };
    let all = ui.p.area();
    ui.out.scene = Some((rect(0.0, 0.0, all.w, SKY), w.sky, w.day, w.wind));
    let town = st.cfg.weather.town.as_ref().map_or("", |t| t.name.as_str());
    // White on every sky. A soft double below keeps it readable while clouds pass.
    let put = |ui: &Ui, s: &str, r: Rect, size: f32, weight: u16| {
        ui.text(s, r.offset(0.0, 1.2), size, weight, Color::BLACK.alpha(0.30));
        ui.text(s, r, size, weight, Color::WHITE);
    };
    put(ui, town, rect(20.0, 15.0, 220.0, 22.0), 15.0, 600);
    put(ui, &degrees(st, w.temp), rect(18.0, 35.0, 220.0, 64.0), 54.0, 600);
    let today = w.days.first().map_or(String::new(), |d| format!("   ↑{}  ↓{}", degrees(st, d.2), degrees(st, d.1)));
    put(ui, &format!("{}{today}", sky_name(w.sky)), rect(20.0, 100.0, 300.0, 20.0), 13.5, 600);

    let mut a = rect(PAD, 144.0, all.w - PAD * 2.0, all.h - 144.0 - 14.0);
    let mut facts = vec![(tr("Feels like"), degrees(st, w.feels)), (tr("Wind"), format!("{:.0} {}", w.wind, tr("km/h")))];
    facts.extend(w.humidity.map(|h| (tr("Humidity"), smooth_core::i18n::percent(h.round()))));
    for (r, (l, v)) in a.cut_top(48.0).columns(facts.len(), 8.0).into_iter().zip(facts) {
        ui.p.fill(r, 14.0, if c.dark { c.card } else { Color::WHITE.alpha(0.62) });
        ui.center(l, rect(r.x + 4.0, r.y + 6.0, r.w - 8.0, 16.0), 11.5, 400, c.dim);
        ui.center(&v, rect(r.x + 4.0, r.y + 22.0, r.w - 8.0, 20.0), 14.5, 600, c.text);
    }
    a.cut_top(10.0);
    let card = a.cut_top(130.0);
    ui.card(card);
    let hours: Vec<_> = w.hours.iter().step_by(2).take(7).collect();
    let cells = card.inset(8.0, 9.0).columns(7, 0.0);
    let (lo, hi) = hours.iter().fold((f32::MAX, f32::MIN), |m, h| (m.0.min(h.1), m.1.max(h.1)));
    let lit = crate::weather::lit(st, w);
    for ((r, (h, t, s, rain)), light) in cells.iter().zip(&hours).zip(lit.iter().step_by(2)) {
        ui.center(&st.clock(*h as i64 * 60), rect(r.x, r.y, r.w, 16.0), 11.0, 400, c.dim);
        ui.sky(rect(r.x, r.y + 19.0, r.w, 24.0).center(24.0, 24.0), *s, *light);
        ui.center(&degrees(st, *t), rect(r.x, r.y + 46.0, r.w, 18.0), 13.5, 600, c.text);
        if *rain >= 10.0 {
            ui.center(&smooth_core::i18n::percent(rain.round()), rect(r.x, r.y + 98.0, r.w, 14.0), 11.0, 600, if c.dark { rgb(0x6cb6ff) } else { rgb(0x1f6fd0) });
        }
    }
    if let ([first, .., last], true) = (&cells[..], hours.len() == 7) {
        // Hardly any change is shown as such, not as mountains.
        let k = (hi - lo).max(4.0);
        let values: Vec<f32> = hours.iter().map(|h| 0.5 + (h.1 - (lo + hi) / 2.0) / k * 0.86).collect();
        // Where no rain is expected there is more room.
        let high = if hours.iter().any(|h| h.3 >= 10.0) { 26.0 } else { 40.0 };
        let line = rect(first.cx(), first.y + 68.0, last.cx() - first.cx(), high);
        ui.p.chart(line, &values, 2.2, warmth((lo + hi) / 2.0), true);
        for (r, v) in cells.iter().zip(&values) {
            ui.p.circle(r.cx(), line.bottom() - v * line.h, 2.4, c.text);
        }
    }
    let foot = foot(st);
    sources(ui, rect(a.x, all.h - foot, a.w, 34.0));
    credit(ui, w, rect(a.x, all.h - foot + 42.0, a.w, CREDIT));
    a = rect(a.x, DAYS, a.w, all.h - DAYS - foot - 4.0);
    let days: Vec<_> = w.days.iter().take(5.min((a.h / DAY_ROW) as usize)).collect();
    let (lo, hi) = days.iter().fold((f32::MAX, f32::MIN), |m, d| (m.0.min(d.1), m.1.max(d.2)));
    for (n, (d, l, h, s)) in days.into_iter().enumerate() {
        let mut r = a.cut_top(DAY_ROW);
        let name = if n == 0 { tr("Today").to_string() } else { capital(weekday(d.weekday())) };
        ui.text(&name, r.cut_left(106.0), 13.0, if n == 0 { 600 } else { 400 }, c.text);
        ui.sky(r.cut_left(30.0).center(22.0, 22.0), *s, true);
        ui.right(&degrees(st, *l), r.cut_left(38.0), 12.5, 400, c.dim);
        ui.right(&degrees(st, *h), r.cut_right(36.0), 13.0, 600, c.text);
        let b = rect(r.x + 10.0, r.cy() - 3.0, r.w - 14.0, 6.0);
        let k = (hi - lo).max(1.0);
        let on = |t: f32| b.x + b.w * ((t - lo) / k).clamp(0.0, 1.0);
        ui.p.fill(b, 3.0, c.track);
        let wide = (on(*h) - on(*l)).max(8.0);
        ui.p.fill_gradient(rect(on(*l).min(b.right() - wide), b.y, wide, b.h), 3.0, &[(0.0, warmth(*l)), (0.5, warmth((l + h) / 2.0)), (1.0, warmth(*h))], true);
        if n == 0 {
            // Where between the two it is now.
            let x = on(w.temp).clamp(b.x + 4.0, b.right() - 4.0);
            ui.p.circle(x, b.cy(), 6.0, c.solid);
            ui.p.circle(x, b.cy(), 4.0, c.text);
        }
    }
}
/// What each source says about now. The one that is pressed is believed from then on; `Auto` believes whoever was right lately.
fn sources(ui: &mut Ui, r: Rect) {
    let st = ui.st;
    let chosen = st.cfg.weather.source;
    let act = |s: Source| Act::Set(std::rc::Rc::new(move |c: &mut smooth_core::config::Config| c.weather.source = s));
    let mut items = vec![(tr("Automatic").to_string(), chosen == Source::Auto, act(Source::Auto))];
    for (o, s) in [(Origin::OpenMeteo, Source::OpenMeteo), (Origin::Yr, Source::Yr), (Origin::Yandex, Source::Yandex)] {
        if let Some((_, w)) = st.weathers.iter().find(|w| w.1.from == o) {
            items.push((format!("{} {}", short_name(o), degrees(st, w.temp)), chosen == s, act(s)));
        }
    }
    ui.segments(r, &items);
}
pub fn short_name(o: Origin) -> &'static str {
    match o {
        Origin::OpenMeteo => "Open-Meteo",
        Origin::Yr => "Yr",
        Origin::Yandex => tr("Yandex"),
    }
}
/// Whose numbers these are, with the way there. Yandex asks for just these words, in this language, wherever its numbers are.
fn credit(ui: &mut Ui, w: &smooth_core::feeds::Weather, r: Rect) {
    let yandex = ui.st.weathers.iter().any(|w| w.1.from == Origin::Yandex);
    let mut days: Vec<&str> = vec![];
    for o in w.whose.iter().skip(1) {
        if !days.contains(&short_name(*o)) {
            days.push(short_name(*o));
        }
    }
    let who = format!("{} · {}", tr("Now: {}").replace("{}", short_name(w.from)), tr("then {}").replace("{}", &days.join(", ")));
    let c = ui.c;
    let mut lines = vec![(who, w.from)];
    if yandex {
        lines.push(("Данные предоставлены сервисом Яндекс Погода".into(), Origin::Yandex));
    }
    for (n, (s, o)) in lines.into_iter().enumerate() {
        let r = r.offset(0.0, n as f32 * CREDIT);
        let wide = (ui.p.measure(&s, 11.0, 400) + 16.0).min(r.w);
        let r = r.center(wide, r.h);
        ui.center(&s, r, 11.0, 400, c.dim);
        ui.spot(r, &s, r.h / 2.0, Act::Url(o.page().into()));
    }
}
fn sky_name(s: smooth_core::feeds::Sky) -> &'static str {
    use smooth_core::feeds::Sky::*;
    match s {
        Clear => tr("Clear"),
        Partly => tr("Partly cloudy"),
        Cloudy => tr("Cloudy"),
        Fog => tr("Fog"),
        Rain => tr("Rain"),
        Snow => tr("Snow"),
        Storm => tr("Storm"),
    }
}

/// What a limit is on, in words.
pub fn window_name(w: &Window) -> String {
    match w.length / DAY {
        _ if !w.label.is_empty() => &w.label,
        _ if w.length == 0 => tr("Limit"),
        0 | 1 => tr("Session"),
        2..=10 => tr("Week"),
        _ => tr("Month"),
    }
    .to_string()
}
/// The accounts of the panel.
fn plans(st: &State) -> impl Iterator<Item = &Plan> {
    st.accounts.iter().zip(seats(&st.cfg.ai, &st.accounts)).filter(|x| x.1 != Seat::Hidden).map(|x| x.0)
}
const HEAD: f32 = 30.0;
const LIMIT: f32 = 44.0;
const LINE: f32 = 20.0;
/// The worst that is about to happen to an account.
fn trouble(p: &Plan, now: i64) -> Option<String> {
    let soon = p.windows.iter().filter(|w| w.used < 99.5).filter_map(|w| Some((w.runs_out(now)?, w)));
    soon.min_by_key(|s| s.0).map(|(s, w)| format!("{}: {}", window_name(w), tr("at this pace runs out in {}").replace("{}", &span(s))))
}
fn plan_height(p: &Plan, now: i64) -> f32 {
    let lines = trouble(p, now).is_some() as u8 + (p.spare > 0) as u8;
    26.0 + HEAD + p.windows.len() as f32 * LIMIT + lines as f32 * LINE + 10.0
}
fn plans_height(st: &State) -> f32 {
    plans(st).map(|p| plan_height(p, utc(st))).sum()
}

fn limits(ui: &mut Ui, mut a: Rect) {
    let st = ui.st;
    let gear = rect(a.right() - 26.0, a.y - 3.0, 30.0, 30.0);
    let what = if st.cfg.ai.count == Count::Left { tr("what is left") } else { tr("what is used") };
    let w = ui.p.measure(tr("AI limits"), 15.0, 600) + 9.0;
    ui.text(what, rect(a.x + w, a.y + 1.0, a.w - w - 30.0, 24.0), 12.5, 400, ui.c.faint);
    title(ui, &mut a, tr("AI limits"), "");
    ui.icon_button(gear, g::SETTINGS, tr("Settings"), Act::Open(What::Settings(Page::Ai)));
    a.cut_top(4.0);
    if plans(st).next().is_none() {
        let foot = a.cut_bottom(36.0);
        ui.empty(a, g::BOLT, tr("No numbers yet"), tr("Choose where they should come from"));
        ui.button(foot, None, tr("Choose sources"), Kind::Normal, Act::Open(What::Settings(Page::Ai)));
        return;
    }
    ui.out.body = Some((a, plans_height(st)));
}
fn plan(ui: &mut Ui, r: Rect, p: &Plan) {
    let (st, c, now) = (ui.st, ui.c, utc(ui.st));
    ui.card(r);
    let mut q = r.inset(15.0, 13.0);
    let mut h = q.cut_top(HEAD).inset(0.0, 1.0);
    h.h = 22.0;
    // The program of that service lends its icon, if it is here.
    let app = st.apps.iter().find(|a| a.name.eq_ignore_ascii_case(&p.maker)).or_else(|| st.apps.iter().find(|a| a.name.starts_with(&p.maker)));
    let icon = h.cut_left(22.0);
    match app {
        Some(a) => ui.picture(&IconRef::App(a.id.clone()), icon),
        None => letter(ui.p, &c, &p.maker, icon),
    }
    h.cut_left(9.0);
    if now - p.seen > 1800 {
        let old = tr("Last seen {} ago").replace("{}", &span(now - p.seen));
        let w = ui.p.measure(&old, 11.5, 400) + 4.0;
        ui.right(&old, h.cut_right(w), 11.5, 400, c.faint);
    }
    let w = ui.p.measure(&p.name, 14.0, 600).min(h.w) + 7.0;
    ui.text(&p.name, h.cut_left(w), 14.0, 600, c.text);
    if p.name != p.maker {
        ui.text(&p.maker, h, 12.0, 400, c.faint);
    }
    for w in &p.windows {
        let mut l = q.cut_top(LIMIT);
        let w = w.current(now);
        let v = w.used / 100.0;
        let shown = st.cfg.ai.shown(v);
        let mut t = l.cut_top(20.0);
        ui.right(&percent(shown), t.cut_right(42.0), 13.0, 600, if v > 0.8 { load_color(&c, v) } else { c.text });
        let left = w.resets_at - now;
        let when = match left {
            _ if w.resets_at == 0 => String::new(),
            1.. => tr("resets in {}").replace("{}", &span(left)),
            _ => tr("just reset").into(),
        };
        let long = ui.p.measure(&when, 12.0, 400) + 6.0;
        ui.right(&when, t.cut_right(long), 12.0, 400, c.faint);
        ui.text(&window_name(&w), t, 13.0, 400, c.dim);
        let bar = rect(l.x, l.y + 5.0, l.w, 7.0);
        ui.p.fill(bar, 3.5, load_track(&c, v));
        if shown > 0.0 {
            ui.p.fill(rect(bar.x, bar.y, (bar.w * shown.min(1.0)).max(7.0), 7.0), 3.5, load_color(&c, v));
        }
        // Where an even pace would be by now.
        if let Some(g) = w.gone(now) {
            let x = bar.x + bar.w * st.cfg.ai.shown(g);
            ui.p.fill(rect(x.clamp(bar.x + 1.0, bar.right() - 3.0), bar.y - 2.0, 2.0, 11.0), 1.0, c.text.alpha(0.55));
        }
    }
    if let Some(t) = trouble(p, now) {
        ui.text(&t, q.cut_top(LINE), 12.0, 400, c.warn);
    }
    if p.spare > 0 {
        ui.text(&plural(p.spare as u64, "reset left to use", "resets left to use"), q.cut_top(LINE), 12.0, 400, c.dim);
    }
}

fn github(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let user = &st.cfg.feeds.github;
    title(ui, &mut a, "GitHub", user);
    if user.is_empty() || st.github.is_empty() {
        ui.empty(rect(a.x, a.y, a.w, a.h - 46.0), g::CODE, if user.is_empty() { tr("Whose contributions?") } else { tr("Nothing to show yet") }, tr("Enter a user name in settings"));
        ui.button(a.cut_bottom(36.0), None, tr("Open settings"), Kind::Normal, Act::Open(What::Settings(Page::Feeds)));
        return;
    }
    let today = st.today();
    let sum = |n: i64| st.github.iter().filter(|d| d.0 > today.add(-n) && d.0 <= today).map(|d| d.2 as u64).sum::<u64>();
    let row = a.cut_top(56.0).columns(3, 8.0);
    for (r, (l, v)) in row.into_iter().zip([(tr("Today"), sum(1)), (tr("Week"), sum(7)), (tr("Streak"), streak(st, today))]) {
        ui.card(r);
        ui.text(&v.to_string(), rect(r.x + 13.0, r.y + 7.0, r.w - 20.0, 24.0), 18.0, 600, c.text);
        ui.text(l, rect(r.x + 13.0, r.y + 31.0, r.w - 20.0, 16.0), 11.5, 400, c.dim);
    }
    a.cut_top(12.0);
    let weeks = 24;
    let first = today.week_start(st.cfg.general.week_starts_monday).add(-(weeks - 1) * 7);
    let cell = (a.w + 3.0) / weeks as f32;
    for d in &st.github {
        let n = d.0.days() - first.days();
        if n >= 0 && d.0 <= today {
            ui.p.fill(rect(a.x + (n / 7) as f32 * cell, a.y + (n % 7) as f32 * cell, cell - 3.0, cell - 3.0), 3.4, level_color(&c, d.1));
        }
    }
    let area = rect(a.x, a.y, a.w, 7.0 * cell);
    ui.spot(area, tr("Open profile"), 6.0, Act::Url(format!("https://github.com/{user}"))).glow = None;
}
fn streak(st: &State, today: Date) -> u64 {
    let n = |d: Date| st.github.iter().find(|x| x.0 == d).map_or(0, |x| x.2);
    // Today does not break the streak until it is over.
    let start = if n(today) > 0 { 0 } else { 1 };
    (start..400i64).take_while(|i| n(today.add(-i)) > 0).count() as u64
}

/// Posts that came since the list was last open.
pub fn unread(st: &State) -> usize {
    news_shown(st, None).filter(|p| p.at > st.news.seen).count()
}
/// All news of the chosen channels, the newest first.
pub fn headlines(st: &State) -> impl Iterator<Item = &smooth_core::news::Post> {
    news_shown(st, None)
}
fn news_shown<'a>(st: &'a State, topic: Option<&'a str>) -> impl Iterator<Item = &'a smooth_core::news::Post> {
    smooth_core::news::shown(&st.news.posts, &st.cfg.news.channels, st.cfg.news.hide_ads, topic)
}
const POST: f32 = 104.0;
const POSTS: usize = 80;
fn news(ui: &mut Ui, mut a: Rect) {
    let st = ui.st;
    let gear = rect(a.right() - 26.0, a.y - 3.0, 30.0, 30.0);
    title(ui, &mut a, tr("News"), "");
    ui.icon_button(gear, g::SETTINGS, tr("Settings"), Act::Open(What::Settings(Page::Feeds)));
    a.cut_top(4.0);
    let topics = smooth_core::news::topics(&st.cfg.news.channels);
    if topics.len() > 1 {
        let mut items = vec![(tr("All").to_string(), st.news_topic.is_none(), Act::NewsTopic(None))];
        items.extend(topics.into_iter().take(6).map(|t| (t.clone(), st.news_topic.as_ref() == Some(&t), Act::NewsTopic(Some(t)))));
        ui.segments(a.cut_top(36.0), &items);
        a.cut_top(10.0);
    }
    let n = news_shown(st, st.news_topic.as_deref()).take(POSTS).count();
    if n == 0 {
        let failed = !st.cfg.news.channels.is_empty() && st.news_failed.len() == st.cfg.news.channels.len();
        ui.empty(a, g::NEWS, if failed { tr("Telegram does not answer") } else { tr("Nothing here yet") }, if failed { tr("Its page t.me cannot be reached from this network") } else { "" });
        return;
    }
    ui.out.body = Some((a, n as f32 * POST));
}
fn news_list(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let posts: Vec<_> = news_shown(st, st.news_topic.as_deref()).take(POSTS).cloned().collect();
    for p in &posts {
        let r = a.cut_top(POST);
        let r = rect(r.x, r.y, r.w, r.h - 8.0);
        let spot = ui.spot(r, &p.name, 16.0, Act::Url(p.link()));
        spot.detail = p.text.clone();
        spot.alt = Act::Url(p.page());
        if !ui.p.sees(r) {
            continue;
        }
        ui.card(r);
        let mut q = r.inset(14.0, 10.0);
        if let Some(url) = &p.picture {
            let pic = q.cut_right(112.0);
            q.cut_right(12.0);
            match st.icon(&format!("{}{}/{} {url}", crate::jobs::NEWS, p.channel, p.id)) {
                Some(b) => ui.p.image(&b, pic, 10.0, 1.0),
                None => ui.p.fill(pic, 10.0, c.track),
            }
            if p.video {
                let mid = pic.center(28.0, 28.0);
                ui.p.circle(mid.cx(), mid.cy(), 14.0, Color::BLACK.alpha(0.55));
                ui.p.icon(g::PLAY, mid, 12.0, Color::WHITE);
            }
        }
        let mut head = q.cut_top(18.0);
        q.cut_top(4.0);
        if p.at > st.news_before {
            ui.p.circle(head.x + 3.0, head.cy(), 3.0, c.accent);
            head.cut_left(11.0);
        }
        let ago = super::home::ago(st, p.at);
        let w = ui.p.measure(&ago, 12.0, 400) + 4.0;
        ui.right(&ago, head.cut_right(w), 12.0, 400, c.faint);
        head.cut_right(8.0);
        ui.text(&p.name, head, 12.5, 600, c.dim);
        ui.para(&fitted(ui, &p.text, q), q, 13.0, c.text);
    }
}
/// As many words as there is room for.
fn fitted(ui: &Ui, s: &str, r: Rect) -> String {
    // More than this never fits, and long posts take long to measure.
    let s: String = s.replace('\n', " ").chars().take(360).collect();
    let fits = |s: &str| ui.p.shared().measure(s, 13.0, 400, Some(r.w)).1 <= r.h + 1.0;
    if fits(&s) {
        return s;
    }
    let all: Vec<char> = s.chars().collect();
    let (mut lo, mut hi) = (0, all.len());
    while lo + 1 < hi {
        let mid = (lo + hi) / 2;
        let t: String = all[..mid].iter().collect::<String>() + "…";
        if fits(&t) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    all[..lo].iter().collect::<String>().trim_end().to_string() + "…"
}

const RATE: f32 = 52.0;
fn rates(ui: &mut Ui, mut a: Rect) {
    let st = ui.st;
    let gear = rect(a.right() - 26.0, a.y - 3.0, 30.0, 30.0);
    title(ui, &mut a, tr("Rates"), "");
    ui.icon_button(gear, g::SETTINGS, tr("Settings"), Act::Open(What::Settings(Page::Feeds)));
    a.cut_top(4.0);
    let codes = &st.cfg.rates.codes;
    if codes.is_empty() || st.rates.table.is_empty() && st.rates.live.is_empty() {
        ui.empty(a, g::MONEY, tr("Nothing here yet"), tr("Choose currencies and coins in the settings"));
        return;
    }
    let foot = a.cut_bottom(20.0);
    a.cut_bottom(8.0);
    // The table of a day long gone should not look like today's.
    let day = Date::parse(&st.rates.day).map_or(String::new(), |d| format!("{} {:02}.{:02}", tr("Currencies as of"), d.d, d.m));
    ui.text(&day, foot, 11.5, 400, ui.c.faint);
    ui.right(tr("Coins: Kraken"), foot, 11.5, 400, ui.c.faint);
    ui.out.body = Some((a, codes.len() as f32 * RATE));
}
fn rates_list(ui: &mut Ui, mut a: Rect) {
    use smooth_core::rates::{coin, money, symbol};
    let (st, c) = (ui.st, ui.c);
    let cfg = &st.cfg.rates;
    for code in &cfg.codes {
        let r = a.cut_top(RATE);
        let r = rect(r.x, r.y, r.w, r.h - 6.0);
        let on = cfg.bar.contains(code);
        let this = code.clone();
        let act = Act::Set(std::rc::Rc::new(move |c| if on { c.rates.bar.retain(|x| *x != this) } else { c.rates.bar.push(this.clone()) }));
        let found = st.rates.rate(code, cfg.base());
        let s = ui.spot(r, code, 14.0, act);
        s.detail = found.as_ref().map_or(String::new(), |f| money(f.value, &f.quote));
        s.tip = Some(if on { tr("Take off the bar") } else { tr("Show on the bar") }.into());
        ui.card(r);
        let mut q = r.inset(12.0, 0.0);
        let b = q.cut_left(30.0).center(30.0, 30.0);
        ui.p.circle(b.cx(), b.cy(), 15.0, if coin(code) { c.accent.alpha(0.22) } else { c.track });
        let sign = symbol(code).map(str::to_string).unwrap_or_else(|| code.chars().take(1).collect());
        ui.center(&sign, b, 14.0, 600, if coin(code) { c.accent } else { c.text });
        q.cut_left(11.0);
        let Some(f) = found else {
            ui.text(code, q, 13.5, 600, c.text);
            ui.right(if code == cfg.base() { "1" } else { "–" }, q, 13.5, 400, c.faint);
            continue;
        };
        let change = q.cut_right(62.0);
        if let Some(d) = f.change {
            let col = if d.abs() < 0.05 {
                c.faint
            } else if d > 0.0 {
                c.good
            } else {
                c.bad
            };
            ui.right(&smooth_core::i18n::decimal(format!("{d:+.1}%")), change, 12.0, 600, col);
        }
        ui.right(&money(f.value, &f.quote), q, 14.0, 600, c.text);
        let name = if f.units > 1 { format!("{} {code}", f.units) } else { code.clone() };
        let w = ui.p.measure(&name, 13.5, 600) + 8.0;
        ui.text(&name, q, 13.5, 600, c.text);
        if on {
            ui.p.icon(g::PIN, rect(q.x + w, q.y, 14.0, q.h), 11.0, c.faint);
        }
    }
}

type Game = smooth_core::matches::Game;
const GAME: f32 = 74.0;
const GAMES: usize = 40;
/// The sign of a team, or its first letter until that is here.
pub fn crest(ui: &mut Ui, s: &smooth_core::matches::Side, r: Rect) {
    if s.id.is_empty() {
        // Not somebody, but a race or a tournament.
        return ui.p.icon(g::TROPHY, r, r.h * 0.7, ui.c.dim);
    }
    let from = if s.pic.is_empty() { String::new() } else { format!("@{}", s.pic) };
    match ui.st.icon(&format!("{}{}{from}", crate::jobs::CREST, s.id)) {
        Some(b) => ui.p.image_fit(&b, r, 1.0),
        None => letter(ui.p, &ui.c, &s.name, r),
    }
}
/// `17:00` today, `Tu 22:45` this week, `14.02` later.
pub fn kick_off(st: &State, g: &Game) -> String {
    let at = smooth_platform::util::to_local(g.at);
    let (day, today) = (Date::of(at), st.today());
    let hour = if g.timed { st.clock(smooth_core::date::minutes(at)) } else { String::new() };
    match day.days() - today.days() {
        0 if g.timed => hour,
        0 => tr("Today").into(),
        1..=6 => format!("{} {hour}", capital(weekday_short(day.weekday()))).trim().into(),
        _ => format!("{:02}.{:02}", day.d, day.m),
    }
}
pub fn minute(g: &Game) -> String {
    if g.stage == smooth_core::matches::Stage::Pause {
        tr("Break").into()
    } else {
        g.clock.clone()
    }
}
fn games(st: &State) -> Vec<&Game> {
    use smooth_core::matches::Stage;
    let now = utc(st);
    let over = |g: &&Game| matches!(g.stage, Stage::Over);
    if st.played {
        st.games.iter().rev().filter(over).take(GAMES).collect()
    } else {
        st.games.iter().filter(|g| g.on() || matches!(g.stage, Stage::Ahead | Stage::Off) && g.at > now - 4 * 3600).take(GAMES).collect()
    }
}
fn matches(ui: &mut Ui, mut a: Rect) {
    let st = ui.st;
    let gear = rect(a.right() - 26.0, a.y - 3.0, 30.0, 30.0);
    title(ui, &mut a, tr("Matches"), "");
    ui.icon_button(gear, g::SETTINGS, tr("Settings"), Act::Open(What::Settings(Page::Feeds)));
    a.cut_top(4.0);
    if st.cfg.matches.teams.is_empty() {
        let foot = a.cut_bottom(36.0);
        ui.empty(a, g::TROPHY, tr("Whom do you support?"), tr("Choose teams and athletes in the settings"));
        ui.button(foot, None, tr("Open settings"), Kind::Normal, Act::Open(What::Settings(Page::Feeds)));
        return;
    }
    ui.segments(a.cut_top(36.0), &[(tr("Coming up").into(), !st.played, Act::Played(false)), (tr("Results").into(), st.played, Act::Played(true))]);
    a.cut_top(10.0);
    let n = games(st).len();
    if n == 0 {
        ui.empty(a, g::TROPHY, tr("Nothing here yet"), if st.games_failed { tr("The source does not answer") } else { "" });
        return;
    }
    let foot = a.cut_bottom(18.0);
    a.cut_bottom(6.0);
    let from = if st.panda { format!("{}, PandaScore", tr("Sources: ESPN, fnl.pro")) } else { tr("Sources: ESPN, fnl.pro").into() };
    ui.right(&from, foot, 11.5, 400, ui.c.faint);
    ui.out.body = Some((a, n as f32 * GAME));
}
fn games_list(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    for g in games(st) {
        let r = a.cut_top(GAME);
        let r = rect(r.x, r.y, r.w, r.h - 8.0);
        let s = ui.spot(r, &format!("{} – {}", g.home.name, g.away.name), 16.0, Act::Url(g.page()));
        s.detail = if g.home.says().is_empty() { kick_off(st, g) } else { g.line() };
        if !ui.p.sees(r) {
            continue;
        }
        ui.card(r);
        let mut q = r.inset(14.0, 8.0);
        let when = q.cut_right(112.0);
        q.cut_right(8.0);
        let won = |x: &smooth_core::matches::Side, y: &smooth_core::matches::Side| g.on() || x.goals.zip(y.goals).map_or(x.mark != "L", |(x, y)| x >= y);
        for (n, (s, o)) in [(&g.home, &g.away), (&g.away, &g.home)].into_iter().enumerate() {
            let mut l = rect(q.x, q.y + n as f32 * 25.0, q.w, 25.0);
            crest(ui, s, l.cut_left(20.0).center(20.0, 20.0));
            l.cut_left(9.0);
            let col = if won(s, o) { c.text } else { c.dim };
            let says = s.says();
            if !says.is_empty() {
                let w = ui.p.measure(&says, 14.5, 600).max(24.0) + 4.0;
                ui.right(&says, l.cut_right(w), 14.5, 600, col);
            }
            let mine = st.cfg.matches.teams.iter().any(|t| t.id == s.id);
            ui.text(&s.name, l, 13.5, if mine { 600 } else { 400 }, col);
        }
        let (top, low) = (rect(when.x, when.y, when.w, 25.0), rect(when.x, when.y + 25.0, when.w, 25.0));
        use smooth_core::matches::Stage;
        match g.stage {
            Stage::Playing | Stage::Pause => ui.right(&minute(g), top, 13.5, 600, c.good),
            Stage::Off => ui.right(tr("Postponed"), top, 12.5, 400, c.warn),
            _ => {
                let at = smooth_platform::util::to_local(g.at);
                let (day, near) = (Date::of(at), kick_off(st, g));
                let date = format!("{:02}.{:02}", day.d, day.m);
                let soon = (0..=6).contains(&(day.days() - st.today().days()));
                let clock = if g.timed && g.stage == Stage::Ahead && !soon {
                    format!("{date} {}", st.clock(smooth_core::date::minutes(at)))
                } else if soon {
                    near
                } else {
                    date
                };
                ui.right(&clock, top, 12.5, 600, c.text)
            }
        }
        ui.right(&g.league, low, 11.5, 400, c.faint);
    }
}

fn screen(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let today = st.today();
    let day = today.add(st.screen_day);
    let mut h = a.cut_top(34.0);
    a.cut_top(6.0);
    if st.screen_day < 0 {
        ui.icon_button(h.cut_right(30.0).center(28.0, 28.0), g::RIGHT, tr("Next day"), Act::ScreenDay(st.screen_day + 1));
    } else {
        h.cut_right(30.0);
    }
    ui.icon_button(h.cut_right(30.0).center(28.0, 28.0), g::LEFT, tr("Previous day"), Act::ScreenDay(st.screen_day - 1));
    let name = match st.screen_day {
        0 => tr("Today").to_string(),
        -1 => tr("Yesterday").to_string(),
        _ => smooth_core::i18n::long_date(day),
    };
    ui.text(tr("Screen time"), h, 15.0, 600, c.text);
    let mut t = a.cut_top(60.0);
    ui.text(&span(st.screen.total(day)), rect(t.x, t.y, t.w, 34.0), 28.0, 600, c.text);
    ui.text(&name, rect(t.x, t.y + 35.0, t.w, 18.0), 12.5, 400, c.dim);
    t = a.cut_top(118.0);
    a.cut_top(8.0);
    let first = day.week_start(st.cfg.general.week_starts_monday);
    let week: Vec<_> = (0..7).map(|i| first.add(i)).collect();
    let max = week.iter().map(|d| st.screen.total(*d)).max().unwrap_or(0).max(3600) as f32;
    for (d, r) in week.into_iter().zip(t.columns(7, 8.0)) {
        let v = st.screen.total(d) as f32 / max;
        let bar = rect(r.x + 4.0, r.y, r.w - 8.0, r.h - 24.0);
        ui.p.fill(bar, 8.0, c.card);
        let q = rect(bar.x, bar.bottom() - (bar.h * v).max(if v > 0.0 { 8.0 } else { 0.0 }), bar.w, (bar.h * v).max(8.0));
        if v > 0.0 {
            ui.p.fill(q, 8.0, if d == day { c.accent } else { c.accent.alpha(0.38) });
        }
        ui.center(
            weekday_short(d.weekday()).trim_end_matches('.'),
            rect(r.x - 4.0, r.bottom() - 19.0, r.w + 8.0, 16.0),
            11.0,
            if d == day { 600 } else { 400 },
            if d == day { c.text } else { c.faint },
        );
        if d <= today {
            ui.spot(r, &format!("{}: {}", weekday(d.weekday()), span(st.screen.total(d))), 9.0, Act::ScreenDay(d.days() - today.days())).role = Role::Radio(d == day);
        }
    }
    let top = st.screen.top(day, 6);
    if top.is_empty() {
        ui.text(tr("Nothing recorded that day"), a.cut_top(38.0), 13.0, 400, c.faint);
    }
    for (id, s) in top {
        let mut r = a.cut_top(38.0);
        ui.picture(&IconRef::App(id.clone()), r.cut_left(26.0).center(24.0, 24.0));
        r.cut_left(10.0);
        ui.right(&span(s), r.cut_right(74.0), 12.5, 600, c.text);
        ui.text(&st.app_name(&id), r, 13.0, 400, c.text);
    }
}

/// A preview represents the whole app. Never guess between two sessions or use the current player as a fallback.
fn preview_player<'a>(st: &'a State, id: &str) -> Option<&'a Player> {
    if !st.cfg.home.media || st.players.is_empty() {
        return None;
    }
    let windows = st.wins.iter().filter_map(|w| Some((st.owner.get(&w.hwnd)?.as_str(), w.aumid.as_str(), w.exe.as_str())));
    let mut matches = st.players.iter().filter(|p| smooth_core::tasks::media_owner(&p.app, windows.clone()) == Some(id));
    let p = matches.next()?;
    (matches.next().is_none() && (p.can_prev || p.can_play_pause || p.can_next)).then_some(p)
}

/// All windows of one app, as live pictures.
fn app_windows(ui: &mut Ui, id: &str) {
    let (st, c) = (ui.st, ui.c);
    let list = st.windows_on(id, ui.ctx.monitor);
    let mut area = ui.p.area();
    let player = preview_player(st, id);
    if let Some(p) = player {
        let keys = area.cut_bottom(TRANSPORT).offset(0.0, -10.0);
        let cmd = |b| Cmd::Preview(p.key, b);
        let toggle = if p.playing { Button::Pause } else { Button::Play };
        super::home::transport_keys(ui, keys, p.playing, p.can_prev.then(|| cmd(Button::Previous)), p.can_play_pause.then(|| cmd(toggle)), p.can_next.then(|| cmd(Button::Next)));
    }
    let rows = list.len().div_ceil(4).max(1);
    let step = ((area.h - 20.0) / rows as f32).min(176.0);
    for (n, w) in list.iter().enumerate() {
        let r = rect(13.0 + (n % 4) as f32 * 236.0, 13.0 + (n / 4) as f32 * step, PREVIEW.0, step - 6.0);
        let on = w.hwnd == st.active;
        if on {
            ui.p.fill(r, 15.0, c.accent.alpha(0.18));
        }
        ui.spot(r, &w.title, 15.0, Act::Window(w.hwnd)).role = Role::Radio(on);
        preview(ui, w, r, true, player);
    }
}
/// The name of a window and what it looks like now. `closes`: with a button for that.
fn preview(ui: &mut Ui, w: &Win, r: Rect, closes: bool, player: Option<&Player>) {
    let mut h = rect(r.x + 10.0, r.y + 4.0, r.w - 14.0, 28.0);
    let x = h.cut_right(26.0);
    if closes {
        ui.icon_button(x.center(24.0, 24.0), g::CLOSE, &format!("{} {}", tr("Close"), w.title), Act::CloseWindow(w.hwnd));
    }
    ui.text(&w.title, h, 12.0, 400, ui.c.text);
    let shot = rect(r.x + 8.0, r.y + 34.0, r.w - 16.0, r.h - 42.0);
    if shot.h <= 0.0 {
        return;
    }
    ui.p.fill(shot, 9.0, ui.c.card);
    if w.minimized {
        if let (Some(p), Some(t), Some(cover)) = (player, &ui.st.track, &ui.st.cover) {
            if shot.h > 24.0 && p.app.eq_ignore_ascii_case(&t.app) {
                let side = (shot.h - 16.0).min(104.0);
                let tint = music_color(ui.st);
                ui.p.fill_gradient(shot, 9.0, &[(0.0, tint.alpha(0.26)), (1.0, tint.alpha(0.08))], true);
                ui.p.image(&cover.1, shot.center(side, side), 10.0, 1.0);
                return;
            }
        }
        // The window manager keeps the last picture of it, which covers this. One that was never open has none.
        if let Some(id) = ui.st.owner.get(&w.hwnd) {
            ui.picture(&IconRef::App(id.clone()), shot.center(40.0, 40.0));
        }
    }
    ui.out.thumbs.push((w.hwnd, shot));
}

pub fn body(ui: &mut Ui, w: &What) {
    let st = ui.st;
    let mut a = ui.p.area();
    if *w == What::Widget(Island::Ai) {
        let all: Vec<_> = plans(st).cloned().collect();
        for p in &all {
            let r = a.cut_top(plan_height(p, utc(st)));
            plan(ui, rect(r.x, r.y, r.w, r.h - 10.0), p);
        }
        return;
    }
    if *w == What::Widget(Island::Rates) {
        return rates_list(ui, a);
    }
    if *w == What::Widget(Island::Matches) {
        return games_list(ui, a);
    }
    if *w == What::Widget(Island::News) {
        return news_list(ui, a);
    }
    if *w != What::Widget(Island::Wallpaper) {
        return;
    }
    for row in st.wallpapers.chunks(3) {
        for (p, r) in row.iter().zip(a.cut_top(88.0).columns(3, 8.0)) {
            let r = rect(r.x, r.y, r.w, r.h - 8.0);
            match st.icon(&format!("wall:{p}")) {
                Some(b) => ui.p.image(&b, r, 12.0, 1.0),
                None => ui.p.fill(r, 12.0, ui.c.card),
            }
            let name = smooth_platform::util::file_stem(p);
            ui.spot(r, &name, 12.0, Act::Wallpaper(p.clone()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn warmth_goes_from_frost_to_heat() {
        assert_eq!((warmth(-60.0).hex(), warmth(60.0).hex()), (rgb(0x8f7bff).hex(), rgb(0xff5f57).hex()));
        assert_eq!(warmth(2.0).hex(), rgb(0x4cc2ff).hex());
        assert!(warmth(35.0).r > warmth(10.0).r && warmth(-10.0).b > warmth(20.0).b);
    }

    fn example() -> State {
        let mut st = State::new(Default::default(), smooth_platform::util::SystemLook { dark: true, apps_dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        st.owner.insert(1, "Player".into());
        st.wins.push(Win { hwnd: 1, title: "Other.exe".into(), aumid: "Player.Id".into(), exe: r"C:\Apps\Player.exe".into(), pid: 1, minimized: false, monitor: 1 });
        for (key, app) in [(1, "Other.exe"), (2, "player.EXE")] {
            st.players.push(Player { key, app: app.into(), playing: key == 1, can_play_pause: true, can_prev: false, can_next: false });
        }
        st
    }

    #[test]
    fn shared_executable_does_not_target_another_profile() {
        let mut st = example();
        st.owner.insert(2, "Work".into());
        st.wins.push(Win { hwnd: 2, aumid: "Work.Id".into(), ..st.wins[0].clone() });
        assert!(preview_player(&st, "Player").is_none());
        assert!(preview_player(&st, "Work").is_none());
        st.players[1].app = "Work.Id".into();
        assert!(preview_player(&st, "Player").is_none());
        assert_eq!(preview_player(&st, "Work").unwrap().key, 2);
    }

    #[test]
    fn whole_numbers_have_no_zero_behind_them() {
        assert_eq!([80 << 20, 900 << 20, 3 << 29, 16 << 30].map(bytes), ["80 MB", "900 MB", "1.5 GB", "16 GB"]);
        assert_eq!([0.0, 0.004, 0.06, 0.0999, 0.12].map(share), ["0%", "0.4%", "6%", "10%", "12%"]);
    }

    #[test]
    fn preview_targets_the_owner_even_when_paused() {
        let mut st = example();
        assert_eq!(preview_player(&st, "Player").unwrap().key, 2);
        assert!(preview_player(&st, "Unrelated").is_none());
        for name in ["PLAYER.ID", "player", r"C:\Apps\Player.exe"] {
            st.players[1].app = name.into();
            assert_eq!(preview_player(&st, "Player").unwrap().key, 2);
        }
        st.players.pop();
        assert!(preview_player(&st, "Player").is_none());
    }

    #[test]
    fn preview_has_no_controls_for_ambiguous_disabled_or_read_only_sessions() {
        let mut st = example();
        st.players[0].app = "Player.exe".into();
        assert!(preview_player(&st, "Player").is_none());
        st.players.pop();
        st.cfg.home.media = false;
        assert!(preview_player(&st, "Player").is_none());
        st.cfg.home.media = true;
        st.players[0].can_play_pause = false;
        assert!(preview_player(&st, "Player").is_none());
        st.players[0].can_next = true;
        assert!(preview_player(&st, "Player").is_some());
    }

    #[test]
    fn preview_reserves_one_row_per_app_and_respects_screen_height() {
        let mut st = example();
        let mut ctx = Ctx { w: 1366.0, h: 768.0, monitor: 1, apps: 1 };
        let what = What::Windows("Player".into());
        let height = size(&st, ctx, &what).1;
        st.cfg.home.media = false;
        assert_eq!(height, size(&st, ctx, &what).1 + TRANSPORT);
        st.cfg.home.media = true;
        ctx.h = 300.0;
        assert_eq!(size(&st, ctx, &what).1, 210.0);
    }

    #[test]
    fn minimized_windows_have_a_preview_thumbnail() {
        use windows::Win32::System::WinRT::*;
        let queue = DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA };
        let _queue = unsafe { CreateDispatcherQueueController(queue) }.unwrap();
        let mut st = State::new(Default::default(), smooth_platform::util::SystemLook { dark: true, apps_dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        for (hwnd, minimized) in [(1, false), (2, true)] {
            st.owner.insert(hwnd, "Notes".into());
            st.wins.push(Win { hwnd, title: "Notes".into(), aumid: String::new(), exe: String::new(), pid: 1, minimized, monitor: 1 });
        }
        let ctx = Ctx { w: 1920.0, h: 1080.0, monitor: 1, apps: 1 };
        let gfx = smooth_compose::Gfx::new().unwrap();
        let thumbs_for = |what: &What| {
            let (w, h) = size(&st, ctx, what);
            let mut shown = vec![];
            gfx.offscreen(w.ceil() as u32, h.ceil() as u32, 1.0, |p| {
                p.inner(rect(0.0, 0.0, w, h), |p| {
                    let mut ui = Ui::new(p, &st, ctx);
                    draw(&mut ui, what);
                    shown = ui.out.thumbs.iter().map(|t| t.0).collect();
                })
            })
            .unwrap();
            shown
        };
        assert_eq!(thumbs_for(&What::Windows("Notes".into())), [1, 2]);
        assert_eq!(thumbs_for(&What::Carried(2)), [2]);
    }

    #[test]
    fn minimized_media_player_keeps_album_cover_preview() {
        use std::sync::Arc;
        use std::time::Instant;
        use windows::Win32::System::WinRT::*;
        let queue = DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA };
        let _queue = unsafe { CreateDispatcherQueueController(queue) }.unwrap();
        let mut st = example();
        st.wins[0].minimized = true;
        st.players[1].app = "Player.Id".into();
        let pixels = Arc::new(smooth_platform::image::Pixels { w: 2, h: 2, bgra: vec![255; 16] });
        st.cover = Some((pixels.clone(), smooth_compose::Bitmap::new(2, 2, pixels.bgra.clone()), None));
        st.track = Some(smooth_platform::media::Track {
            app: "Player.Id".into(),
            title: "Song".into(),
            artist: "Artist".into(),
            cover: Some(pixels),
            playing: true,
            position: 0.0,
            duration: 180.0,
            at: Instant::now(),
            can_next: true,
            can_prev: true,
            can_seek: false,
            sources: 1,
        });
        let ctx = Ctx { w: 1920.0, h: 1080.0, monitor: 1, apps: 1 };
        let what = What::Windows("Player".into());
        let (w, h) = size(&st, ctx, &what);
        let mut shown = vec![];
        let gfx = smooth_compose::Gfx::new().unwrap();
        gfx.offscreen(w.ceil() as u32, h.ceil() as u32, 1.0, |p| {
            p.inner(rect(0.0, 0.0, w, h), |p| {
                let mut ui = Ui::new(p, &st, ctx);
                draw(&mut ui, &what);
                shown = ui.out.thumbs.iter().map(|t| t.0).collect();
            })
        })
        .unwrap();
        assert!(shown.is_empty(), "cover art stays visible instead of a thumbnail overlay");
    }
}
