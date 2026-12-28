//! Work done away from the interface: files, network, pictures. Each job sends its result back.
use smooth_core::agents::Agent;
use smooth_core::color::Color;
use smooth_core::date::{self, Date};
use smooth_core::feeds::{self, Town};
use smooth_core::i18n::tr;
use smooth_core::ics::{self, Event};
use smooth_core::matches::Game;
use smooth_core::removal::Remove;
use smooth_core::stash::{is_shot, Picture, StashKind};
use smooth_core::usage::{self, Plan};
use smooth_platform as os;
use smooth_platform::image::Pixels;
use smooth_platform::util::{data_dir, hwnd, thread, to_local};
use smooth_platform::Post;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

/// Everything that arrives from other threads.
pub enum Msg {
    Key(os::keys::Key),
    Telegram(Result<crate::telegram::State, String>),
    Saved(Result<PathBuf, String>),
    /// A backup to go back to.
    Backup(Result<PathBuf, String>),
    Track(Option<os::media::Track>),
    Players(Vec<os::media::Player>),
    Levels([f32; os::audio::BANDS]),
    Sound(os::audio::Sound),
    Net(os::net::Net),
    Screens(Vec<os::power::Screen>),
    Schemes((Option<os::power::Mode>, Vec<os::power::Plan>)),
    InUse(os::privacy::InUse),
    Notes(os::notify::Event),
    Tray(os::tray::Event),
    Numbers(os::badges::Numbers),
    Windows(os::wins::Change),
    Stats(os::stats::Stats, Option<Vec<os::stats::Process>>),
    Copied(Copied),
    /// The pointer moves with something dragged out of the stash.
    Dragged,
    /// It has been let go; `true` when somebody took it.
    Taken(bool),
    Icon(String, Option<Pixels>),
    /// The id and the name of an app that is gone, or what went wrong.
    Uninstalled(String, String, Result<(), String>),
    Apps(Vec<os::apps::App>),
    /// Installed apps changed on this computer.
    AppsChanged,
    /// What is pinned to the Windows taskbar.
    Pins(Vec<smooth_core::tasks::Shortcut>),
    Name(String, String),
    /// What an app offers in its menu.
    Jump(String, os::jump::List),
    Recent(Vec<(String, String)>),
    Files(String, Vec<os::files::Hit>),
    Weather(crate::weather::Answer),
    /// Who was right about it lately.
    Judged(smooth_core::judge::Record),
    /// A new key of Yandex has been tried.
    Yandex(Result<crate::weather::Connected, &'static str>),
    Towns(Vec<Town>),
    Events(Vec<Event>),
    Github(Vec<(Date, u8, u32)>),
    /// Posts, and the channels that could not be read.
    News(Vec<smooth_core::news::Post>, Vec<String>),
    /// Something on the desktop has ended, with this code.
    Part(smooth_desk::Part, i32),
    /// What a window looks like.
    Snap(isize, Pixels),
    Rates(Fresh),
    /// All matches of the chosen teams; none when nothing could be read.
    /// What came, and those about whom nothing did.
    Games(Option<(Vec<Game>, Vec<String>)>),
    /// How it stands right now.
    Board(Vec<Game>),
    Teams(Vec<smooth_core::matches::Found>),
    Panda(Result<(), &'static str>),
    Limits(Vec<Plan>, Found),
    Release(crate::update::Answer),
    /// How much of the new version is here, 0–1.
    Fetched(f32),
    /// It is in place, or what went wrong.
    Updated(Result<(), String>),
    /// The threads of T3 Code, if they could be read.
    Agents(Option<Vec<Agent>>),
    /// A small picture of the desktop, its colour, and blurred ones for glass, by screen.
    /// Small, its colour, blurred for glass, and one for every screen.
    Wallpaper(Pixels, Option<Color>, Vec<(isize, Pixels)>, Vec<(isize, Pixels)>),
    Wallpapers(Vec<String>),
    WallpaperChanged,
    ChosenIcon(String, String),
    /// Colour under the pointer while picking; `true` when it was clicked.
    Picked(Option<(Color, i32, i32, bool)>),
}

/// A way back to the interface's thread, which it wakes up.
#[derive(Clone)]
pub struct Link {
    tx: Sender<Msg>,
    host: isize,
    woken: Arc<AtomicBool>,
}
impl Link {
    pub fn new(host: isize) -> (Link, Receiver<Msg>) {
        let (tx, rx) = channel();
        (Link { tx, host, woken: Default::default() }, rx)
    }
    pub fn send(&self, m: Msg) {
        let _ = self.tx.send(m);
        // One wake-up is enough for any number of messages.
        if !self.woken.swap(true, SeqCst) {
            unsafe {
                let _ = PostMessageW(Some(hwnd(self.host)), crate::win::WAKE, WPARAM(0), LPARAM(0));
            }
        }
    }
    /// Call before reading the messages.
    pub fn awake(&self) {
        self.woken.store(false, SeqCst);
    }
    pub fn post<T: 'static>(&self, wrap: fn(T) -> Msg) -> Post<T> {
        let me = Mutex::new(self.clone());
        Arc::new(move |v| me.lock().unwrap().send(wrap(v)))
    }
}

/// Loads pictures. Windows takes some 35 ms for one icon of a store app, hence several threads.
pub struct Loader(Sender<(String, Option<isize>)>, Sender<String>);
impl Loader {
    pub fn new(link: &Link) -> Loader {
        let (tx, rx) = channel::<(String, Option<isize>)>();
        let rx = Arc::new(Mutex::new(rx));
        for _ in 0..4 {
            let (rx, link) = (rx.clone(), link.clone());
            thread("pictures", move || loop {
                let Ok((key, window)) = rx.lock().unwrap().recv() else { return };
                let p = crate::icons::load(&key, window);
                link.send(Msg::Icon(key, p));
            });
        }
        // These come from the network. They must not keep the icons of apps waiting.
        let (far, rx) = channel::<String>();
        let rx = Arc::new(Mutex::new(rx));
        for _ in 0..2 {
            let (rx, link) = (rx.clone(), link.clone());
            thread("news pictures", move || loop {
                let Ok(key) = rx.lock().unwrap().recv() else { return };
                let p = if key.starts_with(CREST) { crest(&key) } else { news_picture(&key) };
                link.send(Msg::Icon(key, p));
            });
        }
        Loader(tx, far)
    }
    pub fn load(&self, key: String, window: Option<isize>) {
        if key.starts_with(NEWS) || key.starts_with(CREST) {
            let _ = self.1.send(key);
        } else {
            let _ = self.0.send((key, window));
        }
    }
}

pub struct Copied {
    pub kind: StashKind,
    pub picture: Option<Picture>,
    /// A small version of a screenshot, to show at once.
    pub small: Option<Pixels>,
}

/// Reads what was copied, when told that something was. Programs may take their time to hand it over,
/// and a big picture takes a while to save.
pub fn clips(link: &Link) -> Sender<()> {
    let (tx, rx) = channel::<()>();
    let link = link.clone();
    thread("clipboard", move || {
        let (reader, mut sequence) = (os::clipboard::reader(), 0);
        while rx.recv().is_ok() {
            // Some programs clear it first and open it again to fill it, and would find us in the way.
            std::thread::sleep(Duration::from_millis(20));
            // Of several in a row only the last is still there.
            while rx.try_recv().is_ok() {}
            // What we copied ourselves is already where it belongs.
            if os::clipboard::owner() == link.host {
                continue;
            }
            // Asked first: the program may be gone once its picture has been read.
            let from = os::clipboard::owner_program().unwrap_or_default();
            let plain = |kind| Some(Copied { kind, picture: None, small: None });
            let c = os::clipboard::read_changed(reader, &mut sequence).and_then(|c| match c {
                os::clipboard::Clip::Text(t) => plain(StashKind::Text(t)),
                os::clipboard::Clip::Files(f) => plain(StashKind::Files(f)),
                os::clipboard::Clip::Image(p) => keep_picture(&p, None, &from),
                os::clipboard::Clip::Png(b) => keep_picture(&os::image::decode(&b, 0).ok()?, Some(&b), &from),
            });
            if let Some(c) = c {
                link.send(Msg::Copied(c));
            }
        }
    });
    tx
}
/// The longer side of a picture that is looked at closely.
pub const BIG: u32 = 720;
/// Save a picture that was copied. It gets a name that says something wherever it is dragged to, in a
/// folder of its own.
fn keep_picture(p: &Pixels, png: Option<&[u8]>, from: &str) -> Option<Copied> {
    let shot = is_shot(from, os::keys::since_snip());
    let dir = data_dir().join("stash");
    // The same picture gets the same name, so copying it twice keeps it once.
    let sum = p.bgra.as_chunks::<8>().0.iter().fold(p.w as u64 * 31 + p.h as u64, |h, c| (h.rotate_left(5) ^ u64::from_le_bytes(*c)).wrapping_mul(0x517c_c1b7_2722_0a95));
    let own = dir.join(format!("{sum:016x}"));
    // Versions before 0.4 had no folders.
    let old = own.with_extension("png");
    let there = || std::fs::read_dir(&own).ok()?.flatten().map(|e| e.path()).find(|p| p.extension().is_some_and(|e| e == "png"));
    let path = match Some(old).filter(|o| o.exists()).or_else(there) {
        Some(p) => p,
        None => {
            std::fs::create_dir_all(&own).ok()?;
            let what = if shot { tr("Screenshot") } else { tr("Picture") };
            let path = own.join(format!("{what} {}.png", date::stamp(os::util::local_now())));
            match png {
                Some(b) => smooth_core::store::write_atomic(&path, b).ok()?,
                None => os::image::save_png(&path, p).ok()?,
            }
            path
        }
    };
    let k = (BIG as f32 / p.w.max(p.h) as f32).min(1.0);
    Some(Copied {
        picture: Some(Picture { w: p.w, h: p.h, bytes: path.metadata().map_or(0, |m| m.len()), shot }),
        small: shot.then(|| p.shrink((p.w as f32 * k) as u32, (p.h as f32 * k) as u32)),
        kind: StashKind::Image(path.to_string_lossy().into_owned()),
    })
}

#[derive(Clone, Copy, Default)]
pub struct StatsAsk {
    pub disks: bool,
    pub disk_activity: bool,
    pub gpu: bool,
    pub top: Option<bool>,
}

/// Measures the computer when asked: `Some(true)` also lists what takes the most memory, `Some(false)` processor.
pub fn stats(link: &Link) -> Sender<StatsAsk> {
    let (tx, rx) = channel::<StatsAsk>();
    let link = link.clone();
    thread("stats", move || {
        let mut s = os::stats::Sampler::default();
        while let Ok(mut ask) = rx.recv() {
            while let Ok(next) = rx.try_recv() {
                ask = next;
            }
            let now = s.sample(ask.disks, ask.disk_activity, ask.gpu);
            let list = match ask.top {
                Some(m) => Some(s.top(6, m)),
                None => {
                    s.clear_top();
                    None
                }
            };
            link.send(Msg::Stats(now, list));
        }
    });
    tx
}

static APPS: AtomicU64 = AtomicU64::new(0);
pub fn apps(link: &Link) {
    let link = link.clone();
    let turn = APPS.fetch_add(1, SeqCst) + 1;
    thread("apps", move || {
        // Quick to read, so the bar does not wait for the list of apps to have its pins.
        link.send(Msg::Pins(os::apps::taskbar_pins()));
        let mut v = os::apps::installed();
        for g in os::apps::steam() {
            // Keep the Start shortcut and let the manifest supply the game folder.
            if let Some(a) = v.iter_mut().find(|a| smooth_core::tasks::same_steam_game(&a.id, &a.name, &g.id, &g.name)) {
                if a.id == g.id && a.place.is_empty() {
                    a.place = g.place;
                }
            } else {
                v.push(g);
            }
        }
        v.sort_by_key(|a| a.name.chars().flat_map(|c| smooth_core::search::fold(c).to_lowercase()).collect::<String>());
        // A newer scan has started in the meantime.
        if APPS.load(SeqCst) == turn {
            link.send(Msg::Apps(v));
        }
    });
}
/// Remove an app, and tell when it is gone. An uninstaller asks questions and starts others to do the
/// work, so what counts is the list of Windows. After ten minutes nobody waits any more.
pub fn uninstall(link: &Link, a: os::apps::App) {
    let link = link.clone();
    thread("uninstall", move || {
        let there = || match &a.remove {
            Remove::Entry(e) => os::apps::listed(e),
            Remove::Steam(_) => os::apps::steam().iter().any(|g| g.id == a.id),
            _ => false,
        };
        let done = match os::apps::uninstall(&a.remove) {
            Ok(false) => return,
            Ok(true) => {
                let mut turns = 0;
                while there() {
                    turns += 1;
                    if turns > 300 {
                        return;
                    }
                    std::thread::sleep(Duration::from_secs(2));
                }
                Ok(())
            }
            Err(e) => Err(e),
        };
        link.send(Msg::Uninstalled(a.id, a.name, done));
    });
}
pub fn describe(link: &Link, exe: String) {
    let link = link.clone();
    thread("name", move || {
        let name = os::wins::describe(&exe);
        link.send(Msg::Name(exe, name));
    });
}
/// What the app offers. It takes a moment, and the menu would rather be complete when it opens; what is late comes as a message.
pub fn jump(link: &Link, id: &str, documents: bool) -> Option<os::jump::List> {
    let (tx, rx) = channel();
    let (link, id) = (link.clone(), id.to_string());
    thread("jump list", move || {
        let l = os::jump::list(&id, documents);
        if tx.send(l.clone()).is_err() {
            link.send(Msg::Jump(id, l));
        }
    });
    rx.recv_timeout(std::time::Duration::from_millis(80)).ok()
}
pub fn recent(link: &Link) {
    let link = link.clone();
    thread("recent", move || link.send(Msg::Recent(os::apps::recent(6))));
}
pub fn wallpapers(link: &Link) {
    let link = link.clone();
    thread("wallpapers", move || link.send(Msg::Wallpapers(os::wallpaper::choices(60))));
}

static QUERY: AtomicU64 = AtomicU64::new(0);
pub fn files(link: &Link, query: String) {
    let link = link.clone();
    let turn = QUERY.fetch_add(1, SeqCst) + 1;
    thread("files", move || {
        const MAX: usize = 8;
        // Something else may be typed in the meantime.
        let current = || QUERY.load(SeqCst) == turn;
        let mut hits = os::files::search(&query, MAX).unwrap_or_default();
        if current() {
            link.send(Msg::Files(query.clone(), hits.clone()));
        }
        if hits.len() < MAX && current() {
            let more = os::files::elsewhere(&query, MAX - hits.len());
            if !more.is_empty() && current() {
                hits.extend(more);
                link.send(Msg::Files(query, hits));
            }
        }
    });
}

pub fn towns(link: &Link, name: &str) {
    // It knows `zh`, but not `zh-tw`.
    let lang = smooth_core::i18n::language_code().split('-').next().unwrap_or("en");
    let url = format!("https://geocoding-api.open-meteo.com/v1/search?count=6&language={lang}&name={}", smooth_core::search::encode(name));
    let link = link.clone();
    thread("towns", move || link.send(Msg::Towns(os::web::get(&url).map(|j| feeds::towns(&j)).unwrap_or_default())));
}
/// Calendars from last year to next year; a calendar that cannot be fetched keeps its last copy.
pub fn calendars(link: &Link, urls: Vec<String>) {
    let link = link.clone();
    thread("calendars", move || {
        let today = Date::of(os::util::local_now());
        let dir = data_dir().join("calendars");
        let _ = std::fs::create_dir_all(&dir);
        let mut all = vec![];
        for u in &urls {
            let copy = dir.join(format!("{:016x}.ics", hash(u)));
            let text = match os::web::get(u) {
                Ok(t) if t.contains("BEGIN:VCALENDAR") => {
                    let _ = smooth_core::store::write_atomic(&copy, t.as_bytes());
                    t
                }
                _ => std::fs::read_to_string(&copy).unwrap_or_default(),
            };
            all.extend(ics::events(&text, today.add(-60), today.add(370), &to_local));
        }
        all.sort_by_key(|e| e.start);
        link.send(Msg::Events(all));
    });
}
fn hash(s: &str) -> u64 {
    s.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}
pub fn github(link: &Link, user: &str) {
    if user.is_empty() || !user.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return;
    }
    let url = format!("https://github.com/users/{user}/contributions");
    let link = link.clone();
    thread("github", move || {
        if let Ok(t) = os::web::get(&url) {
            link.send(Msg::Github(feeds::contributions(&t)));
        }
    });
}

/// Run a part of the desktop and tell when it ends. It is this same program once more.
pub fn part(link: &Link, p: smooth_desk::Part) {
    let link = link.clone();
    thread("desktop part", move || {
        let me = std::process::id().to_string();
        let code = std::env::current_exe().and_then(|e| std::process::Command::new(e).args([p.arg(), &me]).status()).ok().and_then(|s| s.code());
        link.send(Msg::Part(p, code.unwrap_or(1)));
    });
}

/// Windows to take a picture of at once, and the one in front from now on; 0 for none.
pub struct Look {
    pub take: Vec<isize>,
    pub front: isize,
}
/// Keeps pictures of windows for when they are minimised: then it is too late to take one. The one
/// in front is looked at soon after it came, now and then, and when another takes its place.
pub fn snaps(link: &Link) -> Sender<Look> {
    let (tx, rx) = channel::<Look>();
    let link = link.clone();
    thread("window pictures", move || {
        let (mut front, mut wait) = (0, 1500);
        let look = |h: isize| {
            if let Some(p) = os::snap::take(h) {
                link.send(Msg::Snap(h, p));
            }
        };
        loop {
            match rx.recv_timeout(Duration::from_millis(wait)) {
                Ok(l) => {
                    l.take.into_iter().for_each(look);
                    (front, wait) = (l.front, 1500);
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                    // Videos and games are left in peace.
                    if front != 0 && os::wins::fullscreen(front).is_none() {
                        look(front);
                    }
                    wait = if front == 0 { 3_600_000 } else { 20_000 };
                }
                Err(_) => return,
            }
        }
    });
    tx
}

/// Pictures of news: `news:channel/id address`.
pub const NEWS: &str = "news:";
fn news_dir() -> PathBuf {
    data_dir().join("news")
}
fn news_picture(key: &str) -> Option<Pixels> {
    let (post, url) = key.strip_prefix(NEWS)?.split_once(' ')?;
    // Channel names are letters, digits and `_`.
    let file = news_dir().join(format!("{}.jpg", post.replace('/', "-")));
    if !file.exists() {
        let b = os::web::fetch(url, 4 << 20, |_| {}).ok()?;
        std::fs::create_dir_all(news_dir()).ok()?;
        std::fs::write(&file, b).ok()?;
    }
    os::image::load(&file.to_string_lossy(), 256).ok()
}
/// The sign of a team or a photo: `crest:363`, `crest:t:basketball:nba:13@https://…`.
pub const CREST: &str = "crest:";
fn crest(key: &str) -> Option<Pixels> {
    let key = key.strip_prefix(CREST)?;
    let (team, pic) = key.split_once('@').unwrap_or((key, ""));
    let url = if smooth_core::sports::picture(pic) { pic.to_string() } else { smooth_core::matches::crest_url(team)? };
    // A photo of somebody shows the same person for years, but the sign of a team without a page of its own comes later.
    let file = data_dir().join("teams").join(format!("{}.png", team.replace(':', "_")));
    if !file.exists() {
        let b = os::web::fetch(&url, 1 << 20, |_| {}).ok()?;
        std::fs::create_dir_all(file.parent()?).ok()?;
        std::fs::write(&file, b).ok()?;
    }
    os::image::load(&file.to_string_lossy(), 96).ok()
}

/// What came in about rates. Each part may be missing.
#[derive(Default)]
pub struct Fresh {
    pub day: Option<Table>,
    pub before: Option<Table>,
    pub live: std::collections::BTreeMap<String, smooth_core::rates::Live>,
}
type Table = (String, std::collections::BTreeMap<String, f64>);
/// Coins as they trade; with `have` also the table of the day, unless it is that one.
pub fn rates(link: &Link, codes: Vec<String>, have: Option<String>) {
    use smooth_core::rates as r;
    let link = link.clone();
    thread("rates", move || {
        let mut f = Fresh::default();
        if let Some(u) = r::live_url(&codes) {
            f.live = os::web::get(&u).map(|j| r::live(&j)).unwrap_or_default();
        }
        if let Some(have) = have {
            f.day = os::web::get(&r::table_url("latest")).ok().and_then(|j| r::table(&j)).filter(|t| t.0 != have);
            if let Some(d) = f.day.as_ref().and_then(|t| Date::parse(&t.0)) {
                f.before = os::web::get(&r::table_url(&d.add(-1).key())).ok().and_then(|j| r::table(&j));
            }
        }
        link.send(Msg::Rates(f));
    });
}
pub fn games(link: &Link, teams: Vec<smooth_core::matches::Team>) {
    use smooth_core::matches as m;
    let link = link.clone();
    thread("matches", move || {
        // Two who play in the same league share a page.
        let mut pages = std::collections::BTreeMap::<String, Option<Vec<Game>>>::new();
        let (mut all, mut silent) = (vec![], vec![]);
        for t in &teams {
            for u in m::schedule_urls(&t.id, os::util::now()) {
                let page = pages.entry(u.clone()).or_insert_with(|| {
                    let of = |g: &Game| teams.iter().any(|t| g.has(&t.id));
                    Some(m::games(&crate::esports::get(&u)?, &u, &teams).into_iter().filter(of).collect())
                });
                if page.is_none() {
                    silent.push(t.id.clone());
                }
            }
        }
        let any = pages.values().any(Option::is_some);
        all.extend(pages.into_values().flatten().flatten());
        link.send(Msg::Games(any.then_some((all, silent))));
    });
}
pub fn board(link: &Link, urls: Vec<String>, teams: Vec<smooth_core::matches::Team>) {
    let link = link.clone();
    thread("scores", move || {
        link.send(Msg::Board(urls.iter().filter_map(|u| Some(smooth_core::matches::games(&crate::esports::get(u)?, u, &teams))).flatten().collect()));
    });
}
pub fn teams(link: &Link, name: &str) {
    use smooth_core::matches as m;
    let (link, name) = (link.clone(), name.to_string());
    thread("teams", move || {
        let mut all: Vec<m::Found> = vec![];
        for u in m::search_urls(&name, crate::esports::known()) {
            for f in crate::esports::get(&u).map(|j| m::found(&j, &u, &name)).unwrap_or_default() {
                // Whoever plays for a team is followed through it.
                let f = match &f.look {
                    Some(page) => crate::esports::get(page).and_then(|j| smooth_core::sports::team_of(&j, &f)),
                    None => Some(f),
                };
                if let Some(f) = f.filter(|f| !all.iter().any(|x| x.team.id == f.team.id && x.team.name == f.team.name)) {
                    all.push(f);
                }
            }
        }
        let mut first = smooth_core::leagues::found(&name);
        first.extend(smooth_core::sports::arrange(all, &name));
        link.send(Msg::Teams(first));
    });
}
/// The pages of the channels, one after the other.
pub fn news(link: &Link, channels: Vec<String>) {
    let link = link.clone();
    thread("news", move || {
        let (mut posts, mut failed) = (vec![], vec![]);
        for c in channels {
            let found = os::web::get(&format!("https://t.me/s/{c}")).map(|t| smooth_core::news::page(&t, &c)).unwrap_or_default();
            if found.is_empty() {
                failed.push(c);
            }
            posts.extend(found);
        }
        link.send(Msg::News(posts, failed));
        // Pictures nobody has looked at for long.
        for f in std::fs::read_dir(news_dir()).into_iter().flatten().flatten() {
            let old = f.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|a| a.as_secs() > 4 * 86400);
            if old {
                let _ = std::fs::remove_file(f.path());
            }
        }
    });
}

/// Where the status line command leaves what Claude Code told it.
pub fn claude_file() -> PathBuf {
    data_dir().join("claude.json")
}
fn age(p: &std::path::Path) -> Option<i64> {
    Some(p.metadata().ok()?.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs() as i64)
}
/// What the search for limits came upon.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    /// A change to local sign-in state can mean a different account.
    pub codex_since: Option<i64>,
    /// Accounts T3 Code knows; `None` when it is not on this PC.
    pub t3: Option<usize>,
    /// The Claude app writes its limits down here.
    pub claude: bool,
    /// Accounts in each source of one's own.
    pub own: Vec<usize>,
}

/// Where T3 Code keeps the state of its providers, one file for each.
fn t3_files() -> Option<Vec<PathBuf>> {
    let dir = std::fs::read_dir(os::agents::root()?.join("caches")).ok()?;
    let mut v: Vec<_> = dir.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "json")).collect();
    v.sort();
    Some(v)
}
pub fn agents(link: &Link) {
    let link = link.clone();
    thread("agents", move || {
        let rows = os::agents::root().and_then(|r| os::agents::read(&r));
        link.send(Msg::Agents(rows.map(|r| smooth_core::agents::agents(&r))));
    });
}
/// Reads the limits the tools left on this computer, and whatever else the settings name.
pub fn limits(link: &Link, cfg: &smooth_core::config::Ai) {
    let (link, cfg) = (link.clone(), cfg.clone());
    thread("limits", move || {
        let f = claude_file();
        let dir = |v: &str| std::env::var_os(v).map(PathBuf::from);
        let app = dir("LOCALAPPDATA").map(|l| claude_app_files(&l, dir("APPDATA"))).unwrap_or_default();
        let claude = !app.is_empty();
        let mut all = vec![];
        if cfg.claude {
            all.extend(std::fs::read_to_string(&f).ok().and_then(|t| usage::claude(&t, age(&f)?)));
            // One can be there without any numbers in it.
            all.extend(app.into_iter().find_map(claude_app));
        }
        let home = cfg.codex.then(codex_home).flatten();
        let codex_since = home.as_ref().and_then(|p| age(&p.join("auth.json")));
        if let Some(home) = &home {
            all.extend(codex(home.join("sessions"), codex_since));
        }
        let files = t3_files();
        let mut t3: Vec<Plan> = files.iter().flatten().filter_map(|f| usage::t3(&std::fs::read_to_string(f).ok()?)).collect();
        // It reads all accounts together, so one that stayed behind was removed there.
        let newest = t3.iter().map(|p| p.seen).max().unwrap_or(0);
        t3.retain(|p| p.seen > newest - 86400);
        let mut found = Found { codex_since, t3: files.map(|_| t3.len()), claude, own: vec![] };
        if cfg.t3 {
            all.extend(t3);
        }
        for s in &cfg.sources {
            let own = match s.starts_with("https://") {
                true => usage::own(&fetched(s), s, os::util::now()),
                false => std::fs::read_to_string(s).map(|t| usage::own(&t, s, age(s.as_ref()).unwrap_or(0))).unwrap_or_default(),
            };
            found.own.push(own.len());
            all.extend(own);
        }
        all = usage::merge(all);
        // Claude and Codex first, accounts of one service together.
        let maker: Vec<String> = all.iter().map(|p| p.maker.clone()).collect();
        all.sort_by_key(|p| match p.id.as_str() {
            "claude" => 0,
            "codex" => 1,
            _ => 2 + maker.iter().position(|m| *m == p.maker).unwrap_or(0),
        });
        // A slow custom source may have kept this worker alive across an account switch.
        if home.as_ref().and_then(|p| age(&p.join("auth.json"))) == codex_since {
            link.send(Msg::Limits(all, found));
        }
    });
}
/// A page that was asked for before.
struct Page {
    url: String,
    text: String,
    /// When it came. `None` while somebody is still waiting for it.
    at: Option<Instant>,
}
/// A page, asked for at most every five minutes.
fn fetched(url: &str) -> String {
    static KEPT: Mutex<Vec<Page>> = Mutex::new(vec![]);
    kept(&KEPT, url, || os::web::get(url).unwrap_or_default())
}
/// Nobody waits for a page that somebody else is fetching: a server may take very long, and the other limits have nothing to do with it.
fn kept(pages: &Mutex<Vec<Page>>, url: &str, get: impl FnOnce() -> String) -> String {
    {
        let mut pages = pages.lock().unwrap();
        match pages.iter_mut().find(|p| p.url == url) {
            Some(p) if p.at.is_none_or(|t| t.elapsed().as_secs() < 290) => return p.text.clone(),
            Some(p) => p.at = None,
            None => pages.push(Page { url: url.into(), text: String::new(), at: None }),
        }
    }
    let text = get();
    if let Some(p) = pages.lock().unwrap().iter_mut().find(|p| p.url == url) {
        (p.text, p.at) = (text.clone(), Some(Instant::now()));
    }
    text
}
type Dated = (std::time::SystemTime, PathBuf);
/// In the folder of the Claude app: there is one for each edition of it. Windows gives an app that comes as a package
/// a folder of its own, and what was in the usual one before stays there and gets old. The newest comes first.
fn claude_app_files(local: &std::path::Path, roaming: Option<PathBuf>) -> Vec<Dated> {
    let below = |d: PathBuf| std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path());
    let claude = |p: &PathBuf| p.file_name().is_some_and(|n| n.to_string_lossy().to_lowercase().starts_with("claude_"));
    let packages = below(local.join("Packages")).filter(claude).map(|p| p.join(r"LocalCache\Roaming\Claude"));
    let folders = below(local.join("Claude-Data")).chain(packages).chain(roaming.map(|d| d.join("Claude")));
    let mut files: Vec<Dated> = folders.map(|d| d.join("plan-usage-history.json")).filter_map(|f| Some((f.metadata().ok()?.modified().ok()?, f))).collect();
    files.sort_by_key(|f| std::cmp::Reverse(f.0));
    files
}
fn claude_app(f: Dated) -> Option<Plan> {
    // It is written a few times an hour and looked at more often.
    static KEPT: Mutex<Option<(Dated, String)>> = Mutex::new(None);
    let mut kept = KEPT.lock().unwrap();
    if kept.as_ref().is_none_or(|k| k.0 != f) {
        let text = std::fs::read_to_string(&f.1).ok()?;
        *kept = Some((f, text));
    }
    usage::claude_app(&kept.as_ref()?.1, os::util::now())
}
fn codex_home() -> Option<PathBuf> {
    std::env::var_os("CODEX_HOME").filter(|p| !p.is_empty()).map(PathBuf::from).or_else(|| Some(PathBuf::from(std::env::var_os("USERPROFILE")?).join(".codex")))
}
fn codex(root: PathBuf, since: Option<i64>) -> Option<Plan> {
    use std::io::{Read, Seek, SeekFrom};
    // Year, month, day: the newest folders are the last ones by name.
    let newest = |p: &PathBuf| {
        let mut v: Vec<PathBuf> = std::fs::read_dir(p).into_iter().flatten().flatten().map(|e| e.path()).collect();
        v.sort();
        v.reverse();
        v
    };
    let days = newest(&root).into_iter().take(2).flat_map(|y| newest(&y).into_iter().take(2)).flat_map(|m| newest(&m).into_iter().take(4));
    let mut files: Vec<_> = days.take(6).flat_map(|d| newest(&d)).filter_map(|f| Some((age(&f)?, f))).collect();
    files.sort_by_key(|f| std::cmp::Reverse(f.0));
    // A stale file modification time must not exclude a more recent event.
    usage::newest_codex(&files, since, |f| {
        // The limits are repeated all the time, so the end of the file is enough.
        let mut f = std::fs::File::open(f).ok()?;
        let len = f.metadata().ok()?.len();
        f.seek(SeekFrom::Start(len.saturating_sub(512 << 10))).ok()?;
        let mut b = vec![];
        f.read_to_end(&mut b).ok()?;
        Some(b)
    })
}

/// `screens`: the ones that need a blurred picture, as id, x, y, width, height.
pub fn wallpaper(link: &Link, main: (i32, i32), screens: Vec<(isize, i32, i32, i32, i32)>, all: Vec<(isize, i32, i32, i32, i32)>, clear: bool) {
    let link = link.clone();
    thread("wallpaper", move || {
        let small = os::wallpaper::pixels(&os::wallpaper::current(main.0, main.1), 320, 180);
        let accent = smooth_core::color::accent(&small.rgba());
        let blurred = screens
            .into_iter()
            .map(|(id, x, y, w, h)| {
                // Liquid glass shows it almost as it is, the other kind only its colours.
                let (d, soft) = if clear { (2, 1) } else { (8, 9) };
                let mut p = os::wallpaper::pixels(&os::wallpaper::current(x + w / 2, y + h / 2), (w / d).max(1) as u32, (h / d).max(1) as u32);
                p.blur(soft);
                (id, p)
            })
            .collect();
        // Half as large is sharp enough behind other things, and needs a quarter of the memory.
        let backs = all.into_iter().map(|(id, x, y, w, h)| (id, os::wallpaper::pixels(&os::wallpaper::current(x + w / 2, y + h / 2), (w / 2).max(1) as u32, (h / 2).max(1) as u32))).collect();
        link.send(Msg::Wallpaper(small, accent, blurred, backs));
    });
}

/// Let the user choose a picture for an app.
pub fn choose_icon(link: &Link, id: String) {
    let link = link.clone();
    thread("icon", move || {
        if let Some(p) = crate::pick::file() {
            link.send(Msg::ChosenIcon(id, p));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_slow_server_holds_up_nobody_else() {
        let pages = Mutex::new(vec![]);
        kept(&pages, "slow", || {
            // While this one is still on its way.
            assert_eq!(kept(&pages, "quick", || "b".into()), "b");
            assert_eq!(kept(&pages, "slow", || unreachable!("asked for twice")), "");
            "a".into()
        });
        for (url, text) in [("slow", "a"), ("quick", "b")] {
            assert_eq!(kept(&pages, url, || unreachable!("asked for again too soon")), text);
        }
        // Once it is old it is fetched again, and until then the last answer counts.
        pages.lock().unwrap()[0].at = Instant::now().checked_sub(std::time::Duration::from_secs(300));
        let text = kept(&pages, "slow", || {
            assert_eq!(kept(&pages, "slow", || unreachable!("asked for twice")), "a");
            "c".into()
        });
        assert_eq!(text, "c");
    }
    #[test]
    fn the_newest_history_of_the_claude_app_comes_first() {
        let root = std::env::temp_dir().join(format!("smooth-claude-{}", std::process::id()));
        let (local, roaming) = (root.join("Local"), root.join("Roaming"));
        let days_ago = |n: u64| std::time::SystemTime::now() - std::time::Duration::from_secs(n * 86400);
        let write = |folder: PathBuf, days: u64| {
            std::fs::create_dir_all(&folder).unwrap();
            let f = folder.join("plan-usage-history.json");
            std::fs::write(&f, "{}").unwrap();
            std::fs::File::options().write(true).open(&f).unwrap().set_modified(days_ago(days)).unwrap();
            f
        };
        let old = write(local.join(r"Claude-Data\claude_abc"), 50);
        let older = write(roaming.join("Claude"), 60);
        let new = write(local.join(r"Packages\Claude_abc\LocalCache\Roaming\Claude"), 0);
        write(local.join(r"Packages\Other_abc\LocalCache\Roaming\Claude"), 0);
        let found: Vec<_> = claude_app_files(&local, Some(roaming)).into_iter().map(|f| f.1).collect();
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(found, [new, old, older]);
    }
}
