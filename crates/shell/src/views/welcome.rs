//! The first run: four short questions and nothing else.
use crate::state::*;
use crate::ui::*;
use smooth_core::config::{Edge, Theme};
use smooth_core::i18n::tr;
use smooth_core::{rect, Rect};
use std::rc::Rc;

pub const SIZE: (f32, f32) = (520.0, 400.0);

pub fn draw(ui: &mut Ui, step: u8) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(34.0, 30.0);
    let mut foot = a.cut_bottom(40.0);
    for i in 0..4u8 {
        let on = i == step;
        ui.p.fill(rect(foot.x + i as f32 * 14.0 + if i > step { 14.0 } else { 0.0 }, foot.cy() - 3.5, if on { 21.0 } else { 7.0 }, 7.0), 3.5, if on { c.accent } else { c.track });
    }
    let next = foot.cut_right(140.0);
    match step {
        0 => {
            mark(ui, rect(a.x, a.y, 44.0, 44.0));
            // In a language one does not read the rest is of no use, so this comes first.
            let name = smooth_core::i18n::find(&st.cfg.general.language).map_or(tr("Auto"), |l| l.name());
            let w = ui.p.measure(name, 13.0, 600) + 56.0;
            let r = rect(a.right() - w, a.y + 5.0, w, 34.0);
            ui.p.icon(g::DOWN, rect(r.right() - 30.0, r.y, 20.0, r.h), 12.0, c.dim);
            ui.button(r, None, name, Kind::Normal, Act::Open(What::Menu(Menu::Language))).detail = tr("Language").into();
            a.cut_top(62.0);
            ui.text(&tr("This is {}").replace("{}", smooth_core::APP), a.cut_top(36.0), 26.0, 600, c.text);
            a.cut_top(6.0);
            let h = ui.para(tr("A floating bar instead of the taskbar, and one pill in the middle that turns into whatever you need: music, search, notes, a timer."), a, 14.0, c.dim);
            a.cut_top(h + 20.0);
            for (gl, t) in [
                (g::KEYBOARD, tr("The Windows key opens Start and search")),
                (g::SHIELD, tr("No account, no tracking, everything stays on this PC")),
                (g::RESTART, tr("Quit at any time and your taskbar comes back")),
            ] {
                let mut r = a.cut_top(30.0);
                ui.p.icon(gl, r.cut_left(20.0), 15.0, c.accent);
                r.cut_left(12.0);
                ui.text(t, r, 13.5, 400, c.text);
            }
            ui.button(next, None, tr("Continue"), Kind::Primary, Act::Open(What::Welcome(1)));
        }
        1 => {
            head(ui, &mut a, tr("How should it look?"), tr("You can change all of this later in settings."));
            ui.text(tr("Theme"), a.cut_top(26.0), 12.5, 600, c.dim);
            let t = st.cfg.look.theme;
            let set = |t: Theme| Act::Set(Rc::new(move |c| c.look.theme = t));
            ui.segments(
                a.cut_top(42.0),
                &[(tr("Dark").into(), t == Theme::Dark, set(Theme::Dark)), (tr("Light").into(), t == Theme::Light, set(Theme::Light)), (tr("Like Windows").into(), t == Theme::Auto, set(Theme::Auto))],
            );
            a.cut_top(14.0);
            ui.text(tr("Place on the screen"), a.cut_top(26.0), 12.5, 600, c.dim);
            let e = st.cfg.bar.edge;
            let set = |e: Edge| Act::Set(Rc::new(move |c| c.bar.edge = e));
            ui.segments(a.cut_top(42.0), &[(tr("Bottom").into(), e == Edge::Bottom, set(Edge::Bottom)), (tr("Top").into(), e == Edge::Top, set(Edge::Top))]);
            ui.button(foot.cut_right(110.0).inset(6.0, 0.0), None, tr("Back"), Kind::Quiet, Act::Open(What::Welcome(0)));
            ui.button(next, None, tr("Continue"), Kind::Primary, Act::Open(What::Welcome(2)));
        }
        2 => {
            head(ui, &mut a, tr("What should lie on the desktop?"), tr("They can be moved, and removed with a right click."));
            let d = &st.cfg.desktop;
            type Row<'a> = (&'a str, bool, fn(&mut smooth_core::config::Config));
            let rows: [Row; 5] = [
                (tr("Clock"), d.clock, |c| c.desktop.clock ^= true),
                (tr("Calendar and reminders"), d.calendar, |c| c.desktop.calendar ^= true),
                (tr("Planet with the time and weather of cities"), d.world, |c| c.desktop.world ^= true),
                (tr("Notes"), d.notes, |c| c.desktop.notes ^= true),
                (tr("Glass tiles instead of icons"), d.tiles, |c| c.desktop.tiles ^= true),
            ];
            for (t, on, f) in rows {
                let r = a.cut_top(44.0).inset(0.0, 3.0);
                ui.card(r);
                let q = r.inset(16.0, 0.0);
                ui.text(t, rect(q.x, q.y, q.w - 60.0, q.h), 13.5, 600, c.text);
                ui.toggle(r, 16.0, 16.0, on, t, Act::Set(Rc::new(f)));
            }
            ui.button(foot.cut_right(110.0).inset(6.0, 0.0), None, tr("Back"), Kind::Quiet, Act::Open(What::Welcome(1)));
            ui.button(next, None, tr("Continue"), Kind::Primary, Act::Open(What::Welcome(3)));
        }
        _ => {
            head(ui, &mut a, tr("How deep should it go?"), tr("Everything here can be undone with one click."));
            let g = &st.cfg.general;
            type Row<'a> = (&'a str, &'a str, bool, Act);
            let rows: [Row; 3] = [
                (tr("Replace the taskbar"), tr("The Windows taskbar hides while this runs"), g.replace_taskbar, Act::Set(Rc::new(|c| c.general.replace_taskbar ^= true))),
                (tr("Windows key and Alt+Tab"), tr("Open Start and the window switcher from here"), g.win_key && g.alt_tab, {
                    let on = !(g.win_key && g.alt_tab);
                    Act::Set(Rc::new(move |c| (c.general.win_key, c.general.alt_tab) = (on, on)))
                }),
                (tr("Start with Windows"), tr("Be there right after signing in"), st.autostart, Act::Autostart(!st.autostart)),
            ];
            for (t, s, on, act) in rows {
                let r = a.cut_top(60.0).inset(0.0, 4.0);
                ui.card(r);
                let pad = 16.0;
                let q = r.inset(pad, 0.0);
                ui.text(t, rect(q.x, q.y + 7.0, q.w - 60.0, 20.0), 13.5, 600, c.text);
                ui.text(s, rect(q.x, q.y + 27.0, q.w - 60.0, 18.0), 12.0, 400, c.dim);
                ui.toggle(r, pad, 16.0, on, t, act);
            }
            ui.button(foot.cut_right(110.0).inset(6.0, 0.0), None, tr("Back"), Kind::Quiet, Act::Open(What::Welcome(2)));
            ui.button(next, None, tr("Start"), Kind::Primary, Act::Close);
        }
    }
}
fn head(ui: &mut Ui, a: &mut Rect, title: &str, sub: &str) {
    ui.text(title, a.cut_top(36.0), 24.0, 600, ui.c.text);
    ui.text(sub, a.cut_top(24.0), 13.5, 400, ui.c.dim);
    a.cut_top(18.0);
}
/// The mark of the app: a line of mountains over mountains. `art/icon.py` draws the icon with the same points.
pub fn mark(ui: &Ui, r: Rect) {
    let c = ui.c;
    let k = r.w / 256.0;
    let at = |p: &[(f32, f32)]| p.iter().map(|(x, y)| (r.x + x * k, r.y + (y + 2.0) * k)).collect::<Vec<_>>();
    // Opaque: the edge and the inside of a shape overlap.
    let pale = c.accent.mix(if c.dark { c.text } else { c.solid }, 0.55);
    ui.p.lines(&at(&[(92.0, 118.0), (134.0, 180.0), (156.0, 150.0), (204.0, 206.0), (40.0, 206.0)]), true, 20.0 * k, pale);
    ui.p.lines(&at(&[(16.0, 168.0), (92.0, 48.0), (138.0, 118.0), (166.0, 78.0), (240.0, 176.0)]), false, 24.0 * k, c.accent);
}
