//! Right-click menus.
use crate::search;
use crate::state::*;
use crate::ui::*;
use smooth_compose::painter::Shared;
use smooth_core::i18n::tr;
use smooth_core::rect;
use smooth_core::removal::{self, Remove};
use smooth_core::stash::StashKind;

struct Item {
    glyph: char,
    label: String,
    act: Act,
    bad: bool,
    /// Shown in this typeface.
    font: Option<&'static str>,
    /// Instead of the glyph.
    pic: Option<IconRef>,
}
const ROW: f32 = 34.0;
const GAP: f32 = 9.0;
/// Marks a line that only says something.
const QUESTION: char = ' ';
/// Leaves the place of the icon empty.
const NONE: char = '\0';
/// Names the lines below it.
const HEAD: char = '\u{1}';
const HEAD_H: f32 = 26.0;

/// Names what the uninstaller belongs to, which may be more than the app that was clicked.
pub fn question(st: &State, id: &str) -> String {
    let name = match st.app(id).map(|a| &a.remove) {
        Some(Remove::Entry(e)) => removal::title(&st.app_name(id), e),
        _ => st.app_name(id),
    };
    tr("Uninstall {}?").replace("{}", &name)
}
/// What the app itself offers: its lists, the documents opened with it, what it can do.
fn offers(st: &State, id: &str, h: f32) -> Vec<Option<Item>> {
    let Some((_, l)) = st.jump.as_ref().filter(|j| j.0 == id) else { return vec![] };
    let line = |glyph, label: &str, act, pic| Some(Item { glyph, label: label.into(), act, bad: false, font: None, pic });
    let mut v = vec![];
    // As much as fits above what every app has.
    let mut left = ((h - 480.0) / ROW).clamp(2.0, 8.0) as usize;
    let head = |v: &mut Vec<Option<Item>>, s: &str| v.push(line(HEAD, s, Act::None, None));
    // The tasks are what is looked for most.
    let tasks = l.tasks.len().min(4).min(left);
    left -= tasks;
    for (name, all) in l.groups.iter().take(2) {
        let n = all.len().min(5).min(left);
        if n > 0 {
            head(&mut v, name);
            v.extend(all[..n].iter().map(|t| line(g::FILE, &t.name, Act::Run(t.exe.clone(), t.args.clone(), t.dir.clone()), None)));
            left -= n;
        }
    }
    let n = l.recent.len().min(6).min(left);
    if n > 0 {
        head(&mut v, tr("Recent"));
        v.extend(l.recent[..n].iter().map(|(name, path)| line(NONE, name, Act::With(id.into(), path.clone()), Some(IconRef::File(path.clone())))));
    }
    if tasks > 0 {
        head(&mut v, tr("Tasks"));
        v.extend(l.tasks[..tasks].iter().map(|t| line(g::BOLT, &t.name, Act::Run(t.exe.clone(), t.args.clone(), t.dir.clone()), None)));
    }
    if !v.is_empty() {
        v.push(None);
    }
    v
}
fn items(st: &State, ctx: Ctx, m: &Menu) -> Vec<Option<Item>> {
    let i = |glyph, label: &str, act| Some(Item { glyph, label: label.into(), act, bad: false, font: None, pic: None });
    let bad = |glyph, label: &str, act| Some(Item { glyph, label: label.into(), act, bad: true, font: None, pic: None });
    match m {
        Menu::App(id) => {
            let t = st.tasks.iter().find(|t| t.id == *id);
            let windows = st.windows_on(id, ctx.monitor).len();
            let open = windows > 0;
            let game = id.starts_with("steam:");
            let mut v = offers(st, id, ctx.h);
            if open && !game {
                v.push(i(g::ADD, tr("New window"), Act::NewWindow(id.clone())));
            } else if !open {
                v.push(i(g::WINDOW, tr("Open"), Act::Launch(id.clone())));
            }
            if !game {
                v.push(i(g::SHIELD, tr("Run as administrator"), Act::Admin(id.clone())));
            }
            v.extend(search::place(st, id).map(|(glyph, label, act)| i(glyph, label, act)));
            if windows > 1 {
                // The way to them without a mouse to hover with.
                v.push(i(g::APPS, tr("All windows"), Act::Windows(id.clone())));
            }
            v.push(None);
            v.push(if t.is_some_and(|t| t.pinned) { i(g::UNPIN, tr("Unpin from the bar"), Act::Unpin(id.clone())) } else { i(g::PIN, tr("Pin to the bar"), Act::Pin(id.clone())) });
            v.push(if st.cfg.bar.icons.contains_key(id) { i(g::RESTART, tr("Original icon"), Act::ResetIcon(id.clone())) } else { i(g::PICTURE, tr("Change icon…"), Act::ChooseIcon(id.clone())) });
            v.push(i(g::HIDE, tr("Hide from the bar"), Act::HideApp(id.clone())));
            if open {
                v.push(None);
                v.push(i(g::CLOSE, if windows > 1 { tr("Close all windows") } else { tr("Close") }, Act::CloseApp(id.clone())));
                // Explorer is also the desktop.
                if !id.eq_ignore_ascii_case(smooth_core::tasks::EXPLORER) {
                    v.push(bad(g::STOP, tr("End task"), Act::EndTask(id.clone())));
                }
            }
            v
        }
        Menu::StartApp(id) => {
            let [run, pins, gone] = search::with_app(st, id);
            let mut v = offers(st, id, ctx.h);
            v.push(i(g::WINDOW, tr("Open"), Act::Launch(id.clone())));
            v.extend(run.into_iter().map(|(glyph, label, act)| i(glyph, label, act)));
            v.push(None);
            v.extend(pins.into_iter().map(|(glyph, label, act)| i(glyph, label, act)));
            let shelf = super::start::shelf(st);
            if shelf.holds(id) && shelf.home(id).is_none() {
                let folders = shelf.pins.iter().filter_map(|p| Some((p, shelf.folders.get(p)?))).take(5);
                v.extend(folders.map(|(f, x)| i(g::FOLDER, &tr("To the folder “{}”").replace("{}", &x.name), Act::FolderPut(id.clone(), f.clone()))));
            }
            if !gone.is_empty() {
                v.push(None);
                v.extend(gone.into_iter().map(|(glyph, label, act)| bad(glyph, label, act)));
            }
            v
        }
        Menu::Uninstall(id) => {
            // The question comes first, right under the pointer, so a second click hits nothing.
            let first = Item { glyph: QUESTION, label: question(st, id), act: Act::None, bad: false, font: None, pic: None };
            vec![Some(first), None, bad(g::DELETE, tr("Uninstall"), Act::Uninstall(id.clone())), i(g::CLOSE, tr("Cancel"), Act::None)]
        }
        Menu::File(path) => {
            vec![i(g::WINDOW, tr("Open"), Act::Url(path.clone())), i(g::FOLDER, tr("Show in folder"), Act::Reveal(path.clone())), i(g::COPY, tr("Copy the path"), Act::Copy(path.clone()))]
        }
        Menu::Folder(id) => vec![i(g::WINDOW, tr("Open"), Act::Folder(Some(id.clone()))), i(g::APPS, tr("Dissolve the folder"), Act::Dissolve(id.clone()))],
        Menu::System => {
            let page = |name: &'static str, glyph, to: &str| i(glyph, tr(name), Act::Url(to.into()));
            vec![
                page("Installed apps", g::APPS, "ms-settings:appsfeatures"),
                page("Power and sleep", g::BATTERY[7], "ms-settings:powersleep"),
                page("Network and internet", g::NETWORK, "ms-settings:network"),
                page("About this PC", g::INFO, "ms-settings:about"),
                None,
                page("Device Manager", g::CPU, "devmgmt.msc"),
                page("Disk Management", g::DISK, "diskmgmt.msc"),
                page("Event Viewer", g::TODO, "eventvwr.msc"),
                None,
                i(g::CODE, tr("Terminal"), Act::Terminal(false)),
                i(g::SHIELD, tr("Terminal (administrator)"), Act::Terminal(true)),
                i(g::SPEED, tr("Task Manager"), Act::Url("taskmgr.exe".into())),
                i(g::RIGHT, tr("Run…"), Act::RunDialog),
                None,
                i(g::SETTINGS, tr("Windows settings"), Act::Url("ms-settings:".into())),
                i(g::POWER, tr("Shut down or sign out"), Act::Open(What::Menu(Menu::Power))),
            ]
        }
        Menu::Bar | Menu::Island(_) => {
            let mut v = vec![];
            if let Menu::Island(k) = m {
                use smooth_core::config::Island;
                let page = match k {
                    Island::Pill => Page::Home,
                    Island::Ai => Page::Ai,
                    Island::Github | Island::News | Island::Rates | Island::Matches => Page::Feeds,
                    Island::Status => Page::General,
                    Island::Wallpaper => Page::Look,
                    _ => Page::Bar,
                };
                v.push(Some(Item { glyph: HEAD, label: super::settings::island_name(*k).into(), act: Act::None, bad: false, font: None, pic: None }));
                v.push(i(g::SETTINGS, tr("Set up this island"), Act::Open(What::Settings(page))));
                if !k.fixed() {
                    let k = *k;
                    v.push(i(g::HIDE, tr("Hide from the bar"), Act::Set(std::rc::Rc::new(move |c| c.bar.order.retain(|x| *x != k)))));
                }
                v.push(None);
            }
            if st.update.newer().is_some() {
                v.extend([i(g::DOWNLOAD, tr("Update Darial UI"), Act::Open(What::Update)), None]);
            }
            v.extend([
                i(g::SETTINGS, tr("Settings"), Act::Open(What::Settings(Page::General))),
                i(g::APPS, tr("What is on the bar"), Act::Open(What::Settings(Page::Bar))),
                None,
                i(g::WINDOW, tr("All windows"), Act::Open(What::Overview)),
                i(g::SPEED, tr("Task Manager"), Act::Url("taskmgr.exe".into())),
                i(g::RESTART, tr("Restart Explorer"), Act::RestartExplorer),
                None,
                i(g::CLOSE, tr("Quit"), Act::Quit),
            ]);
            v
        }
        Menu::Language => {
            let now = st.cfg.general.language.as_str();
            let line = |code: &str, label: &str| {
                let chosen = code.to_string();
                let act = Act::Set(std::rc::Rc::new(move |c: &mut smooth_core::config::Config| c.general.language = chosen.clone()));
                i(if now == code { g::CHECK } else { NONE }, label, act)
            };
            let mut v = vec![line(smooth_core::i18n::AUTO, tr("Auto"))];
            v.extend(smooth_core::i18n::locales().iter().map(|l| line(l.code, l.name())));
            v
        }
        Menu::Font => {
            let now = st.cfg.look.font.as_str();
            let line = |name: &'static str, label: &str, font| {
                let act = Act::Set(std::rc::Rc::new(move |c: &mut smooth_core::config::Config| c.look.font = name.into()));
                Some(Item { glyph: if now == name { g::CHECK } else { NONE }, label: label.into(), act, bad: false, font, pic: None })
            };
            let mut v = vec![line("", tr("Auto"), None)];
            v.extend(st.fonts.iter().map(|f| line(f, f, Some(*f))));
            v
        }
        Menu::Engine => {
            use smooth_core::config::Engine;
            let now = st.cfg.search.engine;
            Engine::ALL.iter().map(|e| i(if now == *e { g::CHECK } else { NONE }, e.name(), Act::Set(std::rc::Rc::new(move |c: &mut smooth_core::config::Config| c.search.engine = *e)))).collect()
        }
        Menu::Power => {
            let mut v = vec![i(g::LOCK, tr("Lock"), Act::Session(Session::Lock)), i(g::MOON, tr("Sleep"), Act::Session(Session::Sleep))];
            if st.hibernate {
                v.push(i(g::HIBERNATE, tr("Hibernate"), Act::Session(Session::Hibernate)));
            }
            v.extend([
                i(g::SIGN_OUT, tr("Sign out"), Act::Session(Session::SignOut)),
                None,
                i(g::RESTART, tr("Restart"), Act::Session(Session::Restart)),
                i(g::POWER, tr("Shut down"), Act::Session(Session::ShutDown)),
            ]);
            v
        }
        Menu::Tray(pid, key) => {
            let (glyph, label) = if st.cfg.bar.tray_pins.contains(key) { (g::UNPIN, tr("Unpin from the bar")) } else { (g::PIN, tr("Pin to the bar")) };
            let mut rows = vec![i(glyph, label, super::quick::toggle_pin(key.clone()))];
            if let Some(pid) = pid {
                rows.push(bad(g::STOP, tr("End task"), Act::EndProcess(*pid)));
            }
            rows
        }
        Menu::Process(exe, pids) => {
            vec![bad(g::STOP, tr("End task"), Act::EndProcesses(exe.clone(), pids.clone()))]
        }
        Menu::Stash(id) => {
            let Some(x) = st.stash.items.iter().find(|i| i.id == *id) else { return vec![] };
            let mut v = vec![
                i(g::PASTE, tr("Paste"), Act::Paste(*id)),
                i(g::COPY, tr("Copy"), Act::StashCopy(*id)),
                i(if x.pinned { g::UNPIN } else { g::PIN }, if x.pinned { tr("Unpin") } else { tr("Keep") }, Act::StashPin(*id)),
                None,
            ];
            match &x.kind {
                StashKind::Files(f) => {
                    if let Some(f) = f.first() {
                        v.push(i(g::WINDOW, tr("Open"), Act::Url(f.clone())));
                        v.push(i(g::FOLDER, tr("Show in folder"), Act::Reveal(f.clone())));
                    }
                }
                StashKind::Text(_) if x.link().is_some() => v.extend(x.link().map(|l| i(g::GLOBE, tr("Open link"), Act::Url(l.into())))),
                StashKind::Image(p) => {
                    v.extend([i(g::WINDOW, tr("Open"), Act::Url(p.clone())), i(g::EDIT, tr("Draw on it"), Act::Edit(p.clone())), i(g::FOLDER, tr("Show in folder"), Act::Reveal(p.clone()))])
                }
                _ => {}
            }
            if v.last().is_some_and(|l| l.is_some()) {
                v.push(None);
            }
            v.push(bad(g::DELETE, tr("Delete"), Act::StashDelete(*id)));
            v
        }
    }
}

/// Typefaces worth a look, the first of them that are installed. Any other can be typed.
const FONTS: &[&str] = &[
    "Segoe UI",
    "Bahnschrift",
    "Inter",
    "Manrope",
    "Montserrat",
    "Roboto",
    "Open Sans",
    "Nunito",
    "Rubik",
    "PT Sans",
    "Ubuntu",
    "JetBrains Mono",
    "Calibri",
    "Candara",
    "Corbel",
    "Trebuchet MS",
    "Verdana",
    "Tahoma",
    "Arial",
    "Century Gothic",
    "Georgia",
    "Cambria",
    "Constantia",
    "Sitka Text",
    "Palatino Linotype",
    "Cascadia Code",
    "Consolas",
    "Segoe Print",
    "Segoe Script",
    "Comic Sans MS",
    "Ink Free",
];
pub fn fonts(sh: &Shared) -> Vec<&'static str> {
    // As many as a menu can show on a small screen.
    let all: Vec<_> = FONTS.iter().copied().filter(|f| sh.has_family(f)).collect();
    let extra = all.len().saturating_sub(18);
    // Of the many plain ones that come with Windows some can stay out.
    let dull = ["Tahoma", "Corbel", "Constantia", "Consolas", "Arial", "Candara", "Palatino Linotype", "Verdana", "Cambria", "Ink Free", "Open Sans", "PT Sans"];
    let out: Vec<_> = dull.iter().filter(|d| all.contains(d)).take(extra).collect();
    all.into_iter().filter(|f| !out.contains(&f)).collect()
}

pub fn size(st: &State, sh: &Shared, ctx: Ctx, m: &Menu) -> (f32, f32) {
    let v = items(st, ctx, m);
    let w = v.iter().flatten().map(|i| sh.measure(&i.label, 13.0, if i.glyph == QUESTION { 600 } else { 400 }, None).0 - if i.glyph == QUESTION { 28.0 } else { 0.0 });
    let w = w.fold(120.0, f32::max).min(320.0);
    let high = |i: &Option<Item>| match i {
        Some(i) if i.glyph == HEAD => HEAD_H,
        Some(_) => ROW,
        None => GAP,
    };
    (w.ceil() + 68.0, v.iter().map(high).sum::<f32>() + 14.0)
}

pub fn draw(ui: &mut Ui, m: &Menu) {
    let c = ui.c;
    let mut a = ui.p.area().inset(7.0, 7.0);
    for i in items(ui.st, ui.ctx, m) {
        let Some(i) = i else {
            let r = a.cut_top(GAP);
            ui.p.fill(rect(r.x + 8.0, r.cy() - 0.5, r.w - 16.0, 1.0), 0.0, c.line);
            continue;
        };
        if i.glyph == HEAD {
            ui.text(&i.label, a.cut_top(HEAD_H).inset(11.0, 0.0), 12.0, 600, c.faint);
            continue;
        }
        let r = a.cut_top(ROW);
        if i.glyph == QUESTION {
            ui.text(&i.label, r.inset(11.0, 0.0), 13.0, 600, c.text);
            continue;
        }
        ui.spot(r, &i.label, 11.0, i.act);
        let mut q = r.inset(11.0, 0.0);
        let col = if i.bad { c.bad } else { c.text };
        let place = q.cut_left(16.0);
        if let Some(p) = &i.pic {
            ui.picture(p, place.center(18.0, 18.0));
        } else if i.glyph != NONE {
            ui.p.icon(i.glyph, place, 14.0, if i.bad { c.bad } else { c.dim });
        }
        q.cut_left(12.0);
        match i.font {
            Some(f) => ui.p.text_in(f, &i.label, q, 14.0, col),
            None => ui.text(&i.label, q, 13.0, 400, col),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_platform::jump::{List, Task};
    fn state() -> State {
        State::new(Default::default(), smooth_platform::util::system_look())
    }
    fn labels(v: &[Option<Item>]) -> Vec<&str> {
        v.iter().map(|i| i.as_ref().map_or("-", |i| i.label.as_str())).collect()
    }
    #[test]
    fn an_app_puts_its_own_lists_first() {
        let mut st = state();
        let task = |n: &str| Task { name: n.into(), exe: "C:\\a.exe".into(), args: "--x".into(), dir: String::new() };
        let l = List { recent: (0..8).map(|n| (format!("r{n}"), format!("C:\\r{n}.txt"))).collect(), groups: vec![], tasks: (0..6).map(|n| task(&format!("t{n}"))).collect() };
        st.jump = Some(("a".into(), l.clone()));
        assert_eq!(labels(&offers(&st, "a", 800.0)), [tr("Recent"), "r0", "r1", "r2", "r3", tr("Tasks"), "t0", "t1", "t2", "t3", "-"]);
        // A small screen shows less of them, and another app none.
        assert_eq!(labels(&offers(&st, "a", 500.0)), [tr("Tasks"), "t0", "t1", "-"]);
        assert!(offers(&st, "b", 800.0).is_empty());
        st.jump = Some(("a".into(), List { groups: vec![("Folders".into(), vec![task("one"), task("two")])], ..Default::default() }));
        assert_eq!(labels(&offers(&st, "a", 800.0)), ["Folders", "one", "two", "-"]);
    }
}
