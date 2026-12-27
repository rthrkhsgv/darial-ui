//! Win+Tab: the windows leave their places and lie side by side on the desktop. A click goes to one,
//! the cross closes it, typing finds it. Minimised ones come back for as long as this is open. Above
//! them are the virtual desktops.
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

    let list: Vec<&Win> = listed(st).into_iter().filter(|w| st.places.contains_key(&w.hwnd)).collect();
    let bare = st.finds_desktop();
    if list.is_empty() && !bare {
        ui.p.icon(g::WINDOW, rect(a.x, a.cy() - 40.0, a.w, 30.0), 26.0, WHITE.alpha(0.55));
        return ui.center(tr("Nothing matches"), rect(a.x, a.cy(), a.w, 24.0), 14.0, 600, WHITE.alpha(0.8));
    }
    let mut places: Vec<Rect> = list.iter().map(|w| st.places[&w.hwnd]).collect();
    if bare {
        // After all the windows, and small, so that they keep their size.
        let (w, h) = (ui.ctx.w, ui.ctx.h);
        places.push(rect(w * 2.0, h * 2.0, w * 0.4, h * 0.4));
    }
    let spread = expose(&places, ui.ctx.h, a, NAME, GAP, BIGGEST);
    for (w, r) in list.iter().zip(&spread) {
        window(ui, w, *r);
    }
    if let Some(r) = spread.get(list.len()) {
        desktop(ui, *r);
    }
    // The one on top on the desktop lies on top on the way as well, so it comes last. A minimised one
    // is only asked for its picture when we have none ourselves.
    let live = |w: &Win| !w.minimized || !st.snaps.contains_key(&w.hwnd);
    ui.out.thumbs.extend(list.iter().zip(&spread).rev().filter(|(w, _)| live(w)).map(|(w, r)| (w.hwnd, *r)));
}

/// A card like that of a window; behind it all of them step aside.
fn desktop(ui: &mut Ui, r: Rect) {
    super::switcher::desktop(ui, r, 9.0);
    ui.p.stroke(r, 9.0, 1.0, WHITE.alpha(0.35));
    let on = ui.st.bare();
    ui.spot(r.inset(-7.0, -7.0), tr("Desktop"), 15.0, Act::Window(DESKTOP)).role = Role::Radio(on);
    let words = ui.p.measure(tr("Desktop"), 12.5, 600).min(r.w.max(150.0) - 28.0).ceil() + 2.0;
    let mut n = rect(r.cx() - (words + 28.0) / 2.0, r.bottom() + 9.0, words + 28.0, 24.0);
    ui.p.icon(g::SCREEN, n.cut_left(20.0), 15.0, WHITE.alpha(0.92));
    n.cut_left(8.0);
    ui.text(tr("Desktop"), n, 12.5, 600, WHITE.alpha(0.92));
}

fn window(ui: &mut Ui, w: &Win, r: Rect) {
    let st = ui.st;
    let id = st.owner.get(&w.hwnd).cloned().unwrap_or_default();
    // The picture lies above everything of ours, so what lights up shows around it.
    match st.snaps.get(&w.hwnd).filter(|_| w.minimized) {
        Some(b) => ui.p.image(b, r, 9.0, 0.9),
        None => {
            ui.p.fill(r, 9.0, Color::BLACK.alpha(0.35));
            if w.minimized {
                // Until there is anything better to show.
                ui.p.fill(r, 9.0, WHITE.alpha(0.10));
                let side = (r.h * 0.3).clamp(24.0, 72.0);
                ui.picture(&IconRef::App(id.clone()), r.center(side, side));
            }
        }
    }
    let s = ui.spot(r.inset(-7.0, -7.0), &w.title, 15.0, Act::Window(w.hwnd));
    s.role = Role::Radio(w.hwnd == st.active);
    s.detail = if w.minimized { format!("{}, {}", st.app_name(&id), tr("Minimised")) } else { st.app_name(&id) };
    // Fainter while it is away.
    let ink = if w.minimized { 0.6 } else { 0.92 };
    // Its name, as wide as it needs, in the middle under it.
    let most = r.w.max(150.0);
    let words = ui.p.measure(&w.title, 12.5, 600).min((most - 60.0).max(40.0)).ceil() + 2.0;
    let mut n = rect(r.cx() - (words + 56.0) / 2.0, r.bottom() + 9.0, words + 56.0, 24.0);
    ui.picture(&IconRef::App(id), n.cut_left(20.0).center(19.0, 19.0));
    n.cut_left(8.0);
    let x = n.cut_right(24.0).center(24.0, 24.0);
    ui.text(&w.title, n, 12.5, 600, WHITE.alpha(ink));
    ui.p.icon(g::CLOSE, x, 10.5, WHITE.alpha(0.6));
    ui.spot(x, &format!("{} {}", tr("Close"), w.title), 12.0, Act::CloseWindow(w.hwnd));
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

#[cfg(test)]
mod tests {
    use super::*;
    /// The card of the desktop goes after all the windows, and does not make them small.
    #[test]
    fn the_desktop_comes_last() {
        let (w, h) = (1920.0, 1080.0);
        let area = rect(41.0, 80.0, w - 82.0, h - 180.0);
        for n in 1..14 {
            let wins: Vec<Rect> = (0..n).map(|i| rect(i as f32 * 90.0, (i % 4) as f32 * 120.0, 1200.0, 800.0)).collect();
            let alone = expose(&wins, h, area, NAME, GAP, BIGGEST);
            let all: Vec<Rect> = wins.into_iter().chain([rect(w * 2.0, h * 2.0, w * 0.4, h * 0.4)]).collect();
            let v = expose(&all, h, area, NAME, GAP, BIGGEST);
            let d = v[n];
            assert!(v[..n].iter().all(|r| r.cy() < d.cy() + 1.0 && (r.right() <= d.x || r.bottom() <= d.y)), "{n}");
            assert!(d.x >= area.x - 1.0 && d.right() <= area.right() + 1.0 && d.bottom() <= area.bottom() + 1.0, "{n}");
            assert!(d.w > 100.0 && v[0].w > alone[0].w * 0.6, "{n}: {} {}", v[0].w, alone[0].w);
        }
    }
}
