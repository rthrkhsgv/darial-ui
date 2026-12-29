//! Settings. One TOML file; anything missing or wrong falls back to its default.
use crate::color::Color;
use crate::feeds::Town;
use crate::forecast::Source;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

macro_rules! choice {
    ($(#[$m:meta])* $n:ident { $($v:ident),+ }) => {
        $(#[$m])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(rename_all = "kebab-case")]
        pub enum $n { #[default] $($v),+ }
        impl $n { pub const ALL: &'static [$n] = &[$($n::$v),+]; }
    };
}

choice!(Edge { Bottom, Top });
choice!(
    /// Which open apps the bar of a screen shows, when there is one on every screen. `MainAndOwn`: all of them on the
    /// main one, elsewhere those with a window there. `Own`: on each those with a window there; pins stay on the main one.
    AppsOn { Everywhere, MainAndOwn, Own }
);
choice!(
    /// When the bar leaves by itself.
    Hide { Never, Covered, Always }
);
choice!(
    /// Which limit of an account stands for all of them.
    Number { Fullest, Session, Week }
);
choice!(
    /// What the numbers and rings of the AI limits stand for.
    Count { Left, Used }
);
choice!(
    /// How much of the AI limits the bar shows: only rings, one inside the other, or also words.
    Detail { Rings, Numbers, Names }
);
choice!(
    /// Which news of the agents in T3 Code the pill tells: none, only when one cannot go on alone, or also when one is done.
    Agents { Off, Needed, All }
);
choice!(
    /// Where an AI account is shown.
    Seat { Bar, Panel, Hidden }
);
choice!(
    /// What the disk island tells: the space that is left, or how busy the drive is.
    DiskShows { Free, Activity }
);
choice!(
    /// `Liquid`: clear, bent at the edges, with bright rims.
    Glass { Live, Liquid, Wallpaper, Solid }
);
choice!(Theme { Dark, Light, Auto });
choice!(MotionStyle { Springy, Calm });
choice!(MotionSpeed { Normal, Relaxed, Snappy });
choice!(Clock { Auto, H24, H12 });
choice!(Units { Celsius, Fahrenheit });
choice!(Size { Normal, Small, Large, Larger });
choice!(Engine { Google, Yandex, DuckDuckGo, Bing, Brave });

impl Config {
    /// Maximised windows end at the bar, and it never leaves.
    pub fn keeps_clear(&self) -> bool {
        self.bar.reserve_space && self.bar.hide == Hide::Never && self.general.replace_taskbar
    }
}
impl Size {
    pub fn factor(self) -> f32 {
        match self {
            Size::Small => 0.88,
            Size::Normal => 1.0,
            Size::Large => 1.14,
            Size::Larger => 1.3,
        }
    }
}

impl Engine {
    pub fn url(self, q: &str) -> String {
        let base = match self {
            Engine::Google => "https://www.google.com/search?q=",
            Engine::Yandex => "https://yandex.ru/search/?text=",
            Engine::DuckDuckGo => "https://duckduckgo.com/?q=",
            Engine::Bing => "https://www.bing.com/search?q=",
            Engine::Brave => "https://search.brave.com/search?q=",
        };
        format!("{base}{}", crate::search::encode(q))
    }
    pub fn name(self) -> &'static str {
        match self {
            Engine::Google => "Google",
            Engine::Yandex => "Yandex",
            Engine::DuckDuckGo => "DuckDuckGo",
            Engine::Bing => "Bing",
            Engine::Brave => "Brave",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Island {
    Status,
    Pill,
    Apps,
    Memory,
    Cpu,
    Gpu,
    Disk,
    Network,
    Ai,
    Github,
    ScreenTime,
    Wallpaper,
    Tray,
    News,
    Rates,
    Matches,
    ShowDesktop,
}

impl Island {
    pub const ALL: &'static [Island] = &[
        Island::Status,
        Island::Pill,
        Island::Apps,
        Island::Memory,
        Island::Cpu,
        Island::Gpu,
        Island::Disk,
        Island::Network,
        Island::Ai,
        Island::Github,
        Island::ScreenTime,
        Island::Wallpaper,
        Island::Tray,
        Island::News,
        Island::Rates,
        Island::Matches,
        Island::ShowDesktop,
    ];
    /// The pill and the apps are the bar itself; the rest can be switched off.
    pub fn fixed(self) -> bool {
        matches!(self, Island::Pill | Island::Apps | Island::Status)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub general: General,
    pub look: Look,
    pub bar: Bar,
    pub home: Home,
    pub weather: WeatherCfg,
    pub search: SearchCfg,
    pub alerts: Alerts,
    pub games: Games,
    pub feeds: Feeds,
    pub ai: Ai,
    pub news: News,
    pub rates: Rates,
    pub matches: Matches,
    pub desktop: Desktop,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct General {
    /// `auto`, or the code of one of the languages in `i18n`.
    pub language: String,
    pub name: String,
    pub size: Size,
    pub replace_taskbar: bool,
    pub win_key: bool,
    pub alt_tab: bool,
    pub media_keys: bool,
    /// Win+V opens our list of copied things.
    pub clips_key: bool,
    pub clock: Clock,
    /// 14:32:05 on the bar and in the home panel.
    pub seconds: bool,
    pub week_starts_monday: bool,
    pub welcomed: bool,
    /// Ask GitHub for new versions.
    pub updates: bool,
    /// Where the middle of the settings was put, as parts of the screen.
    pub settings_at: Option<(f32, f32)>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    pub theme: Theme,
    pub glass: Glass,
    /// 0.3 (clear) – 0.95 (nearly solid).
    pub tint: f32,
    /// The same for liquid glass, which can be left without any colour: 0 – 0.85.
    pub veil: f32,
    /// How dark the shadow around the glass is, 0 (none) – 1.
    pub shadow: f32,
    /// `#rrggbb`; empty follows the wallpaper.
    pub accent: String,
    pub font: String,
    /// One of our sets of cursors; empty leaves those of Windows.
    pub cursor: String,
    pub slider_values: bool,
    pub style: MotionStyle,
    pub speed: MotionSpeed,
    pub marquee: bool,
    pub album_colour: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Bar {
    pub edge: Edge,
    pub order: Vec<Island>,
    /// What the pill says when there is nothing to tell. Without it a dot is left.
    pub greeting: bool,
    pub all_screens: bool,
    /// Only with a bar on every screen.
    pub apps_on: AppsOn,
    /// Open panels beside the bar without moving its islands.
    pub floating_panels: bool,
    pub hide: Hide,
    /// Only while the bar never hides.
    pub reserve_space: bool,
    /// App icon size in device-independent pixels.
    pub icon_size: f32,
    pub magnify: bool,
    pub middle_click_closes: bool,
    /// The wheel and its button do something on each island. Without it the wheel is the volume.
    pub gestures: bool,
    pub labels: bool,
    /// The numbers programs put on their icons, such as unread messages.
    pub badges: bool,
    pub disk: DiskShows,
    /// App ids. `None` until the first change: then the taskbar's own pins are used.
    pub pins: Option<Vec<String>>,
    pub hidden_apps: Vec<String>,
    pub icons: BTreeMap<String, String>,
    pub start_pins: Option<Vec<String>>,
    /// By the names under which they are pinned in Start.
    pub start_folders: BTreeMap<String, crate::shelf::Folder>,
    /// The button for the desktop has been given its place in the corner once.
    pub corner: bool,
    /// Persistent notification icon identities, in the order they were pinned.
    pub tray_pins: Vec<String>,
}

impl Bar {
    pub fn toggle_tray_pin(&mut self, key: &str) {
        if self.tray_pins.iter().any(|k| k == key) {
            self.tray_pins.retain(|k| k != key);
        } else {
            self.tray_pins.push(key.to_owned());
            if !self.order.contains(&Island::Tray) {
                let at = self.order.iter().position(|i| *i == Island::Status).unwrap_or(0);
                self.order.insert(at, Island::Tray);
            }
        }
    }
}

impl Bar {
    /// Moves an island in front of another one, or to the end.
    pub fn put_before(&mut self, i: Island, next: Option<Island>) {
        if next == Some(i) || !self.order.contains(&i) {
            return;
        }
        self.order.retain(|o| *o != i);
        let at = next.and_then(|k| self.order.iter().position(|o| *o == k)).unwrap_or(self.order.len());
        self.order.insert(at, i);
    }
    /// The islands somebody can see, from left to right. The one for tray icons is not there without any.
    pub fn visible(&self) -> Vec<Island> {
        self.order.iter().copied().filter(|i| *i != Island::Tray || !self.tray_pins.is_empty()).collect()
    }
    /// One place to the left or to the right among those that are seen.
    pub fn step(&mut self, i: Island, right: bool) {
        let seen = self.visible();
        let Some(at) = seen.iter().position(|o| *o == i) else { return };
        match right {
            true if at + 1 < seen.len() => self.put_before(i, seen.get(at + 2).copied()),
            false if at > 0 => self.put_before(i, Some(seen[at - 1])),
            _ => {}
        }
    }
}

impl Bar {
    pub const ICON_SIZE_MIN: f32 = 16.0;
    pub const ICON_SIZE_MAX: f32 = 32.0;
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Home {
    pub media: bool,
    /// The pill comes out from behind windows for a moment when another song begins.
    pub media_pops: bool,
    pub timer: bool,
    pub stash: bool,
    pub todo: bool,
    pub notifications: bool,
    pub calendar: bool,
    pub focus_minutes: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WeatherCfg {
    pub town: Option<Town>,
    pub units: Units,
    pub source: Source,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SearchCfg {
    pub engine: Engine,
    pub files: bool,
    pub recent: bool,
    /// Every app below the pins in Start; without it the search still finds them.
    pub all_apps: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Alerts {
    pub do_not_disturb: bool,
    pub in_pill: bool,
    pub codes: bool,
    pub seconds: u32,
    pub agents: Agents,
    /// Screenshots wait in the pill for a moment, to be dragged somewhere.
    pub shots: bool,
    pub muted: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Games {
    pub step_aside: bool,
    /// Widgets, notifications and the network rest while a game fills the screen.
    pub rest: bool,
    pub exes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Feeds {
    pub github: String,
    pub calendars: Vec<String>,
    /// In the evening Telegram hears what is due tomorrow.
    pub digest: bool,
    pub clipboard: bool,
}

/// What lies on the desktop itself, under all windows, and the windows of folders.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Desktop {
    /// Glass tiles instead of the icons.
    pub tiles: bool,
    pub clock: bool,
    pub notes: bool,
    /// A globe with the time and the weather of cities.
    pub world: bool,
    /// It turns by itself, slowly.
    pub world_turns: bool,
    /// Degrees in a second: 2 – 30.
    pub world_speed: f32,
    pub calendar: bool,
    /// They used to be programs of their own. Whoever had them keeps them, once.
    pub adopted: bool,
    /// Explorer's windows in our colours.
    pub folders: bool,
    /// How much shows through them, in percent.
    pub folders_clear: u8,
}
impl Default for Desktop {
    fn default() -> Self {
        Self { tiles: false, clock: false, notes: false, world: false, world_turns: true, world_speed: 8.0, calendar: false, adopted: false, folders: true, folders_clear: 4 }
    }
}

/// Currencies and coins.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rates {
    /// What the currencies are counted in. Empty: by the language.
    pub base: String,
    pub codes: Vec<String>,
    /// Those on the bar itself.
    pub bar: Vec<String>,
    /// The island has been given its place on the bar once.
    pub placed: bool,
}
impl Default for Rates {
    fn default() -> Self {
        let of = |v: &[&str]| v.iter().map(|s| s.to_string()).collect();
        Self { base: String::new(), codes: of(&["USD", "EUR", "CNY", "BTC", "ETH", "TON"]), bar: of(&["USD", "BTC"]), placed: false }
    }
}
impl Rates {
    pub fn base(&self) -> &str {
        if self.base.is_empty() {
            crate::rates::home(crate::i18n::language_code())
        } else {
            &self.base
        }
    }
}

/// Football.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Matches {
    pub teams: Vec<crate::matches::Team>,
    /// Say when there is a goal.
    pub tell: bool,
    pub placed: bool,
    /// The club of Vladikavkaz has been offered to those who read its news.
    pub local: bool,
}
impl Default for Matches {
    fn default() -> Self {
        Self { teams: vec![], tell: true, placed: false, local: false }
    }
}

/// Posts of Telegram channels.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct News {
    pub hide_ads: bool,
    /// The island has been given its place on the bar once. After that the user decides.
    pub placed: bool,
    pub channels: Vec<crate::news::Channel>,
}
impl Default for News {
    fn default() -> Self {
        Self { hide_ads: true, placed: false, channels: vec![] }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ai {
    /// Read what T3 Code knows.
    pub t3: bool,
    /// Read what the Claude app and Claude Code tell.
    pub claude: bool,
    pub codex: bool,
    /// Files and https addresses with numbers of one's own.
    pub sources: Vec<String>,
    pub number: Number,
    pub count: Count,
    pub detail: Detail,
    pub warn: bool,
    /// By account. For the others see `usage::seats`.
    pub accounts: BTreeMap<String, Seat>,
}

impl Default for General {
    fn default() -> Self {
        Self {
            language: crate::i18n::AUTO.into(),
            name: String::new(),
            size: Size::Normal,
            replace_taskbar: true,
            win_key: true,
            alt_tab: true,
            media_keys: true,
            clips_key: true,
            clock: Clock::Auto,
            seconds: false,
            week_starts_monday: true,
            welcomed: false,
            // Своя сборка: официальное обновление заменило бы её вместе с нашими правками.
            updates: false,
            settings_at: None,
        }
    }
}
impl Default for Look {
    fn default() -> Self {
        Self {
            theme: Theme::Auto,
            glass: Glass::Live,
            tint: 0.62,
            veil: 0.24,
            shadow: 1.0,
            accent: String::new(),
            font: String::new(),
            cursor: String::new(),
            slider_values: false,
            style: MotionStyle::Springy,
            speed: MotionSpeed::Normal,
            marquee: true,
            album_colour: true,
        }
    }
}
impl Default for Bar {
    fn default() -> Self {
        use Island::*;
        Self {
            edge: Edge::Bottom,
            order: vec![Disk, Memory, Cpu, Status, Pill, Apps, Ai],
            greeting: true,
            all_screens: true,
            apps_on: AppsOn::Everywhere,
            floating_panels: false,
            hide: Hide::Never,
            reserve_space: true,
            icon_size: 26.0,
            magnify: true,
            middle_click_closes: false,
            gestures: true,
            labels: true,
            badges: true,
            disk: DiskShows::Free,
            pins: None,
            hidden_apps: vec![],
            icons: BTreeMap::new(),
            start_pins: None,
            start_folders: BTreeMap::new(),
            corner: false,
            tray_pins: vec![],
        }
    }
}
impl Default for Home {
    fn default() -> Self {
        Self { media: true, media_pops: true, timer: true, stash: true, todo: true, notifications: true, calendar: true, focus_minutes: 25 }
    }
}
impl Default for WeatherCfg {
    fn default() -> Self {
        Self { town: None, units: Units::Celsius, source: Source::Auto }
    }
}
impl Default for SearchCfg {
    fn default() -> Self {
        Self { engine: Engine::Google, files: true, recent: true, all_apps: true }
    }
}
impl Default for Alerts {
    fn default() -> Self {
        Self { do_not_disturb: false, in_pill: true, codes: true, seconds: 6, agents: Agents::Off, shots: true, muted: vec![] }
    }
}
impl Default for Games {
    fn default() -> Self {
        Self { step_aside: true, rest: true, exes: vec![] }
    }
}
impl Default for Feeds {
    fn default() -> Self {
        Self { github: String::new(), calendars: vec![], digest: true, clipboard: true }
    }
}

impl Default for Ai {
    fn default() -> Self {
        Self { t3: true, claude: true, codex: true, sources: vec![], number: Number::Fullest, count: Count::Left, detail: Detail::Rings, warn: true, accounts: BTreeMap::new() }
    }
}
impl Ai {
    /// What to show for a limit of which this share, 0–1, is used.
    pub fn shown(&self, used: f32) -> f32 {
        match self.count {
            Count::Left => 1.0 - used,
            Count::Used => used,
        }
    }
}
impl Config {
    /// One bad value must not throw away the whole file, so each section is read on its own.
    pub fn parse(text: &str) -> Config {
        let Ok(t) = text.parse::<toml::Table>() else { return Config::default() };
        fn section<T: for<'a> Deserialize<'a> + Default + Serialize>(t: &toml::Table, k: &str) -> T {
            let Some(v) = t.get(k) else { return T::default() };
            if let Ok(x) = v.clone().try_into() {
                return x;
            }
            // Drop the keys that do not parse, keep the rest.
            let mut good = toml::Table::new();
            for (key, val) in v.as_table().into_iter().flatten() {
                let mut one = toml::Table::new();
                one.insert(key.clone(), val.clone());
                if toml::Value::Table(one).try_into::<T>().is_ok() {
                    good.insert(key.clone(), val.clone());
                }
            }
            toml::Value::Table(good).try_into().unwrap_or_default()
        }
        let mut c = Config {
            general: section(&t, "general"),
            look: section(&t, "look"),
            bar: section(&t, "bar"),
            home: section(&t, "home"),
            weather: section(&t, "weather"),
            search: section(&t, "search"),
            alerts: section(&t, "alerts"),
            games: section(&t, "games"),
            feeds: section(&t, "feeds"),
            ai: section(&t, "ai"),
            news: section(&t, "news"),
            rates: section(&t, "rates"),
            matches: section(&t, "matches"),
            desktop: section(&t, "desktop"),
        };
        c.repair();
        c
    }
    /// Does anything need the notifications of other programs? If not, nobody reads them.
    pub fn reads_notifications(&self) -> bool {
        self.home.notifications || self.alerts.in_pill || self.alerts.codes
    }
    pub fn repair(&mut self) {
        // A language this version does not have, from a newer one or a typo, follows the system.
        if crate::i18n::find(&self.general.language).is_none() {
            self.general.language = crate::i18n::AUTO.into();
        }
        let mut seen = std::collections::HashSet::new();
        self.bar.order.retain(|i| seen.insert(*i));
        for (must, at) in [(Island::Pill, self.bar.order.len() / 2), (Island::Status, 0), (Island::Apps, usize::MAX)] {
            if !self.bar.order.contains(&must) {
                self.bar.order.insert(at.min(self.bar.order.len()), must);
            }
        }
        self.desktop.world_speed = if self.desktop.world_speed.is_finite() { self.desktop.world_speed.clamp(2.0, 30.0) } else { 8.0 };
        self.look.veil = if self.look.veil.is_finite() { self.look.veil.clamp(0.0, 0.85) } else { 0.24 };
        self.look.tint = if self.look.tint.is_finite() { self.look.tint.clamp(0.3, 0.95) } else { 0.62 };
        self.look.shadow = if self.look.shadow.is_finite() { self.look.shadow.clamp(0.0, 1.0) } else { 1.0 };
        self.bar.icon_size = if self.bar.icon_size.is_finite() { self.bar.icon_size.clamp(Bar::ICON_SIZE_MIN, Bar::ICON_SIZE_MAX).round() } else { 26.0 };
        if !matches!(self.look.accent.as_str(), "" | "windows") && Color::parse(&self.look.accent).is_none() {
            self.look.accent.clear();
        }
        self.general.settings_at = self.general.settings_at.filter(|p| p.0.is_finite() && p.1.is_finite()).map(|p| (p.0.clamp(0.0, 1.0), p.1.clamp(0.0, 1.0)));
        self.alerts.seconds = self.alerts.seconds.clamp(2, 60);
        self.home.focus_minutes = self.home.focus_minutes.clamp(1, 240);
    }
    pub fn load(path: &Path) -> Config {
        let Some(t) = crate::store::read(path) else { return Config::default() };
        if t.parse::<toml::Table>().is_err() {
            // A slip made by hand would otherwise be lost for good with the next change.
            let _ = std::fs::copy(path, path.with_extension("broken.toml"));
        }
        Config::parse(&t)
    }
    /// Once, the news take the place of the AI limits.
    pub fn place_news(&mut self) {
        // Nobody to hear from yet.
        if self.news.channels.is_empty() {
            return;
        }
        if std::mem::replace(&mut self.news.placed, true) || self.bar.order.contains(&Island::News) {
            return;
        }
        match self.bar.order.iter().position(|i| *i == Island::Ai) {
            Some(i) => self.bar.order[i] = Island::News,
            None => self.bar.order.push(Island::News),
        }
    }
    /// Once, the button that shows the desktop goes to the corner, where Windows has its own. Many looked for it in vain.
    pub fn place_corner(&mut self) {
        if !std::mem::replace(&mut self.bar.corner, true) && !self.bar.order.contains(&Island::ShowDesktop) {
            self.bar.order.push(Island::ShowDesktop);
        }
    }
    /// Once, the new islands go beside the news. Who reads about a club wants to know when it plays.
    pub fn place_more(&mut self) {
        if !std::mem::replace(&mut self.rates.placed, true) && !self.bar.order.contains(&Island::Rates) {
            self.bar.order.push(Island::Rates);
        }
        if !std::mem::replace(&mut self.matches.local, true) && self.news.channels.iter().any(|c| c.name == "newsvladikavkaz") {
            self.matches.teams.push(crate::matches::Team { id: "fnl-200-299".into(), name: "Алания".into(), ..Default::default() });
            if !self.bar.order.contains(&Island::Matches) {
                self.bar.order.push(Island::Matches);
            }
        }
        if std::mem::replace(&mut self.matches.placed, true) {
            return;
        }
        for (channel, id, name) in [("tg_chelsea_news", "363", "Chelsea"), ("amfans", "1068", "Atlético Madrid")] {
            if self.news.channels.iter().any(|c| c.name == channel) && !self.matches.teams.iter().any(|t| t.id == id) {
                self.matches.teams.push(crate::matches::Team { id: id.into(), name: name.into(), ..Default::default() });
            }
        }
        if !self.matches.teams.is_empty() && !self.bar.order.contains(&Island::Matches) {
            self.bar.order.push(Island::Matches);
        }
    }
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let text = toml::to_string_pretty(self).map_err(std::io::Error::other)?;
        crate::store::write_atomic(path, text.as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn middle_click_keeps_the_old_default_and_remembers_the_choice() {
        let mut c = Config::parse("[bar]\nmagnify = false");
        assert!(!c.bar.middle_click_closes);
        c.bar.middle_click_closes = true;
        let saved = Config::parse(&toml::to_string_pretty(&c).unwrap());
        assert!(saved.bar.middle_click_closes);
        assert!(!saved.bar.magnify);
    }

    #[test]
    fn the_greeting_stays_until_it_is_switched_off() {
        let mut c = Config::parse("[bar]\nmagnify = false");
        assert!(c.bar.greeting);
        c.bar.greeting = false;
        assert!(!Config::parse(&toml::to_string_pretty(&c).unwrap()).bar.greeting);
    }
    #[test]
    fn badges_are_there_until_somebody_switches_them_off() {
        let mut c = Config::parse("[bar]\nlabels = false");
        assert!(c.bar.badges, "also in a file from an older version");
        c.bar.badges = false;
        assert!(!Config::parse(&toml::to_string_pretty(&c).unwrap()).bar.badges);
    }

    #[test]
    fn round_trip() {
        let mut c = Config::default();
        c.bar.icons.insert("app".into(), "C:\\x.png".into());
        c.weather.town = Some(Town { name: "Łódź".into(), region: "PL".into(), lat: 51.7, lon: 19.4, zone: String::new() });
        c.bar.pins = Some(vec!["a".into()]);
        assert!(!Config::parse("[bar]\nall_screens = false").bar.floating_panels);
        c.bar.floating_panels = true;
        assert!(!c.bar.order.contains(&Island::ShowDesktop));
        c.bar.order.push(Island::ShowDesktop);
        assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
    }

    #[test]
    fn news_replace_the_limits_once() {
        let mut c = Config::default();
        c.place_news();
        assert!(!c.bar.order.contains(&Island::News), "without channels there is nothing to show");
        c.news.channels.push(crate::news::Channel { name: "a".into(), topic: "b".into() });
        c.place_news();
        assert!(c.bar.order.contains(&Island::News) && !c.bar.order.contains(&Island::Ai));
        c.bar.order.retain(|i| *i != Island::News);
        c.place_news();
        assert!(!c.bar.order.contains(&Island::News), "taken off by the user, it stays off");
        let again = Config::parse(&toml::to_string_pretty(&c).unwrap());
        assert_eq!((again.news.placed, again.news.channels.len()), (true, 1));
    }
    #[test]
    fn tray_pins_keep_their_order_and_their_place_on_the_bar() {
        let mut c = Config::parse("[bar]\norder = [\"status\", \"pill\", \"apps\"]");
        assert!(c.bar.tray_pins.is_empty() && !c.bar.order.contains(&Island::Tray));
        c.bar.toggle_tray_pin("app:chat:1");
        c.bar.toggle_tray_pin("guid:2222");
        assert_eq!(c.bar.tray_pins, ["app:chat:1", "guid:2222"]);
        assert!(c.bar.order.windows(2).any(|pair| pair == [Island::Tray, Island::Status]));
        assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
        c.bar.toggle_tray_pin("app:chat:1");
        assert_eq!(c.bar.tray_pins, ["guid:2222"]);
        c.bar.order.rotate_left(1);
        c.bar.toggle_tray_pin("guid:2222");
        c.bar.toggle_tray_pin("app:chat:1");
        assert_eq!(c.bar.order.last(), Some(&Island::Tray));
        assert_eq!(c.bar.order.iter().filter(|i| **i == Island::Tray).count(), 1);
    }
    #[test]
    fn languages_round_trip() {
        for lang in ["auto", "en", "pl", "ru"] {
            let c = Config::parse(&format!("[general]\nlanguage = \"{lang}\"\n"));
            assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
            assert_eq!(c.general.language, lang);
        }
        assert_eq!(Config::parse("[general]\nlanguage = \"unknown\"\n").general.language, "auto");
    }
    #[test]
    fn one_bad_value_costs_one_value() {
        let c = Config::parse("[look]\ntint = \"lots\"\nglass = \"solid\"\n[general]\nname = \"Ola\"\nsize = \"gigantic\"\n[bar]\norder = [\"cpu\", \"cpu\"]\n");
        assert_eq!((c.look.glass, c.look.tint, c.general.name.as_str(), c.general.size), (Glass::Solid, 0.62, "Ola", Size::Normal));
        for must in [Island::Pill, Island::Apps, Island::Status] {
            assert_eq!(c.bar.order.iter().filter(|i| **i == must).count(), 1);
        }
        assert_eq!(Config::parse("not toml ["), Config::default());
    }
    #[test]
    fn the_graphics_card_island_is_off_until_asked_for() {
        assert!(!Config::parse("").bar.order.contains(&Island::Gpu));
        assert!(Config::parse("[bar]\norder = [\"gpu\"]\n").bar.order.contains(&Island::Gpu));
    }
    #[test]
    fn limits_count_down_unless_told_otherwise() {
        let ai = |s: &str| Config::parse(s).ai;
        assert_eq!((ai("").shown(0.25), ai("[ai]\ncount = \"used\"\n").shown(0.25)), (0.75, 0.25));
    }
    #[test]
    fn a_broken_file_is_kept() {
        let p = std::env::temp_dir().join(format!("smooth-{}.toml", std::process::id()));
        std::fs::write(&p, "[look\ntint = 0.5").unwrap();
        assert_eq!(Config::load(&p), Config::default());
        let copy = p.with_extension("broken.toml");
        assert_eq!(std::fs::read_to_string(&copy).unwrap(), "[look\ntint = 0.5");
        let _ = (std::fs::remove_file(p), std::fs::remove_file(copy));
    }
    #[test]
    fn values_are_clamped() {
        let c = Config::parse("[look]\ntint = 9.0\naccent = \"red\"\n[alerts]\nseconds = 0\n");
        assert_eq!((c.look.tint, c.look.accent.as_str(), c.alerts.seconds), (0.95, "", 2));
        assert_eq!(Config::parse("[look]\naccent = \"windows\"\n").look.accent, "windows");
    }
    #[test]
    fn islands_change_places() {
        use Island::*;
        let mut b = Bar { order: vec![Tray, Status, Pill, Apps, News], tray_pins: vec![], ..Default::default() };
        b.step(News, false);
        assert_eq!(b.visible(), [Status, Pill, News, Apps]);
        b.step(Status, true);
        assert_eq!(b.visible(), [Pill, Status, News, Apps]);
        b.step(News, true);
        assert_eq!(b.visible(), [Pill, Status, Apps, News]);
        let same = b.order.clone();
        // At the ends, and for one that is not there, nothing happens.
        b.step(News, true);
        b.step(Pill, false);
        b.step(Cpu, true);
        b.put_before(Cpu, Some(Pill));
        b.put_before(Pill, Some(Pill));
        assert_eq!(b.order, same);
        b.put_before(Pill, None);
        assert_eq!(b.order.last(), Some(&Pill));
        assert_eq!(b.order.len(), 5);
    }
    #[test]
    fn the_shadow_stays_until_it_is_turned_down() {
        let shadow = |s: &str| Config::parse(s).look.shadow;
        assert_eq!((shadow(""), shadow("[look]\ntint = 0.5\n")), (1.0, 1.0));
        assert_eq!((shadow("[look]\nshadow = 0.0\n"), shadow("[look]\nshadow = 0\n")), (0.0, 0.0));
        assert_eq!([shadow("[look]\nshadow = -1.0\n"), shadow("[look]\nshadow = 7.0\n"), shadow("[look]\nshadow = nan\n")], [0.0, 1.0, 1.0]);
    }
}
