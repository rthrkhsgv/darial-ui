//! What each piece of glass shows. Views only read the state; clicking returns an `Act`.
pub mod bar;
pub mod clips;
pub mod home;
pub mod menu;
pub mod overview;
pub mod quick;
pub mod settings;
pub mod start;
pub mod switcher;
pub mod update;
pub mod welcome;
pub mod widgets;

use crate::state::*;
use crate::ui::{Ctx, Ui};
use smooth_compose::painter::Shared;

/// Parts of the state. A view is painted again only when one of its parts changed.
pub mod topic {
    pub const CLOCK: u32 = 1;
    pub const MEDIA: u32 = 1 << 1;
    pub const SOUND: u32 = 1 << 2;
    pub const NET: u32 = 1 << 3;
    pub const POWER: u32 = 1 << 4;
    pub const STATS: u32 = 1 << 5;
    pub const APPS: u32 = 1 << 6;
    pub const ICONS: u32 = 1 << 7;
    pub const NOTES: u32 = 1 << 8;
    pub const TRAY: u32 = 1 << 9;
    pub const WEATHER: u32 = 1 << 10;
    pub const AGENDA: u32 = 1 << 11;
    pub const LISTS: u32 = 1 << 12;
    pub const TIMER: u32 = 1 << 13;
    pub const SEARCH: u32 = 1 << 14;
    pub const LIMITS: u32 = 1 << 15;
    pub const GITHUB: u32 = 1 << 16;
    pub const SCREEN: u32 = 1 << 17;
    pub const WALL: u32 = 1 << 18;
    pub const EDIT: u32 = 1 << 19;
    pub const PRIVACY: u32 = 1 << 20;
    pub const PILL: u32 = 1 << 21;
    pub const VIEW: u32 = 1 << 22;
    pub const UPDATE: u32 = 1 << 23;
    pub const PLAYERS: u32 = 1 << 24;
    pub const NEWS: u32 = 1 << 25;
    pub const RATES: u32 = 1 << 26;
    pub const GAMES: u32 = 1 << 27;
    pub const SECONDS: u32 = 1 << 28;
    pub const ALL: u32 = u32::MAX;
}

/// What a surface is called, for those who cannot see it.
pub fn title(st: &State, w: &What) -> String {
    use smooth_core::i18n::tr;
    match w {
        What::Home => tr("Home").into(),
        What::Start => tr("Start").into(),
        What::Code => tr("Login code").into(),
        What::Clips => tr("Clipboard").into(),
        What::Shot => tr("Screenshot").into(),
        What::Update => tr("New version").into(),
        What::Quick(_) => tr("Quick settings").into(),
        What::Weather => tr("Weather").into(),
        What::Windows(id) => st.app_name(id),
        What::Carried(w) => st.wins.iter().find(|x| x.hwnd == *w).map_or(String::new(), |x| x.title.clone()),
        What::Settings(_) => tr("Settings").into(),
        What::Welcome(_) => smooth_core::APP.into(),
        What::Switcher => tr("Switch windows").into(),
        What::Overview => tr("All windows").into(),
        What::Menu(Menu::Uninstall(id)) => menu::question(st, id),
        What::Menu(_) => tr("Menu").into(),
        What::Tip(t) => t.clone(),
        What::Island(i) | What::Widget(i) => settings::island_name(*i).into(),
    }
}

pub fn topics(w: &What) -> u32 {
    use smooth_core::config::Island as I;
    use topic::*;
    match w {
        What::Island(I::Pill) => PILL | MEDIA | TIMER | NOTES | ICONS | AGENDA | CLOCK | SOUND | LISTS,
        What::Island(I::Status) => SECONDS | CLOCK | NET | SOUND | POWER | WEATHER | PRIVACY,
        What::Island(I::Tray) => TRAY | ICONS,
        What::Island(I::ShowDesktop) => 0,
        What::Island(I::Apps) | What::Widget(I::Apps) => APPS | ICONS,
        What::Island(I::Memory | I::Cpu | I::Gpu | I::Disk | I::Network) => STATS,
        What::Widget(I::Memory | I::Cpu | I::Gpu | I::Disk | I::Network) => STATS | ICONS,
        What::Island(I::News) => NEWS,
        What::Island(I::Rates) | What::Widget(I::Rates) => RATES,
        What::Island(I::Matches) => GAMES | ICONS | CLOCK,
        What::Widget(I::Matches) => GAMES | ICONS | CLOCK | VIEW,
        What::Widget(I::News) => NEWS | ICONS | CLOCK | VIEW,
        What::Island(I::Ai) | What::Widget(I::Ai) => LIMITS | CLOCK,
        What::Island(I::Github) | What::Widget(I::Github) => GITHUB,
        What::Island(I::ScreenTime) | What::Widget(I::ScreenTime) => SCREEN | ICONS | VIEW,
        What::Island(I::Wallpaper) | What::Widget(I::Wallpaper) => WALL | ICONS,
        What::Widget(_) => VIEW,
        What::Home => SECONDS | MEDIA | TIMER | NOTES | ICONS | AGENDA | CLOCK | LISTS | EDIT | VIEW | UPDATE,
        What::Start => SEARCH | ICONS | APPS | EDIT | VIEW,
        What::Code => PILL | VIEW,
        What::Clips => LISTS | ICONS | EDIT | VIEW | CLOCK,
        What::Shot => PILL | LISTS | ICONS | VIEW,
        What::Update => UPDATE | VIEW,
        What::Switcher => VIEW | ICONS | EDIT | WALL,
        What::Overview => VIEW | ICONS | EDIT | APPS | WALL,
        What::Quick(_) => SOUND | NET | POWER | TRAY | ICONS | VIEW | EDIT | TIMER,
        What::Weather => WEATHER,
        What::Windows(_) => APPS | ICONS | PLAYERS | MEDIA,
        What::Carried(_) => APPS | ICONS,
        What::Menu(_) => VIEW | ICONS,
        What::Tip(_) => 0,
        What::Settings(_) | What::Welcome(_) => VIEW | EDIT | ICONS | UPDATE,
    }
}

/// What a surface is, in two parts: the panel around the list, and the list in it. The month
/// in Home is in neither: opening it only makes the panel taller, painted in place.
pub struct Key {
    shell: String,
    content: String,
}

/// How much of a surface a change replaces.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// The same list: paint in place.
    InPlace,
    /// The same panel, another list in it: the chrome stays, only the list cross-fades.
    Content,
    /// Another panel: the whole page cross-fades.
    Page,
}

pub fn change(old: &Key, new: &Key) -> Change {
    if old.shell != new.shell {
        Change::Page
    } else if old.content != new.content {
        Change::Content
    } else {
        Change::InPlace
    }
}

pub fn key(st: &State, w: &What) -> Key {
    use smooth_core::config::Island as I;
    let (shell, content) = match w {
        What::Island(I::Pill) => (
            match st.pill() {
                Pill::Media => format!("m{}", st.track.as_ref().map_or("", |t| t.title.as_str())),
                Pill::Shot => format!("s{}", st.shot.map_or(0, |s| s.id)),
                Pill::Toast => st.toast.as_ref().map_or(String::new(), |t| format!("t{}{}", t.note.id, t.note.title)),
                p => format!("{p:?}"),
            },
            String::new(),
        ),
        What::Island(i) => (format!("{i:?}{}", st.flip(*i)), String::new()),
        What::Widget(I::News) => ("news".into(), format!("{:?}", st.news_topic)),
        What::Widget(I::Matches) => ("matches".into(), st.played.to_string()),
        What::Home => ("home".into(), format!("{:?}", st.tab)),
        What::Clips => ("clips".into(), format!("{:?}", st.sort)),
        // The results are chrome, not a list, and the panel changes size: a page change.
        What::Start => (format!("start{}", st.draft(Field::Search).is_empty()), format!("{:?}", st.folder)),
        What::Update => (format!("update{:?}", std::mem::discriminant(&st.update.stage)), String::new()),
        What::Settings(p) => ("settings".into(), format!("{p:?}")),
        w => (format!("{w:?}"), String::new()),
    };
    Key { shell, content }
}

/// How much larger than the rest of the interface a panel is. With the small one the main panel would be hard to read.
fn zoom(st: &State, w: &What) -> f32 {
    match (w, st.cfg.general.size) {
        (What::Home, smooth_core::config::Size::Small) => 1.1,
        _ => 1.0,
    }
}
fn zoomed(ui: &mut Ui, k: f32, draw: fn(&mut Ui)) {
    if k == 1.0 {
        return draw(ui);
    }
    let (st, ctx) = (ui.st, Ctx { w: ui.ctx.w / k, h: ui.ctx.h / k, ..ui.ctx });
    let mut out = crate::ui::Out::default();
    ui.p.zoomed(k, |p| {
        let mut ui = Ui::new(p, st, ctx);
        draw(&mut ui);
        out = ui.out;
    });
    ui.out = out.zoomed(k);
}

/// Size in units of the interface, before scaling.
pub fn size(st: &State, sh: &Shared, ctx: Ctx, w: &What) -> (f32, f32) {
    match w {
        What::Island(i) => bar::size(st, sh, ctx, *i),
        What::Home => {
            let k = zoom(st, w);
            let s = home::size(st, Ctx { w: ctx.w / k, h: ctx.h / k, ..ctx });
            (s.0 * k, s.1 * k)
        }
        What::Start => start::size(st, ctx),
        What::Code => bar::CODE_SIZE,
        What::Clips => clips::size(ctx),
        What::Shot => clips::shot_size(st),
        What::Update => update::size(st, sh, ctx),
        What::Switcher => switcher::size(st, ctx),
        What::Overview => overview::size(st, ctx),
        What::Quick(q) => quick::size(st, ctx, *q),
        What::Widget(_) | What::Weather | What::Windows(_) => widgets::size(st, ctx, w),
        What::Carried(_) => widgets::PREVIEW,
        What::Menu(m) => menu::size(st, sh, ctx, m),
        What::Tip(t) => (sh.measure(t, 12.5, 400, None).0.min(420.0).ceil() + 22.0 + if swatch(t).is_some() { 22.0 } else { 0.0 }, 30.0),
        What::Settings(_) => (settings::W.min(ctx.w - 24.0), settings::H.min(ctx.h - 90.0)),
        What::Welcome(_) => welcome::SIZE,
    }
}

/// Whether one simply takes the place of the other, as colours under a moving pointer do.
pub fn flows(a: &What, b: &What) -> bool {
    matches!((a, b), (What::Tip(a), What::Tip(b)) if swatch(a).is_some() && swatch(b).is_some())
}
/// A tip that names a colour shows it too.
fn swatch(t: &str) -> Option<smooth_core::color::Color> {
    t.starts_with('#').then(|| smooth_core::color::Color::parse(t)).flatten()
}

/// Corner radius of the glass.
pub fn radius(w: &What, h: f32) -> f32 {
    match w {
        What::Island(_) => (h / 2.0).min(24.0),
        What::Menu(_) => 18.0,
        What::Carried(_) => 15.0,
        What::Tip(_) => 11.0,
        What::Overview => 0.0,
        What::Widget(_) | What::Weather | What::Windows(_) => 24.0,
        _ => 28.0,
    }
}

pub fn draw(ui: &mut Ui, w: &What) {
    match w {
        What::Island(i) => bar::draw(ui, *i),
        What::Home => zoomed(ui, zoom(ui.st, w), home::draw),
        What::Start => start::draw(ui),
        What::Code => bar::code(ui),
        What::Clips => clips::draw(ui),
        What::Shot => clips::shot(ui),
        What::Update => update::draw(ui),
        What::Switcher => switcher::draw(ui),
        What::Overview => overview::draw(ui),
        What::Quick(q) => quick::draw(ui, *q),
        What::Widget(_) | What::Weather | What::Windows(_) | What::Carried(_) => widgets::draw(ui, w),
        What::Menu(m) => menu::draw(ui, m),
        What::Tip(t) => {
            let mut a = ui.p.area();
            if let Some(c) = swatch(t) {
                a.cut_left(9.0);
                ui.p.fill(a.cut_left(16.0).center(16.0, 16.0), 5.0, c);
            }
            ui.center(t, a.inset(6.0, 0.0), 12.5, 400, ui.c.text)
        }
        What::Settings(p) => settings::draw(ui, *p),
        What::Welcome(n) => welcome::draw(ui, *n),
    }
}

/// The scrolled part, if `draw` declared one. The area is as wide as the window onto it.
pub fn body(ui: &mut Ui, w: &What) {
    match w {
        What::Home => zoomed(ui, zoom(ui.st, w), home::body),
        What::Start => start::body(ui),
        What::Clips => clips::body(ui),
        What::Quick(q) => quick::body(ui, *q),
        What::Settings(p) => settings::body(ui, *p),
        What::Update => update::body(ui),
        What::Widget(_) | What::Weather | What::Windows(_) => widgets::body(ui, w),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_the_list_changes_under_the_same_chrome() {
        let look = smooth_platform::util::SystemLook { dark: true, apps_dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None };
        let mut st = State::new(Default::default(), look);
        let home = key(&st, &What::Home);
        st.tab = Tab::Todo;
        let todo = key(&st, &What::Home);
        assert_eq!(change(&home, &todo), Change::Content);
        st.month = true;
        assert_eq!(change(&todo, &key(&st, &What::Home)), Change::InPlace);
        assert_eq!(change(&key(&st, &What::Settings(Page::General)), &key(&st, &What::Settings(Page::Look))), Change::Content);
        let clips = key(&st, &What::Clips);
        st.sort = smooth_core::stash::Sort::Pictures;
        assert_eq!(change(&clips, &key(&st, &What::Clips)), Change::Content);
        assert_eq!(change(&key(&st, &What::Quick(Quick::Main)), &key(&st, &What::Quick(Quick::Wifi))), Change::Page);
        assert_eq!(change(&key(&st, &What::Welcome(0)), &key(&st, &What::Welcome(1))), Change::Page);
        assert_eq!(change(&home, &key(&st, &What::Settings(Page::General))), Change::Page);
    }
    /// The main panel is larger when all else is small, and still fits the screen.
    #[test]
    fn the_main_panel_stays_readable() {
        use smooth_core::config::Size;
        let look = smooth_platform::util::SystemLook { dark: true, apps_dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None };
        let mut st = State::new(Default::default(), look);
        for h in [1400.0, 700.0, 500.0] {
            let ctx = Ctx { apps: 5, monitor: 0, w: 1600.0, h };
            st.cfg.general.size = Size::Normal;
            let normal = home::size(&st, ctx);
            assert_eq!(zoom(&st, &What::Home), 1.0);
            st.cfg.general.size = Size::Small;
            let k = zoom(&st, &What::Home);
            let small = home::size(&st, Ctx { h: h / k, ..ctx });
            assert!(small.0 * k > normal.0 && small.1 * k >= normal.1 - 3.0 && small.1 * k <= h - 24.0, "{h}: {normal:?} {small:?}");
            assert!(k * Size::Small.factor() < 1.0);
        }
    }
    /// What can be clicked has to grow with what is painted.
    #[test]
    fn places_grow_with_the_picture() {
        use smooth_core::rect;
        let mut o = crate::ui::Out { body: Some((rect(10.0, 20.0, 100.0, 50.0), 400.0)), caret: Some(rect(4.0, 4.0, 2.0, 10.0)), ..Default::default() };
        o.edits.push((Field::Timer, rect(1.0, 2.0, 3.0, 4.0), 13.0));
        let o = o.zoomed(2.0);
        assert_eq!(o.body, Some((rect(20.0, 40.0, 200.0, 100.0), 800.0)));
        assert_eq!(o.caret, Some(rect(8.0, 8.0, 4.0, 20.0)));
        assert_eq!((o.edits[0].1, o.edits[0].2), (rect(2.0, 4.0, 6.0, 8.0), 26.0));
    }
}
