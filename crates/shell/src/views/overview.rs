//! Win+Tab: every window at once. A click goes there, the cross closes it, typing finds it.
use crate::state::*;
use crate::ui::*;
use smooth_core::config::Edge;
use smooth_core::i18n::tr;
use smooth_core::layout::gather;
use smooth_core::rect;
use smooth_platform::wins::Win;

const PAD: f32 = 24.0;
const NAME: f32 = 34.0;
const GAP: f32 = 14.0;
/// The shelf with minimised windows.
const SHELF: f32 = 40.0;

pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    // In the middle, and clear of the bar on its side.
    let off = if st.cfg.bar.edge == Edge::Top { 150.0 } else { 104.0 };
    ((ctx.w - 48.0).max(300.0), (ctx.h - off).max(260.0))
}

/// What fits the search. Windows of one app are next to each other, the last used app first.
pub fn listed(st: &State) -> Vec<&Win> {
    let q = st.draft(Field::Filter).trim();
    let owner = |w: &Win| st.owner.get(&w.hwnd).map_or("", |o| o.as_str());
    let fits = |w: &Win| q.is_empty() || smooth_core::search::score(q, &st.app_name(owner(w))).max(smooth_core::search::score(q, &w.title)).is_some();
    let mut v: Vec<&Win> = st.wins.iter().filter(|w| fits(w)).collect();
    let place: Vec<&str> = v.iter().map(|w| owner(w)).collect();
    v.sort_by_cached_key(|w| place.iter().position(|o| *o == owner(w)));
    v
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(PAD, 18.0);
    let mut top = a.cut_top(36.0);
    a.cut_top(12.0);
    ui.icon_button(top.cut_right(34.0).center(32.0, 32.0), g::CLOSE, tr("Close"), Act::Close);
    top.cut_right(10.0);
    let search = top.cut_right(280.0f32.min(top.w * 0.5));
    ui.field(search, Field::Filter, tr("Find a window"), Some(g::SEARCH), 13.5);
    ui.text(tr("All windows"), top, 17.0, 600, c.text);

    let (away, open): (Vec<&Win>, Vec<&Win>) = listed(st).into_iter().partition(|w| w.minimized);
    if away.is_empty() && open.is_empty() {
        return ui.empty(a, g::WINDOW, tr("No windows"), if st.draft(Field::Filter).is_empty() { "" } else { tr("Nothing matches") });
    }
    if !away.is_empty() {
        let row = a.cut_bottom(SHELF);
        a.cut_bottom(14.0);
        shelf(ui, &away, row);
    }
    let shapes: Vec<f32> = open.iter().map(|w| st.shapes.get(&w.hwnd).copied().unwrap_or(1.6).clamp(0.55, 2.6)).collect();
    for (w, r) in open.iter().zip(gather(&shapes, a, NAME, GAP, a.h * 0.7)) {
        let id = st.owner.get(&w.hwnd).cloned().unwrap_or_default();
        let on = w.hwnd == st.active;
        let card = r.inset(-5.0, 0.0);
        if on {
            ui.p.fill(card, 16.0, c.accent.alpha(0.18));
        }
        let s = ui.spot(card, &w.title, 16.0, Act::Window(w.hwnd));
        s.role = Role::Radio(on);
        s.detail = st.app_name(&id);
        let mut head = rect(r.x + 5.0, r.y + 3.0, r.w - 7.0, NAME - 6.0);
        ui.icon_button(head.cut_right(26.0).center(26.0, 26.0), g::CLOSE, &format!("{} {}", tr("Close"), w.title), Act::CloseWindow(w.hwnd));
        ui.picture(&IconRef::App(id), head.cut_left(20.0).center(18.0, 18.0));
        head.cut_left(7.0);
        ui.text(&w.title, head, 12.5, if on { 600 } else { 400 }, c.text);
        let shot = rect(r.x, r.y + NAME, r.w, r.h - NAME - 6.0);
        ui.p.fill(shot, 11.0, c.card);
        ui.out.thumbs.push((w.hwnd, shot));
    }
}

/// Minimised windows have no picture, so they wait in a row of their own.
fn shelf(ui: &mut Ui, list: &[&Win], mut row: smooth_core::Rect) {
    let (st, c) = (ui.st, ui.c);
    let label = tr("Minimised");
    let w = ui.p.measure(label, 12.5, 600) + 16.0;
    if row.w > w * 3.0 {
        ui.text(label, row.cut_left(w), 12.5, 600, c.dim);
    }
    let each = ((row.w + 8.0) / list.len() as f32 - 8.0).clamp(36.0, 220.0);
    for w in list {
        if row.w < each {
            break;
        }
        let r = row.cut_left(each);
        row.cut_left(8.0);
        ui.p.fill(r, 13.0, c.card);
        let id = st.owner.get(&w.hwnd).cloned().unwrap_or_default();
        ui.spot(r, &w.title, 13.0, Act::Window(w.hwnd)).detail = tr("Minimised").into();
        let mut q = r.inset(9.0, 0.0);
        ui.picture(&IconRef::App(id), q.cut_left(18.0).center(18.0, 18.0));
        q.cut_left(8.0);
        if q.w > 30.0 {
            ui.text(&w.title, q, 12.5, 400, c.text);
        }
    }
}
