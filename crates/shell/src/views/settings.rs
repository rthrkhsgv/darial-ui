//! Settings. Each page is a list of rows; every change applies at once.
use super::bar::{limit, utc};
use super::welcome::mark;
use crate::state::*;
use crate::ui::*;
use smooth_core::config::*;
use smooth_core::date::minutes;
use smooth_core::forecast::{Origin, Source};
use smooth_core::i18n::{plural, tr};
use smooth_core::release::Version;
use smooth_core::usage::seats;
use smooth_core::{rect, Rect};
use std::rc::Rc;

pub const W: f32 = 900.0;
pub const H: f32 = 640.0;
/// The slab on the left with the pages, and what is left free around it.
const NAV: f32 = 220.0;
const EDGE: f32 = 10.0;
const NAV_RADIUS: f32 = 20.0;
/// A row lights up a little inside of its card.
const SIDE: f32 = 6.0;
const ROW_PAD: f32 = 12.0;
const ROW_RADIUS: f32 = 12.0;
const CARD_RADIUS: f32 = 18.0;
/// The pages that open a new group in the list.
const APART: [Page; 3] = [Page::Bar, Page::Alerts, Page::Privacy];

fn page(p: Page) -> (char, &'static str) {
    match p {
        Page::General => (g::SETTINGS, tr("General")),
        Page::Look => (g::BRUSH, tr("Appearance")),
        Page::Bar => (g::APPS, tr("Bar")),
        Page::Desktop => (g::WINDOW, tr("Desktop")),
        Page::Home => (g::HOME, tr("Home panel")),
        Page::Search => (g::SEARCH, tr("Start and search")),
        Page::Alerts => (g::BELL, tr("Notifications")),
        Page::Keys => (g::KEYBOARD, tr("Shortcuts")),
        Page::Mouse => (g::MOUSE, tr("Mouse")),
        Page::Ai => (g::BOLT, tr("AI limits")),
        Page::Feeds => (g::GLOBE, tr("Weather and accounts")),
        Page::Privacy => (g::SHIELD, tr("Privacy")),
        Page::About => (g::INFO, tr("About")),
    }
}

pub fn draw(ui: &mut Ui, p: Page) {
    let c = ui.c;
    let mut a = ui.p.area();
    // The window can be taken anywhere between the controls. This says so.
    ui.p.fill(rect(a.cx() - 18.0, 6.0, 36.0, 4.0), 2.0, c.text.alpha(0.2));
    let slab = a.cut_left(EDGE + NAV).inset(0.0, EDGE);
    let slab = rect(slab.x + EDGE, slab.y, NAV, slab.h);
    card(ui, slab, NAV_RADIUS);
    gorge(ui, slab);
    let mut nav = slab.inset(8.0, 10.0);
    let mut top = nav.cut_top(44.0);
    top.cut_left(9.0);
    mark(ui, top.cut_left(28.0).center(28.0, 28.0));
    top.cut_left(10.0);
    ui.text(smooth_core::APP, top, 16.0, 600, c.text);
    nav.cut_top(6.0);
    for x in Page::ALL {
        if APART.contains(&x) {
            nav.cut_top(10.0);
        }
        let r = nav.cut_top(34.0).inset(0.0, 1.0);
        let on = x == p;
        let (gl, name) = page(x);
        if on {
            (ui.out.ring, ui.out.pill) = (Some((r, 12.0)), true);
        }
        ui.spot(r, name, 12.0, Act::Open(What::Settings(x))).role = Role::Radio(on);
        let mut q = r.inset(11.0, 0.0);
        ui.p.icon(gl, q.cut_left(18.0), 15.0, if on { c.accent } else { c.dim });
        q.cut_left(11.0);
        ui.text(name, q, 13.0, if on { 600 } else { 400 }, c.text);
        if x == Page::About && ui.st.update.newer().is_some() {
            ui.p.circle(r.right() - 14.0, r.cy(), 3.5, c.accent);
        }
    }
    let mut a = a.inset(20.0, 0.0);
    a.cut_top(18.0);
    let mut head = a.cut_top(44.0);
    ui.icon_button(head.cut_right(34.0).center(32.0, 32.0), g::CLOSE, tr("Close"), Act::Close);
    let (gl, name) = page(p);
    let tile = head.cut_left(38.0).center(38.0, 38.0);
    ui.p.fill(tile, 12.0, c.accent.alpha(0.2));
    ui.p.icon(gl, tile, 18.0, c.accent);
    head.cut_left(12.0);
    ui.text(name, head, 22.0, 600, c.text);
    a.cut_top(10.0);
    a.cut_bottom(EDGE);
    let (h, _) = plan(ui, a.w, p);
    ui.out.body = Some((a, h));
}

pub fn body(ui: &mut Ui, p: Page) {
    let a = ui.p.area();
    let (_, cards) = plan(ui, a.w, p);
    for r in cards {
        card(ui, r.offset(a.x, a.y), CARD_RADIUS);
    }
    rows(&mut List { ui, a, dry: false, open: None, first: true, cards: vec![] }, p);
}

/// Lay the page out without painting: how tall it is, and the cards that hold the rows of each section.
fn plan(ui: &mut Ui, w: f32, p: Page) -> (f32, Vec<Rect>) {
    let mut l = List { ui, a: rect(0.0, 0.0, w, 1e5), dry: true, open: None, first: true, cards: vec![] };
    rows(&mut l, p);
    l.close();
    (1e5 - l.a.h, l.cards)
}

fn card(ui: &Ui, r: Rect, radius: f32) {
    ui.p.fill(r, radius, ui.c.card);
    if !ui.c.dark {
        // White on white needs an edge.
        ui.p.stroke(r, radius, 1.0, ui.c.line);
    }
}

/// The gorge the program is named after, along the foot of the slab.
fn gorge(ui: &Ui, r: Rect) {
    use std::f32::consts::FRAC_PI_2;
    let c = ui.c;
    // Both corners of the slab, from the right one to the left.
    let q = NAV_RADIUS;
    let corner = |x: f32, from: f32| (0..=8).map(move |i| from + FRAC_PI_2 * i as f32 / 8.0).map(move |t| (x + q * t.cos(), r.bottom() - q + q * t.sin()));
    let foot: Vec<_> = corner(r.right() - q, 0.0).chain(corner(r.x + q, FRAC_PI_2)).collect();
    let far = [(0.0, 50.0), (0.13, 72.0), (0.21, 60.0), (0.36, 96.0), (0.43, 80.0), (0.50, 86.0), (0.64, 50.0), (0.78, 78.0), (0.88, 64.0), (1.0, 86.0)];
    let near = [(0.0, 64.0), (0.10, 50.0), (0.19, 56.0), (0.34, 26.0), (0.46, 14.0), (0.55, 20.0), (0.67, 42.0), (0.76, 34.0), (0.90, 58.0), (1.0, 48.0)];
    for (line, a) in [(far, 0.10), (near, 0.16)] {
        let all: Vec<_> = line.iter().map(|(x, y)| (r.x + r.w * x, r.bottom() - y * 0.88)).chain(foot.iter().copied()).collect();
        // Hardly any outline: it would show where it lies over the inside.
        ui.p.lines(&all, true, 0.01, c.accent.alpha(a));
    }
}

struct List<'u, 'a, 'p> {
    ui: &'u mut Ui<'a, 'p>,
    a: Rect,
    dry: bool,
    /// Where the card of the section begins, and whether nothing is in it yet.
    open: Option<f32>,
    first: bool,
    cards: Vec<Rect>,
}

type Pick<'x> = (&'x str, bool, Change);

impl List<'_, '_, '_> {
    fn section(&mut self, s: &str) {
        self.close();
        if !self.cards.is_empty() {
            self.a.cut_top(12.0);
        }
        (self.open, self.first) = (Some(self.a.y), true);
        self.a.cut_top(4.0);
        let r = self.a.cut_top(36.0);
        if !self.dry {
            self.ui.text(s, r.inset(SIDE + ROW_PAD, 0.0), 13.5, 600, self.ui.c.accent.mix(self.ui.c.text, 0.35));
        }
    }
    /// The section is complete, and so is its card.
    fn close(&mut self) {
        if let Some(y) = self.open.take() {
            self.a.cut_top(SIDE);
            self.cards.push(rect(self.a.x, y, self.a.w, self.a.y - y));
        }
    }
    /// The width between the edges of the text.
    fn room(&self) -> f32 {
        self.a.w - 2.0 * (SIDE + ROW_PAD)
    }
    /// Inline controls use the padded content area. A switch uses the entire card.
    fn row(&mut self, title: &str, sub: &str, ctl: f32) -> Option<Rect> {
        self.card(title, sub, ctl).map(|r| r.inset(ROW_PAD, 0.0))
    }
    fn card(&mut self, title: &str, sub: &str, ctl: f32) -> Option<Rect> {
        let r = self.a.cut_top(if sub.is_empty() { 46.0 } else { 58.0 }).inset(SIDE, 1.0);
        let first = std::mem::replace(&mut self.first, false);
        if self.dry {
            return None;
        }
        let c = self.ui.c;
        if !first {
            // On whole pixels, or some lines would look thicker than others.
            let k = self.ui.p.scale;
            self.ui.p.fill(rect(r.x + ROW_PAD, ((r.y - 1.0) * k).round() / k, r.w - 2.0 * ROW_PAD, k.round().max(1.0) / k), 0.0, c.line);
        }
        let q = r.inset(ROW_PAD, 0.0);
        let w = q.w - ctl - 14.0;
        if sub.is_empty() {
            self.ui.text(title, rect(q.x, q.y, w, q.h), 13.5, 400, c.text);
        } else {
            self.ui.text(title, rect(q.x, q.y + 9.0, w, 20.0), 13.5, 400, c.text);
            self.ui.text(sub, rect(q.x, q.y + 29.0, w, 18.0), 12.0, 400, c.faint);
        }
        Some(r)
    }
    fn toggle(&mut self, title: &str, sub: &str, on: bool, f: fn(&mut Config)) {
        self.switch(title, sub, on, Act::Set(Rc::new(f)));
    }
    fn switch(&mut self, title: &str, sub: &str, on: bool, act: Act) {
        if let Some(r) = self.card(title, sub, 44.0) {
            self.ui.toggle(r, ROW_PAD, ROW_RADIUS, on, title, act);
        }
    }
    fn pick(&mut self, title: &str, sub: &str, items: &[Pick]) {
        self.choose(title, sub, &items.iter().map(|(l, on, f)| (l.to_string(), *on, Act::Set(f.clone()))).collect::<Vec<_>>());
    }
    fn choose(&mut self, title: &str, sub: &str, items: &[(String, bool, Act)]) {
        let w = items.iter().map(|i| self.ui.p.measure(&i.0, 12.5, 600)).fold(0.0, f32::max) + 26.0;
        let w = (w * items.len() as f32).min(self.room() * 0.62);
        let Some(q) = self.row(title, sub, w) else { return };
        let r = rect(q.right() - w, q.cy() - 17.0, w, 34.0);
        let from = self.ui.out.spots.len();
        self.ui.segments(r, items);
        // Whoever cannot see the row hears which one it is.
        self.ui.out.spots[from..].iter_mut().for_each(|s| s.detail = title.into());
    }
    /// A choice among many, which opens as a menu under the pointer.
    fn select(&mut self, title: &str, sub: &str, label: &str, widest: f32, menu: Menu) {
        let w = (widest + 52.0).min(self.room() * 0.5);
        let Some(q) = self.row(title, sub, w) else { return };
        let r = rect(q.right() - w, q.cy() - 16.0, w, 32.0);
        self.ui.p.icon(g::DOWN, rect(r.right() - 30.0, r.y, 20.0, r.h), 12.0, self.ui.c.dim);
        self.ui.button(r.inset(0.0, 0.0), None, label, Kind::Normal, Act::Open(What::Menu(menu))).detail = title.into();
    }
    fn button(&mut self, title: &str, sub: &str, label: &str, act: Act) {
        let w = self.ui.p.measure(label, 13.0, 600) + 32.0;
        if let Some(q) = self.row(title, sub, w) {
            self.ui.button(rect(q.right() - w, q.cy() - 16.0, w, 32.0), None, label, Kind::Normal, act).detail =
                [title, sub].iter().filter(|s| !s.is_empty()).map(|s| s.to_string()).collect::<Vec<_>>().join(", ");
        }
    }
    fn field(&mut self, title: &str, sub: &str, f: Field, hint: &str) {
        let w = self.room() * 0.36;
        if let Some(q) = self.row(title, sub, w) {
            self.ui.field(rect(q.right() - w, q.cy() - 17.0, w, 34.0), f, hint, None, 13.0);
            if let Some(s) = self.ui.out.spots.last_mut() {
                s.detail = title.into();
            }
        }
    }
    fn note(&mut self, s: &str) {
        let w = self.room();
        let h = self.ui.p.shared().measure(s, 12.5, 400, Some(w)).1;
        let r = self.a.cut_top(h + 12.0);
        if !self.dry {
            self.ui.para(s, rect(r.x + SIDE + ROW_PAD, r.y + 3.0, w, h), 12.5, self.ui.c.dim);
        }
    }
}

macro_rules! picks {
    ($cur:expr, $a:ident . $b:ident; $($label:expr => $val:expr),+ $(,)?) => {
        &[$(($label, $cur == $val, Rc::new(|c: &mut Config| c.$a.$b = $val) as Change)),+]
    };
}

pub fn island_name(i: Island) -> &'static str {
    match i {
        Island::Status => tr("Clock and status"),
        Island::Tray => tr("Tray icons"),
        Island::Pill => tr("Pill"),
        Island::Apps => tr("Apps"),
        Island::Memory => tr("Memory"),
        Island::Cpu => tr("Processor"),
        Island::Gpu => tr("Graphics card"),
        Island::Disk => tr("Disks"),
        Island::Network => tr("Network"),
        Island::Ai => tr("AI limits"),
        Island::Github => "GitHub",
        Island::News => tr("News"),
        Island::Rates => tr("Rates"),
        Island::Matches => tr("Matches"),
        Island::ScreenTime => tr("Screen time"),
        Island::Wallpaper => tr("Wallpaper"),
        Island::ShowDesktop => tr("Show desktop"),
    }
}

fn rows(l: &mut List, p: Page) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    match p {
        Page::General => {
            l.section(tr("Basics"));
            let all = smooth_core::i18n::locales();
            let label = smooth_core::i18n::find(&cfg.general.language).map_or(tr("Auto"), |l| l.name());
            let widest = all.iter().map(|l| l.name()).chain([tr("Auto")]).map(|n| l.ui.p.measure(n, 13.0, 600)).fold(0.0, f32::max);
            l.select(tr("Language"), "", label, widest, Menu::Language);
            l.field(tr("What to call you"), "", Field::Name, st.user.split(' ').next().unwrap_or(""));
            l.pick(tr("Size"), "", picks!(cfg.general.size, general.size; tr("Small") => Size::Small, tr("Normal") => Size::Normal, tr("Large") => Size::Large, tr("Larger") => Size::Larger));
            l.pick(tr("Clock"), "", picks!(cfg.general.clock, general.clock; tr("Automatic") => Clock::Auto, tr("24 h") => Clock::H24, tr("12 h") => Clock::H12));
            l.toggle(tr("Show seconds"), tr("On the bar and in the home panel"), cfg.general.seconds, |c| c.general.seconds ^= true);
            l.toggle(tr("Week starts on Monday"), "", cfg.general.week_starts_monday, |c| c.general.week_starts_monday ^= true);
            l.section("Windows");
            l.switch(tr("Start with Windows"), "", st.autostart, Act::Autostart(!st.autostart));
            l.toggle(tr("Replace the taskbar"), tr("The Windows taskbar hides while this runs"), cfg.general.replace_taskbar, |c| c.general.replace_taskbar ^= true);
            l.toggle(tr("Step aside for games"), tr("Hides the bar in full-screen games. Win and Alt+Tab follow your shortcut settings"), cfg.games.step_aside, |c| c.games.step_aside ^= true);
            if cfg.games.step_aside {
                l.toggle(tr("Game mode"), tr("In games widgets hide, notifications wait, nothing is fetched. Alarms still ring"), cfg.games.rest, |c| c.games.rest ^= true);
            }
        }
        Page::Look => {
            l.section(tr("Glass"));
            l.pick(tr("Theme"), "", picks!(cfg.look.theme, look.theme; tr("Dark") => Theme::Dark, tr("Light") => Theme::Light, tr("Like Windows") => Theme::Auto));
            l.pick(
                tr("Background"),
                if cfg.look.glass == Glass::Liquid { tr("Clear, and bends the wallpaper at its edges") } else { tr("Live blurs what is behind; wallpaper costs less") },
                picks!(cfg.look.glass, look.glass; tr("Live") => Glass::Live, tr("Liquid") => Glass::Liquid, tr("Wallpaper") => Glass::Wallpaper, tr("Solid") => Glass::Solid),
            );
            if let Some(q) = l.row(tr("Tint"), tr("How strongly the glass is coloured"), 230.0) {
                let r = rect(q.right() - 220.0, q.cy() - 15.0, 220.0, 30.0);
                if cfg.look.glass == Glass::Liquid {
                    l.ui.slider(r, cfg.look.veil / 0.85, None, tr("Tint"), Slide::Veil);
                } else {
                    l.ui.slider(r, (cfg.look.tint - 0.3) / 0.65, None, tr("Tint"), Slide::Tint);
                }
            }
            if let Some(q) = l.row(tr("Shadow"), tr("Slide it all the way to the left for none"), 230.0) {
                let r = rect(q.right() - 220.0, q.cy() - 15.0, 220.0, 30.0);
                l.ui.slider(r, cfg.look.shadow, None, tr("Shadow"), Slide::Shadow);
            }
            accent(l);
            let now = if cfg.look.font.is_empty() { tr("Auto") } else { &cfg.look.font };
            l.select(tr("Typeface"), tr("For the bar, the panels and the widgets on the desktop"), now, 150.0, Menu::Font);
            l.field(tr("Another typeface"), tr("Name of an installed font; empty for the system one"), Field::Font, "Segoe UI");
            l.toggle(tr("Show brightness and volume percentages"), "", cfg.look.slider_values, |c| c.look.slider_values ^= true);
            l.section(tr("Cursors"));
            for (set, name, _) in crate::cursors::SETS {
                let on = cfg.look.cursor == set;
                let label = if on { tr("In use") } else { tr("Choose") };
                let w = l.ui.p.measure(label, 13.0, 600) + 32.0;
                let Some(q) = l.row(tr(name), "", w + 176.0) else { continue };
                l.ui.picture(&IconRef::File(format!("{}{set}", crate::icons::CURSORS)), rect(q.right() - w - 168.0, q.cy() - 18.0, 144.0, 36.0));
                let kind = if on { Kind::Primary } else { Kind::Normal };
                l.ui.button(rect(q.right() - w, q.cy() - 16.0, w, 32.0), None, label, kind, Act::Cursors(set)).detail = tr(name).into();
            }
            if !cfg.look.cursor.is_empty() {
                l.button(tr("My cursors from before"), tr("Those that were there before the first change"), tr("Bring back"), Act::Set(Rc::new(|c| c.look.cursor.clear())));
            }
            l.section(tr("Motion"));
            l.pick(tr("Character"), "", picks!(cfg.look.style, look.style; tr("Springy") => MotionStyle::Springy, tr("Calm") => MotionStyle::Calm));
            l.pick(tr("Speed"), "", picks!(cfg.look.speed, look.speed; tr("Relaxed") => MotionSpeed::Relaxed, tr("Normal") => MotionSpeed::Normal, tr("Snappy") => MotionSpeed::Snappy));
            l.toggle(tr("Scroll long titles"), "", cfg.look.marquee, |c| c.look.marquee ^= true);
            l.toggle(tr("Colour from the album cover"), "", cfg.look.album_colour, |c| c.look.album_colour ^= true);
            if !st.look.animations {
                l.note(tr("Animation effects are switched off in Windows, so everything appears at once here too."));
            }
        }
        Page::Desktop => {
            l.section(tr("Icons"));
            l.toggle(tr("Glass tiles instead of icons"), tr("Files and shortcuts stay where they are"), cfg.desktop.tiles, |c| c.desktop.tiles ^= true);
            if cfg.desktop.tiles {
                use smooth_desk::Wish;
                if let Some(q) = l.row(tr("Size of the tiles"), "", 340.0) {
                    let v: Vec<_> = [(80, tr("Small")), (100, tr("Normal")), (125, tr("Large")), (150, tr("Huge"))]
                        .into_iter()
                        .map(|(s, n)| (n.to_string(), st.tiles.size == s, Act::Tiles(Wish::Size(s))))
                        .collect();
                    l.ui.segments(rect(q.right() - 330.0, q.cy() - 17.0, 330.0, 34.0), &v);
                }
                l.switch(tr("Glass under the icons"), tr("Without it they lie right on the wallpaper"), st.tiles.backed, Act::Tiles(Wish::Backed));
                if st.tiles.backed {
                    if let Some(q) = l.row(tr("Darkness of the tiles"), tr("All the way to the left is clear glass"), 230.0) {
                        let usual = if cfg.look.glass == Glass::Liquid { cfg.look.veil * 0.6 } else { 0.62 };
                        let r = rect(q.right() - 220.0, q.cy() - 15.0, 220.0, 30.0);
                        l.ui.slider(r, st.tiles.veil.map_or(usual, |v| v as f32 / 100.0) / 0.9, None, tr("Darkness of the tiles"), Slide::TileVeil);
                    }
                }
                l.switch(tr("Always show names"), tr("Otherwise only under the pointer"), st.tiles.names, Act::Tiles(Wish::Names));
                l.button(tr("Order"), tr("Folders first, then everything else by name"), tr("Tidy up"), Act::Tiles(Wish::Tidy));
            }
            l.section(tr("Clock"));
            l.toggle(tr("Clock on the desktop"), tr("Right-click it to choose a face and a size"), cfg.desktop.clock, |c| c.desktop.clock ^= true);
            l.section(tr("Calendar"));
            l.toggle(tr("Calendar on the desktop"), tr("Things to do, alarms, birthdays and holidays, right in the days"), cfg.desktop.calendar, |c| c.desktop.calendar ^= true);
            l.section(tr("Planet"));
            l.toggle(tr("Planet on the desktop"), tr("Turn it, click a place: the city, its time and weather"), cfg.desktop.world, |c| c.desktop.world ^= true);
            if cfg.desktop.world {
                l.toggle(tr("Turns by itself"), tr("Slowly; it stands still under the pointer and when windows cover it"), cfg.desktop.world_turns, |c| c.desktop.world_turns ^= true);
                if cfg.desktop.world_turns {
                    if let Some(q) = l.row(tr("Speed"), "", 230.0) {
                        let r = rect(q.right() - 220.0, q.cy() - 15.0, 220.0, 30.0);
                        l.ui.slider(r, (cfg.desktop.world_speed - 2.0) / 28.0, None, tr("Speed"), Slide::Planet);
                    }
                }
            }
            l.section(tr("Notes"));
            l.toggle(tr("Notes on the desktop"), tr("Text, and photos with Ctrl+V"), cfg.desktop.notes, |c| c.desktop.notes ^= true);
            l.button(tr("New note"), tr("Also found in the search of Start"), tr("Create"), Act::NewNote);
            l.section(tr("Folder windows"));
            l.toggle(tr("Explorer in the colours of the bar"), tr("Title, edge and corners; the files inside keep the theme of Windows"), cfg.desktop.folders, |c| c.desktop.folders ^= true);
            if cfg.desktop.folders {
                l.pick(
                    tr("See-through"),
                    tr("The whole window, text included"),
                    picks!(cfg.desktop.folders_clear, desktop.folders_clear; tr("Off") => 0, tr("Slight") => 4, tr("Medium") => 12, tr("Strong") => 25),
                );
                if !st.look.apps_dark {
                    l.note(tr("Windows shows apps in light colours. Dark ones: Settings, Personalisation, Colours."));
                }
            }
        }
        Page::Bar => {
            l.section(tr("Position"));
            l.pick(tr("Place on the screen"), "", picks!(cfg.bar.edge, bar.edge; tr("Bottom") => Edge::Bottom, tr("Top") => Edge::Top));
            l.toggle(tr("On every screen"), "", cfg.bar.all_screens, |c| c.bar.all_screens ^= true);
            if cfg.bar.all_screens {
                l.pick(
                    tr("Open apps"),
                    tr("On the bar of each screen"),
                    picks!(cfg.bar.apps_on, bar.apps_on; tr("All") => AppsOn::Everywhere, tr("All on main") => AppsOn::MainAndOwn, tr("Only its own") => AppsOn::Own),
                );
            }
            l.toggle(tr("Greeting in the pill"), tr("Without it, a quiet pill is just a dot"), cfg.bar.greeting, |c| c.bar.greeting ^= true);
            l.toggle(tr("Floating panels"), tr("Open panels without moving the icons on the bar"), cfg.bar.floating_panels, |c| c.bar.floating_panels ^= true);
            l.pick(
                tr("Hide by itself"),
                tr("Touch the screen edge to bring it back"),
                picks!(cfg.bar.hide, bar.hide; tr("Never") => Hide::Never, tr("When in the way") => Hide::Covered, tr("Always") => Hide::Always),
            );
            match cfg.bar.hide {
                Hide::Never => l.toggle(tr("Keep space for the bar"), tr("Maximised windows end above it"), cfg.bar.reserve_space, |c| c.bar.reserve_space ^= true),
                Hide::Covered => l.note(tr("The bar leaves while a window reaches it. The pill still comes out for notifications, codes and the volume.")),
                Hide::Always => l.note(tr("The pill still comes out for notifications, codes and the volume.")),
            }
            l.section(tr("Islands"));
            l.note(tr("Drag islands along the bar to arrange them."));
            l.button(tr("Tray icons"), "", tr("Choose"), Act::Open(What::Quick(Quick::Tray)));
            for i in Island::ALL.iter().copied().filter(|i| !i.fixed() && *i != Island::Tray) {
                let on = cfg.bar.order.contains(&i);
                l.switch(island_name(i), "", on, Act::Set(Rc::new(move |c| if on { c.bar.order.retain(|x| *x != i) } else { c.bar.order.push(i) })));
            }
            l.section(tr("Order on the bar"));
            let seen = cfg.bar.visible();
            for (n, i) in seen.iter().copied().enumerate() {
                let Some(q) = l.row(island_name(i), "", 76.0) else { continue };
                for (right, x) in [(false, q.right() - 70.0), (true, q.right() - 32.0)] {
                    let r = rect(x, q.cy() - 16.0, 32.0, 32.0);
                    let (glyph, label) = if right { (g::RIGHT, tr("Move right")) } else { (g::LEFT, tr("Move left")) };
                    if if right { n + 1 < seen.len() } else { n > 0 } {
                        l.ui.icon_button(r, glyph, label, Act::Set(Rc::new(move |c| c.bar.step(i, right)))).detail = island_name(i).into();
                    } else {
                        l.ui.p.icon(glyph, r, 15.0, l.ui.c.faint.alpha(0.35));
                    }
                }
            }
            if cfg.bar.order.contains(&Island::Disk) {
                l.pick(tr("On the disk island"), "", picks!(cfg.bar.disk, bar.disk; tr("Free space") => DiskShows::Free, tr("Activity") => DiskShows::Activity));
            }
            l.section(tr("Apps"));
            l.toggle(tr("Middle-click to close an app"), tr("Closes all its windows instead of opening a new one"), cfg.bar.middle_click_closes, |c| c.bar.middle_click_closes ^= true);
            if let Some(q) = l.row(tr("App icon size"), "", 250.0) {
                let size = cfg.bar.icon_size;
                let slider = rect(q.right() - 198.0, q.cy() - 14.0, 132.0, 28.0);
                let range = Bar::ICON_SIZE_MAX - Bar::ICON_SIZE_MIN;
                l.ui.slider(slider, (size - Bar::ICON_SIZE_MIN) / range, None, tr("App icon size"), Slide::IconSize);
                let color = l.ui.c.text;
                l.ui.right(&format!("{} px", size as u32), rect(q.right() - 58.0, q.y, 58.0, q.h), 12.5, 400, color);
            }
            l.toggle(tr("Magnify icons"), "", cfg.bar.magnify, |c| c.bar.magnify ^= true);
            l.toggle(tr("Show names while pointing"), "", cfg.bar.labels, |c| c.bar.labels ^= true);
            l.toggle(tr("Show badges on apps"), "", cfg.bar.badges, |c| c.bar.badges ^= true);
            for id in &cfg.bar.hidden_apps {
                let k = id.clone();
                l.button(&st.app_name(id), tr("Hidden from the bar"), tr("Show again"), Act::Set(Rc::new(move |c| c.bar.hidden_apps.retain(|x| *x != k))));
            }
        }
        Page::Home => {
            l.section(tr("What the pill opens"));
            l.toggle(tr("Music"), tr("Wheel: another player; with the right button held: volume; pressed: pause"), cfg.home.media, |c| c.home.media ^= true);
            if cfg.home.media {
                l.toggle(tr("Come out for a new song"), tr("When the bar is hidden, the pill shows it for a moment"), cfg.home.media_pops, |c| c.home.media_pops ^= true);
            }
            l.toggle(tr("Timer and focus"), "", cfg.home.timer, |c| c.home.timer ^= true);
            l.toggle(tr("Stash"), tr("Remembers what you copied"), cfg.home.stash, |c| c.home.stash ^= true);
            l.toggle(tr("To do"), "", cfg.home.todo, |c| c.home.todo ^= true);
            l.toggle(tr("Notifications"), "", cfg.home.notifications, |c| c.home.notifications ^= true);
            l.toggle(tr("Calendar"), "", cfg.home.calendar, |c| c.home.calendar ^= true);
            l.section(tr("Focus"));
            l.pick(tr("Length"), "", picks!(cfg.home.focus_minutes, home.focus_minutes; "15" => 15, "25" => 25, "45" => 45, "60" => 60, "90" => 90));
        }
        Page::Search => {
            l.section(tr("Search"));
            let widest = Engine::ALL.iter().map(|e| l.ui.p.measure(e.name(), 13.0, 600)).fold(0.0, f32::max);
            l.select(tr("Search the web with"), "", cfg.search.engine.name(), widest, Menu::Engine);
            l.toggle(tr("Find files"), tr("Uses the index Windows already keeps"), cfg.search.files, |c| c.search.files ^= true);
            l.section(tr("Start"));
            l.toggle(tr("Show recent files"), "", cfg.search.recent, |c| c.search.recent ^= true);
            l.toggle(tr("Show all apps"), tr("Without them only the pinned ones; search still finds everything"), cfg.search.all_apps, |c| c.search.all_apps ^= true);
            l.section(tr("Good to know"));
            l.note(tr("Type a sum to calculate it, “timer 10” to start a timer, “yt”, “gh”, “wiki” or “maps” and a few words to search there."));
        }
        Page::Alerts => {
            l.section(tr("Notifications"));
            l.toggle(tr("Do not disturb"), tr("New ones wait quietly in the home panel"), cfg.alerts.do_not_disturb, |c| c.alerts.do_not_disturb ^= true);
            l.toggle(tr("Show in the pill"), "", cfg.alerts.in_pill, |c| c.alerts.in_pill ^= true);
            l.pick(tr("For how long"), "", picks!(cfg.alerts.seconds, alerts.seconds; tr("4 s") => 4, tr("6 s") => 6, tr("10 s") => 10, tr("20 s") => 20));
            l.toggle(tr("Offer login codes"), tr("A code from a message is one click from the clipboard"), cfg.alerts.codes, |c| c.alerts.codes ^= true);
            l.toggle(tr("Screenshots"), tr("They wait in the pill for a moment, to be dragged where you need them"), cfg.alerts.shots, |c| c.alerts.shots ^= true);
            l.section("T3 Code");
            l.pick(
                tr("Agents"),
                if st.found.t3.is_some() { tr("The pill tells, a click opens the thread") } else { tr("T3 Code is not on this computer") },
                picks!(cfg.alerts.agents, alerts.agents; tr("Off") => Agents::Off, tr("When needed") => Agents::Needed, tr("Also when done") => Agents::All),
            );
            l.section(tr("From other programs"));
            for id in &cfg.alerts.muted {
                let k = id.clone();
                l.button(&st.app_name(id), tr("Hidden"), tr("Show again"), Act::Set(Rc::new(move |c| c.alerts.muted.retain(|x| *x != k))));
            }
            if st.notes_denied {
                l.button(tr("Windows is not sharing notifications"), tr("Allow access in Windows settings"), tr("Open settings"), Act::Url("ms-settings:privacy-notifications".into()));
            }
            l.button(tr("Windows shows its own banners too"), tr("You can switch them off there"), tr("Open settings"), Act::Url("ms-settings:notifications".into()));
        }
        Page::Keys => {
            l.section(tr("Taken over from Windows"));
            l.toggle(tr("Windows key"), tr("Start, Win+1–9, Win+A, Win+N, Win+B, Win+S"), cfg.general.win_key, |c| c.general.win_key ^= true);
            l.toggle("Alt+Tab", tr("Live window switcher; type to filter, Del closes"), cfg.general.alt_tab, |c| c.general.alt_tab ^= true);
            l.toggle(tr("Volume keys"), tr("The pill shows the volume instead of the Windows bubble"), cfg.general.media_keys, |c| c.general.media_keys ^= true);
            l.toggle(
                "Win+V",
                if cfg.feeds.clipboard { tr("What you copied, with pictures and a search") } else { tr("Needs “Remember what I copy”, under Privacy") },
                cfg.general.clips_key,
                |c| c.general.clips_key ^= true,
            );
            l.section(tr("All shortcuts"));
            for (k, t) in [
                ("Win", tr("Start and search")),
                ("Win + 1…9", tr("Open or switch to an app on the bar")),
                ("Win + Shift + 1…9", tr("New window of that app")),
                ("Win + A", tr("Quick settings")),
                ("Win + N", tr("Notifications")),
                ("Win + B", tr("Apps in the background")),
                ("Win + V", tr("What you copied")),
                ("Win + Tab", tr("All windows at once")),
                ("Win + Ctrl + V", tr("Sound")),
                ("Alt + Tab", tr("Switch windows")),
                ("Ctrl + ↵", tr("Open a result as administrator")),
                ("Esc", tr("Close")),
            ] {
                if let Some(q) = l.row(t, "", 190.0) {
                    let w = l.ui.p.measure(k, 12.5, 600) + 20.0;
                    let r = rect(q.right() - w, q.cy() - 13.0, w, 26.0);
                    l.ui.p.fill(r, 8.0, l.ui.c.track);
                    l.ui.center(k, r, 12.5, 600, l.ui.c.dim);
                }
            }
            l.note(tr("While a window that runs as administrator is in front, Windows keeps these keys to itself."));
        }
        Page::Mouse => {
            l.section(tr("Islands"));
            l.toggle(tr("Wheel and clicks on the islands"), tr("Switched off, the wheel only changes the volume"), cfg.bar.gestures, |c| c.bar.gestures ^= true);
            let wheel = |s: &str| tr("Wheel: {}").replace("{}", s);
            let press = |s: &str| tr("Press on the wheel: {}").replace("{}", s);
            let both = |a: &str, b: &str| format!("{} · {}", wheel(a), press(b));
            let apps = if cfg.bar.middle_click_closes { tr("Close all windows") } else { tr("New window") };
            let manager = press(tr("Task Manager"));
            let all = [
                (Island::Pill, tr("Music"), both(tr("another player"), tr("pause"))),
                (Island::Apps, tr("Apps"), both(tr("the windows of the app"), apps)),
                (Island::Matches, tr("Matches"), wheel(tr("other matches"))),
                (Island::Rates, tr("Rates"), both(tr("other currencies"), tr("copy the rate"))),
                (Island::News, tr("News"), both(tr("headlines, one by one"), tr("mark all as read"))),
                (Island::Disk, tr("Disks"), both(tr("other disks"), tr("open the disk"))),
                (Island::Memory, tr("Memory"), manager.clone()),
                (Island::Cpu, tr("Processor"), manager.clone()),
                (Island::Gpu, tr("Graphics card"), manager.clone()),
                (Island::Network, tr("Network"), manager),
                (Island::Status, tr("Keyboard layout"), wheel(tr("the next language"))),
                (Island::Status, tr("Quick settings"), both(tr("volume"), tr("sound off and on"))),
            ];
            if cfg.bar.gestures {
                // Those that are on the bar.
                for (_, name, what) in all.into_iter().filter(|x| cfg.bar.order.contains(&x.0)) {
                    let _ = l.row(name, &what, 0.0);
                }
            }
            l.section(tr("On every island"));
            let _ = l.row(tr("Right button"), tr("Menu of the island: set it up, hide it, everything else"), 0.0);
            let _ = l.row(tr("Right button and wheel"), tr("Volume, whatever is playing"), 0.0);
            l.note(tr("Drag islands along the bar to arrange them."));
        }
        Page::Ai => {
            l.section(tr("Where the numbers come from"));
            match st.found.t3 {
                Some(n) => {
                    let sub = format!("{} {}", tr("Found:"), plural(n as u64, "account with limits", "accounts with limits"));
                    l.toggle("T3 Code", &sub, cfg.ai.t3, |c| c.ai.t3 ^= true)
                }
                None => {
                    l.row("T3 Code", tr("Not on this PC. It knows the limits of all accounts you use in it"), 0.0);
                }
            }
            // How old the numbers are says whether they arrive at all.
            let seen = st.accounts.iter().find(|p| p.id == "claude").map(|p| (utc(st) - p.seen).max(0));
            let reading = match seen {
                Some(s) if s < 120 => tr("Last reading just now").to_string(),
                Some(s) => tr("Last reading {} ago").replace("{}", &smooth_core::i18n::span(s)),
                None => tr("The app has not written down any limits yet").to_string(),
            };
            let (now, sub) = match (cfg.ai.claude, st.claude_ready, st.found.claude) {
                (true, true, _) => (Claude::Code, tr("Connected: limits update while you use it")),
                (true, _, true) => (Claude::App, reading.as_str()),
                (false, _, true) => (Claude::Off, tr("Nothing is read")),
                _ => (Claude::Off, tr("Reads your limits from Claude Code, never your account")),
            };
            let mut ways = vec![(tr("Off"), Claude::Off), (tr("App"), Claude::App), ("Claude Code", Claude::Code)];
            ways.retain(|w| w.1 != Claude::App || st.found.claude);
            l.choose("Claude", sub, &ways.into_iter().map(|(n, c)| (n.to_string(), now == c, Act::Claude(c))).collect::<Vec<_>>());
            l.toggle("Codex", tr("Reads what it writes down on this PC"), cfg.ai.codex, |c| c.ai.codex ^= true);
            for (i, s) in cfg.ai.sources.iter().enumerate() {
                let name = if s.starts_with("https://") { short_url(s) } else { smooth_platform::util::file_stem(s) };
                let sub = match st.found.own.get(i) {
                    Some(0) => tr("No limits in there").to_string(),
                    Some(n) => plural(*n as u64, "account with limits", "accounts with limits"),
                    None => String::new(),
                };
                let gone = s.clone();
                l.button(&name, &sub, tr("Remove"), Act::Set(Rc::new(move |c| c.ai.sources.retain(|x| *x != gone))));
            }
            l.field(tr("Something else"), tr("A JSON file or an https:// address"), Field::Limits, "C:\\…\\limits.json");
            l.button(tr("Example of such a file"), tr("Any program or script can write one"), tr("Copy"), Act::Copy(EXAMPLE.into()));
            if !st.accounts.is_empty() {
                l.section(tr("Accounts"));
                for (p, seat) in st.accounts.iter().zip(seats(&cfg.ai, &st.accounts)) {
                    let used = p.main(cfg.ai.number, utc(st)).map_or(String::new(), |w| limit(&cfg.ai, w.used));
                    let sub = if p.maker == p.name { used } else { format!("{}, {used}", p.maker) };
                    let to = |s: Seat| -> Change {
                        let id = p.id.clone();
                        Rc::new(move |c: &mut Config| {
                            c.ai.accounts.insert(id.clone(), s);
                        })
                    };
                    l.pick(&p.name, &sub, &[(tr("On the bar"), Seat::Bar), (tr("In the panel"), Seat::Panel), (tr("Hidden"), Seat::Hidden)].map(|(n, s)| (n, seat == s, to(s))));
                }
            }
            l.section(tr("On the bar"));
            l.pick(
                tr("How much to show"),
                tr("A click always shows everything"),
                picks!(cfg.ai.detail, ai.detail; tr("Only rings") => Detail::Rings, tr("Numbers") => Detail::Numbers, tr("Names too") => Detail::Names),
            );
            l.pick(tr("Numbers and rings show"), "", picks!(cfg.ai.count, ai.count; tr("What is left") => Count::Left, tr("What is used") => Count::Used));
            l.pick(tr("Which limit"), "", picks!(cfg.ai.number, ai.number; tr("The most used") => Number::Fullest, tr("Session") => Number::Session, tr("Week") => Number::Week));
            let on = cfg.bar.order.contains(&Island::Ai);
            l.switch(tr("Show this island"), "", on, Act::Set(Rc::new(move |c| if on { c.bar.order.retain(|x| *x != Island::Ai) } else { c.bar.order.push(Island::Ai) })));
            l.section(tr("Notifications"));
            l.toggle(tr("Tell me about my limits"), tr("When one is nearly used up, and when it is back"), cfg.ai.warn, |c| c.ai.warn ^= true);
        }
        Page::Feeds => {
            l.section(tr("Weather"));
            match &cfg.weather.town {
                Some(t) => l.button(&t.name, &t.region, tr("Remove"), Act::Set(Rc::new(|c| c.weather.town = None))),
                None => {
                    l.field(tr("Town"), tr("The weather is fetched once you choose one"), Field::Town, tr("Search for a town"));
                    for t in st.towns.iter().take(6) {
                        l.button(&t.name, &t.region, tr("Choose"), Act::Town(t.clone()));
                    }
                }
            }
            l.pick(tr("Units"), "", picks!(cfg.weather.units, weather.units; "°C" => Units::Celsius, "°F" => Units::Fahrenheit));
            let y = &st.yandex;
            let from = st.weather.as_ref().filter(|_| cfg.weather.town.is_some()).map(|w| if w.from == Origin::Yandex { tr("Yandex") } else { w.from.name() });
            let now = from.map_or(String::new(), |n| tr("Now: {}").replace("{}", n));
            l.pick(
                tr("Source"),
                &now,
                picks!(cfg.weather.source, weather.source; tr("Automatic") => Source::Auto, "Open-Meteo" => Source::OpenMeteo, "Yr" => Source::Yr, tr("Yandex") => Source::Yandex),
            );
            l.note(tr("The panel of the weather shows what each of them says. Automatic believes whoever was right lately: what they said is held against what an airport nearby measures."));
            if cfg.weather.town.is_some() {
                let r = &st.record;
                if let Some(s) = &r.station {
                    let _ = l.row(tr("Checked against"), &format!("{}, {:.0} {}", s.name, s.km, tr("km")), 0.0);
                    let wrong = |far: u8| {
                        let k = if cfg.weather.units == Units::Fahrenheit { 1.8 } else { 1.0 };
                        let all: Vec<_> = [Origin::OpenMeteo, Origin::Yr, Origin::Yandex]
                            .into_iter()
                            .filter_map(|o| Some(format!("{} {}°", super::widgets::short_name(o), smooth_core::i18n::decimal(format!("{:.1}", r.score(o, far)?.degrees() * k)))))
                            .collect();
                        if all.is_empty() {
                            tr("Not known yet").to_string()
                        } else {
                            all.join(" · ")
                        }
                    };
                    let _ = l.row(tr("Average error now"), &wrong(0), 0.0);
                    let _ = l.row(tr("Average error for tomorrow"), &wrong(1), 0.0);
                    let _ = l.row(tr("Average error for the day after"), &wrong(2), 0.0);
                } else if r.looked != 0 {
                    l.note(tr("There is no airport nearby to check against"));
                }
            }
            if st.yandex_busy {
                let _ = l.row(tr("Asking Yandex…"), "", 0.0);
            } else if y.key {
                let sub = y.trouble.map_or_else(|| tr("Requests today: {} of 30. It is asked once an hour").replace("{}", &y.used.to_string()), str::to_string);
                l.button(tr("Yandex Weather"), &sub, tr("Disconnect"), Act::YandexOff);
            } else {
                l.note(tr("Yandex gives its forecast to a key of your own: free, for personal use, 30 requests a day. Open its page, sign in, agree to the terms and put the key here."));
                l.button(tr("Yandex Weather"), tr("Gives out keys, free of charge"), tr("Open"), Act::Url("https://yandex.ru/pogoda/b2b/console/smarthome".into()));
                l.field(tr("Key of Yandex Weather"), tr("Stays on this computer, encrypted by Windows"), Field::Yandex, "xxxxxxxx-xxxx-…");
            }
            l.section(tr("News"));
            for ch in &cfg.news.channels {
                let failed = st.news_failed.contains(&ch.name);
                let sub = if failed { format!("{} · {}", ch.topic, tr("could not be read")) } else { ch.topic.clone() };
                let gone = ch.name.clone();
                l.button(&format!("@{}", ch.name), &sub, tr("Remove"), Act::Set(Rc::new(move |c| c.news.channels.retain(|x| x.name != gone))));
            }
            l.field(tr("Add a channel"), tr("Its name and a topic: @name Sport"), Field::News, "@name");
            l.toggle(tr("Hide advertising"), tr("Posts marked as paid, and bookmakers"), cfg.news.hide_ads, |c| c.news.hide_ads ^= true);
            let on = cfg.bar.order.contains(&Island::News);
            l.switch(tr("Show this island"), "", on, Act::Set(Rc::new(move |c| if on { c.bar.order.retain(|x| *x != Island::News) } else { c.bar.order.push(Island::News) })));
            l.section(tr("Rates"));
            let base = |b: &'static str| Rc::new(move |c: &mut Config| c.rates.base = b.into()) as Change;
            let now = cfg.rates.base();
            let all: Vec<_> = ["RUB", "USD", "EUR", "CNY", "TRY", "KZT", "GEL"].map(|b| (b, now == b, base(b))).into();
            l.pick(tr("Currencies in"), tr("Coins are always in dollars"), &all);
            for code in &cfg.rates.codes {
                let gone = code.clone();
                let sub = st.rates.rate(code, now).map_or(String::new(), |r| smooth_core::rates::money(r.value, &r.quote));
                l.button(code, &sub, tr("Remove"), Act::Set(Rc::new(move |c| c.rates.codes.retain(|x| *x != gone))));
            }
            l.field(tr("Add a currency or a coin"), tr("By its code: GBP, JPY, SOL"), Field::Rate, "GBP");
            let on = cfg.bar.order.contains(&Island::Rates);
            l.switch(tr("Show this island"), "", on, Act::Set(Rc::new(move |c| if on { c.bar.order.retain(|x| *x != Island::Rates) } else { c.bar.order.push(Island::Rates) })));
            l.section(tr("Matches"));
            for t in &cfg.matches.teams {
                let gone = t.id.clone();
                let whole = if t.id.starts_with("l:") { tr("the whole tournament") } else { "" };
                let sub = [tr(smooth_core::sports::sport_of(&t.id)), &t.at, whole].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
                l.button(&t.name, &sub, tr("Remove"), Act::Set(Rc::new(move |c| c.matches.teams.retain(|x| x.id != gone))));
            }
            l.field(tr("Add a team, an athlete or a tournament"), tr("Football, basketball, hockey, tennis, fights, Formula 1 and more"), Field::Team, "Chelsea, Medvedev, NBA");
            for f in st.teams_found.iter().take(16) {
                // Many clubs have a women's team of the same name.
                let women = if f.league.contains(".w.") { tr("women") } else { "" };
                let whole = if f.team.id.starts_with("l:") { tr("the whole tournament") } else { "" };
                let sub = [tr(smooth_core::sports::sport_name(&f.sport)), &f.league, women, whole].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
                l.button(&f.team.name, &sub, tr("Choose"), Act::Team(f.team.clone()));
            }
            if st.panda_busy {
                let _ = l.row(tr("Asking PandaScore…"), "", 0.0);
            } else if st.panda {
                l.button("PandaScore", tr("Esports are found by the search too"), tr("Disconnect"), Act::PandaOff);
            } else {
                l.note(tr("Dota 2, Counter-Strike, League of Legends and other esports come from PandaScore, with a free key of your own. Register there and put the key here."));
                l.button("PandaScore", tr("Gives out keys, free of charge"), tr("Open"), Act::Url("https://app.pandascore.co/".into()));
                l.field(tr("Key of PandaScore"), tr("Stays on this computer, encrypted by Windows"), Field::Panda, "");
            }
            l.toggle(tr("Tell me about goals"), "", cfg.matches.tell, |c| c.matches.tell ^= true);
            let on = cfg.bar.order.contains(&Island::Matches);
            l.switch(tr("Show this island"), "", on, Act::Set(Rc::new(move |c| if on { c.bar.order.retain(|x| *x != Island::Matches) } else { c.bar.order.push(Island::Matches) })));
            l.section("Telegram");
            let t = &st.telegram;
            if st.telegram_busy {
                let _ = l.row(tr("Asking Telegram…"), "", 0.0);
            } else if t.bot.is_empty() {
                l.note(tr("Reminders of the calendar can also come to your phone, from a bot of your own. Open @BotFather in Telegram, send it /newbot, answer two questions and put the key it gives you here."));
                l.button("@BotFather", tr("Makes bots, free of charge"), tr("Open"), Act::Url("https://t.me/BotFather".into()));
                l.field(tr("Key of the bot"), tr("Stays on this computer, encrypted by Windows"), Field::Bot, "123456789:AA…");
            } else if t.to.is_empty() {
                l.button(&format!("@{}", t.bot), tr("Write it any word, so that it knows you"), tr("Open"), Act::Url(format!("https://t.me/{}", t.bot)));
                l.button(tr("Have you written to it?"), "", tr("Check"), Act::BotCheck);
                l.button(tr("Another bot"), "", tr("Remove"), Act::BotOff);
            } else {
                l.button(&format!("@{} → {}", t.bot, t.to), tr("Reminders come while the computer is on and awake"), tr("Try it"), Act::BotTest);
                l.toggle(tr("What is due tomorrow"), tr("One message in the evening, at 9 pm. It helps when the computer is off the next day"), cfg.feeds.digest, |c| c.feeds.digest ^= true);
                l.button(tr("Disconnect Telegram"), tr("The key is deleted from this computer"), tr("Disconnect"), Act::BotOff);
            }
            if !cfg.desktop.calendar && !t.bot.is_empty() {
                l.note(tr("Reminders are sent by the calendar on the desktop, and it is switched off."));
            }
            l.section(tr("Calendars"));
            for (i, u) in cfg.feeds.calendars.iter().enumerate() {
                l.button(
                    &short_url(u),
                    tr("Refreshes every half hour"),
                    tr("Remove"),
                    Act::Set(Rc::new(move |c| {
                        if i < c.feeds.calendars.len() {
                            c.feeds.calendars.remove(i);
                        }
                    })),
                );
            }
            l.field(tr("Add a calendar"), tr("Private .ics address from Google, Outlook or Apple"), Field::Calendar, "https://…");
            l.section(tr("Accounts"));
            l.field("GitHub", tr("Shows public contributions of this user"), Field::Github, tr("User name"));
        }
        Page::Privacy => {
            l.section(tr("What stays here"));
            l.note(tr("There is no account and no tracking. Notes, clipboard and screen time live in one folder on this PC and are never sent anywhere."));
            l.note(tr("Login codes are forgotten when Darial UI closes, unless you pin one. Notifications are only read while the home panel, the pill or login codes need them."));
            l.toggle(tr("Remember what I copy"), tr("Passwords from password managers are always skipped"), cfg.feeds.clipboard, |c| c.feeds.clipboard ^= true);
            l.section(tr("What goes online"));
            l.note(tr("Only what you switch on: weather (Open-Meteo, Yr, Yandex, aviationweather.gov), calendars at the addresses you add, public contributions from GitHub, news from t.me, rates (jsDelivr, Kraken), matches (ESPN, fnl.pro, PandaScore). Web searches open in your browser."));
            l.note(tr("Also holidays (Nager.Date, isdayoff.ru), cities and their weather (Open-Meteo, Yr, aviationweather.gov) and reminders through your Telegram bot, if you use them."));
            if smooth_core::release::OURS {
                l.note(tr("GitHub is asked for new versions a few times a day. You can switch that off under About."));
            }
            l.button(tr("Your data"), "", tr("Open folder"), Act::Url(smooth_platform::util::data_dir().to_string_lossy().into_owned()));
        }
        Page::About => {
            l.section(smooth_core::APP);
            let u = &st.update;
            let title = format!("{} {}", tr("Version"), Version::own().name());
            let last = || u.looked.map_or(String::new(), |t| tr("looked at {}").replace("{}", &st.clock(minutes(t))));
            match (&u.stage, u.newer()) {
                _ if !smooth_core::release::OURS => drop(l.row(&title, "", 0.0)),
                (Stage::Fetching(_) | Stage::Ready, _) => drop(l.row(&title, tr("Fetching the new version"), 0.0)),
                (_, Some(r)) => l.button(&title, &tr("Darial UI {} is here").replace("{}", &r.version.name()), tr("See what is new"), Act::Open(What::Update)),
                (Stage::Looking, _) => drop(l.row(&title, tr("Looking for a new version…"), 0.0)),
                (Stage::Failed(e), _) => l.button(&title, e, tr("Look again"), Act::LookForUpdate),
                (Stage::Rest, None) if u.looked.is_some() => l.button(&title, &format!("{} · {}", tr("This is the newest version"), last()), tr("Look again"), Act::LookForUpdate),
                (Stage::Rest, None) => l.button(&title, "", tr("Look for a new one"), Act::LookForUpdate),
            }
            if smooth_core::release::OURS {
                l.toggle(tr("Look for new versions"), tr("Asks GitHub a few times a day; nothing is installed by itself"), cfg.general.updates, |c| c.general.updates ^= true);
            }
            l.section(tr("Backup"));
            l.button(tr("Save everything to a file"), tr("Settings, notes with photos, calendar, cities. Not the key of the bot"), tr("Save"), Act::Backup);
            l.button(tr("Go back to a backup"), tr("Replaces what is there now and starts again"), tr("Choose"), Act::Restore);
            l.button(tr("First steps"), tr("The questions from the first start"), tr("Show again"), Act::Open(What::Welcome(0)));
            l.section(tr("About"));
            l.note(tr("Free software under the GPL 3.0 licence. An independent project, not connected with Microsoft."));
            let _ = l.row(tr("Created by"), tr("rthrkhsgv and Claude, the AI by Anthropic"), 0.0);
            l.button(tr("Based on Smooth"), tr("By fursonek and contributors, GPL 3.0 licence"), tr("Open page"), Act::Url("https://github.com/fursonek/smooth".into()));
            l.note(tr("Weather: Open-Meteo, MET Norway (CC BY 4.0) and Yandex Weather. Cities: Open-Meteo. Holidays: Nager.Date and isdayoff.ru. Map: Natural Earth. Names of cities: Unicode CLDR."));
            l.button(tr("Quit"), tr("The Windows taskbar comes back at once"), tr("Quit"), Act::Quit);
            l.button(tr("Remove Darial UI"), tr("Asks first. The taskbar, the icons and your cursors come back"), tr("Remove"), Act::Leave);
        }
    }
}

/// Limits from anywhere, in the format of `usage::own`.
const EXAMPLE: &str = r#"{"name": "Budget", "windows": [{"label": "Tokens", "used": 40, "of": 200, "resets_at": "2027-02-01", "minutes": 43200}]}"#;

fn accent(l: &mut List) {
    let st = l.ui.st;
    let cur = st.cfg.look.accent.clone();
    let Some(q) = l.row(tr("Accent"), tr("Automatic follows the wallpaper"), 321.0) else { return };
    let c = l.ui.c;
    let choices = ["", "windows", "#7aa2f7", "#a78bfa", "#f472b6", "#fb7185", "#fb923c", "#facc15", "#4ade80", "#2dd4bf"];
    let mut x = q.right();
    for hex in choices.iter().rev() {
        let r = rect(x - 28.0, q.cy() - 13.0, 26.0, 26.0);
        x -= 31.0;
        let letter = match *hex {
            "" => "A",
            "windows" => "W",
            _ => "",
        };
        let own = st.look.accent.filter(|_| *hex == "windows").map(|c| smooth_core::color::readable(smooth_core::color::rgb(c)));
        let col = own.or(smooth_core::color::Color::parse(hex)).unwrap_or(st.accent);
        l.ui.p.circle(r.cx(), r.cy(), 10.0, col);
        if !letter.is_empty() {
            l.ui.center(letter, r, 11.0, 600, smooth_core::color::rgb(0x101014));
        }
        if *hex == cur {
            l.ui.p.ring(r.cx(), r.cy(), 12.6, 1.8, 1.0, c.text, c.text);
        }
        let v = hex.to_string();
        let name = match *hex {
            "" => tr("Automatic"),
            "windows" => tr("As in Windows"),
            _ => hex,
        };
        l.ui.spot(r, name, 13.0, Act::Set(Rc::new(move |c| c.look.accent = v.clone()))).role = Role::Radio(*hex == cur);
    }
}

fn short_url(u: &str) -> String {
    let host = u.split("//").nth(1).unwrap_or(u).split('/').next().unwrap_or(u);
    format!("{host}/…")
}
