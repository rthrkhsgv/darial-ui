//! Win+Tab: the windows leave their places and lie side by side on the desktop. A click goes to one,
//! the cross closes it, typing finds it. Above them the virtual desktops, below what is minimised.
use crate::layout::STRIP;
use crate::state::*;
use crate::ui::*;
use smooth_core::color::Color;
use smooth_core::config::Edge;
use smooth_core::i18n::tr;
use smooth_core::layout::expose;
use smooth_core::{rect, Rect};
use smooth_platform::wins::Win;

const NAME: f32 = 34.0;
const GAP: f32 = 30.0;
/// Bigger than this it would look as if nothing had happened.
const BIGGEST: f32 = 0.82;
const WHITE: Color = Color::WHITE;

/// One unit more on every side than the screen.
pub fn size(_: &State, ctx: Ctx) -> (f32, f32) {
    (ctx.w + 2.0, ctx.h + 2.0)
}

/// What fits the search, the last used first.
pub fn listed(st: &State) -> Vec<&Win> {
    let q = st.draft(Field::Filter).trim();
    let app = |w: &Win| st.owner.get(&w.hwnd).map_or(String::new(), |o| st.app_name(o));
    let fits = |w: &Win| q.is_empty() || smooth_core::search::score(q, &app(w)).max(smooth_core::search::score(q, &w.title)).is_some();
    st.wins.iter().filter(|w| fits(w)).collect()
}

pub fn draw(ui: &mut Ui) {
    let st = ui.st;
    let all = ui.p.area();
    ui.p.fill(all, 0.0, Color::BLACK);
    if let Some(b) = st.backs.get(&ui.ctx.monitor) {
        ui.p.image(b, all, 0.0, 1.0);
    }
    ui.p.fill(all, 0.0, Color::BLACK.alpha(0.42));

    let mut a = all.inset(41.0, 1.0);
    if st.cfg.bar.edge == Edge::Top {
        a.cut_top(STRIP);
        a.cut_bottom(22.0);
    } else {
        a.cut_bottom(STRIP + 10.0);
    }
    a.cut_top(16.0);
    let top = a.cut_top(36.0);
    a.cut_top(22.0);
    desks(ui, top);
    if st.field == Some(Field::Filter) || !st.draft(Field::Filter).is_empty() {
        let mut t = top;
        ui.field(t.cut_right(280.0f32.min(top.w * 0.4)), Field::Filter, tr("Find a window"), Some(g::SEARCH), 13.5);
    }

    let (away, open): (Vec<&Win>, Vec<&Win>) = listed(st).into_iter().partition(|w| w.minimized || !st.places.contains_key(&w.hwnd));
    if away.is_empty() && open.is_empty() {
        ui.p.icon(g::WINDOW, rect(a.x, a.cy() - 40.0, a.w, 30.0), 26.0, WHITE.alpha(0.55));
        return ui.center(if st.draft(Field::Filter).is_empty() { tr("No windows") } else { tr("Nothing matches") }, rect(a.x, a.cy(), a.w, 24.0), 14.0, 600, WHITE.alpha(0.8));
    }
    if !away.is_empty() {
        let (w, h) = if open.is_empty() { (250.0, 160.0) } else { (164.0, 92.0) };
        let place = if open.is_empty() { a } else { a.cut_bottom(h) };
        if !open.is_empty() {
            a.cut_bottom(18.0);
        }
        tiles(ui, &away, place, w, h);
    }
    let places: Vec<Rect> = open.iter().map(|w| st.places[&w.hwnd]).collect();
    let spread = expose(&places, ui.ctx.h, a, NAME, GAP, BIGGEST);
    for (w, r) in open.iter().zip(&spread) {
        window(ui, w, *r);
    }
    // The one on top on the desktop lies on top on the way as well, so it comes last.
    ui.out.thumbs.extend(open.iter().zip(&spread).rev().map(|(w, r)| (w.hwnd, *r)));
}

fn window(ui: &mut Ui, w: &Win, r: Rect) {
    let st = ui.st;
    let id = st.owner.get(&w.hwnd).cloned().unwrap_or_default();
    // The picture lies above everything of ours, so what lights up shows around it.
    ui.p.fill(r, 9.0, Color::BLACK.alpha(0.35));
    let s = ui.spot(r.inset(-7.0, -7.0), &w.title, 15.0, Act::Window(w.hwnd));
    s.role = Role::Radio(w.hwnd == st.active);
    s.detail = st.app_name(&id);
    // Its name, as wide as it needs, in the middle under it.
    let most = r.w.max(150.0);
    let words = ui.p.measure(&w.title, 12.5, 600).min((most - 60.0).max(40.0)).ceil() + 2.0;
    let mut n = rect(r.cx() - (words + 56.0) / 2.0, r.bottom() + 9.0, words + 56.0, 24.0);
    ui.picture(&IconRef::App(id), n.cut_left(20.0).center(19.0, 19.0));
    n.cut_left(8.0);
    let x = n.cut_right(24.0).center(24.0, 24.0);
    ui.text(&w.title, n, 12.5, 600, WHITE.alpha(0.92));
    ui.p.icon(g::CLOSE, x, 10.5, WHITE.alpha(0.6));
    ui.spot(x, &format!("{} {}", tr("Close"), w.title), 12.0, Act::CloseWindow(w.hwnd));
}

/// Minimised windows have no picture to show.
fn tiles(ui: &mut Ui, list: &[&Win], a: Rect, w: f32, h: f32) {
    const GAP: f32 = 14.0;
    let st = ui.st;
    let cols = (((a.w + GAP) / (w + GAP)) as usize).clamp(1, list.len());
    let rows = (((a.h + GAP) / (h + GAP)) as usize).clamp(1, list.len().div_ceil(cols));
    // Rather narrower than left out.
    let cols = if list.len() > cols * rows { list.len().div_ceil(rows) } else { cols };
    let w = w.min((a.w + GAP) / cols as f32 - GAP);
    let top = a.cy() - (rows as f32 * (h + GAP) - GAP) / 2.0;
    for (n, row) in list.chunks(cols).enumerate() {
        let left = a.cx() - (row.len() as f32 * (w + GAP) - GAP) / 2.0;
        for (i, win) in row.iter().enumerate() {
            let r = rect(left + i as f32 * (w + GAP), top + n as f32 * (h + GAP), w, h);
            ui.p.fill(r, 16.0, WHITE.alpha(0.10));
            let id = st.owner.get(&win.hwnd).cloned().unwrap_or_default();
            ui.spot(r, &win.title, 16.0, Act::Window(win.hwnd)).detail = tr("Minimised").into();
            let side = (h * 0.40).min(w * 0.7);
            let y = r.y + (h - side - 26.0) / 2.0;
            ui.picture(&IconRef::App(id), rect(r.cx() - side / 2.0, y, side, side));
            if w > 60.0 {
                ui.center(&win.title, rect(r.x + 10.0, y + side + 8.0, r.w - 20.0, 18.0), 12.0, 400, WHITE.alpha(0.88));
            }
        }
    }
}

fn desks(ui: &mut Ui, a: Rect) {
    let d = &ui.st.desks;
    let name = |i: usize| if d.names[i].is_empty() { format!("{} {}", tr("Desktop"), i + 1) } else { d.names[i].clone() };
    let names: Vec<(String, f32)> = (0..d.names.len()).map(name).map(|n| (n.clone(), ui.p.measure(&n, 13.0, 600).min(180.0).ceil() + 30.0)).collect();
    let wide: f32 = names.iter().map(|n| n.1 + 6.0).sum::<f32>() + 34.0;
    let mut x = (a.cx() - wide / 2.0).max(a.x);
    for (i, (n, w)) in names.iter().enumerate() {
        if x + w + 40.0 > a.right() {
            break;
        }
        let (r, on) = (rect(x, a.y + 2.0, *w, 32.0), i == d.current);
        if on {
            ui.p.fill(r, 16.0, WHITE.alpha(0.20));
        }
        ui.center(n, r.inset(10.0, 0.0), 13.0, if on { 600 } else { 400 }, WHITE.alpha(if on { 1.0 } else { 0.75 }));
        ui.spot(r, n, 16.0, if on { Act::Close } else { Act::Desk(i) }).role = Role::Radio(on);
        x += w + 6.0;
    }
    let r = rect(x, a.y + 2.0, 32.0, 32.0);
    ui.p.icon(g::ADD, r, 13.0, WHITE.alpha(0.8));
    ui.spot(r, tr("New desktop"), 16.0, Act::NewDesk);
}
