//! Что части на рабочем столе берут у самой программы: язык, сеть, шрифт. Программа кладёт это сюда до запуска.
use std::sync::OnceLock;

pub struct Help {
    /// Перевод английской строки.
    pub tr: fn(&'static str) -> &'static str,
    /// Код языка: `ru`, `en`, `zh-cn`.
    pub code: fn() -> &'static str,
    /// «Январь 2027» по году и месяцу 1–12.
    pub month_year: fn(i32, u8) -> String,
    /// «среда, 3 марта».
    pub long_date: fn(i32, u8, u8) -> String,
    /// «пн» по номеру дня, 0 — понедельник.
    pub weekday_short: fn(usize) -> &'static str,
    /// `plural(3, "day", "days")`.
    pub plural: fn(u64, &str, &str) -> String,
    /// «6ч 30м» из секунд.
    pub span: fn(i64) -> String,
    /// Документ из сети.
    pub get: fn(&str) -> Option<String>,
    /// Погода в местах: широта, долгота, часовой пояс. Долго.
    pub weather: fn(&[(f64, f64, String)]) -> Vec<Option<crate::Local>>,
    /// Попросить погоду города из настроек: её знает панель, и она пришлёт её сама.
    pub town: fn(),
    /// Послать напоминание в Telegram, если он подключён. Долго.
    pub tell: fn(&str) -> bool,
    /// Вечером присылать, что будет завтра.
    pub digest: bool,
    /// Показать или убрать планету.
    pub world: fn(),
    /// Крутить ли планете самой: включить или выключить.
    pub turn: fn(),
    /// Жидкое стекло и насколько оно затемнено.
    pub liquid: Option<f32>,
    /// Планета крутится сама.
    pub turns: bool,
    /// Градусов в секунду.
    pub speed: f32,
    /// Файл шрифта, выбранного в настройках.
    pub font: Option<std::path::PathBuf>,
    /// Время в виде 3:05 PM.
    pub half: bool,
    /// Градусы Фаренгейта.
    pub fahrenheit: bool,
    /// Место погоды из настроек: название, широта, долгота.
    pub home: Option<(String, f32, f32)>,
}
static HELP: OnceLock<Help> = OnceLock::new();
pub fn help(h: Help) {
    crate::sheet::set_liquid(h.liquid);
    crate::TURNS.store(h.turns, std::sync::atomic::Ordering::Relaxed);
    crate::SPEED.store((h.speed * 10.0) as u32, std::sync::atomic::Ordering::Relaxed);
    let _ = HELP.set(h);
}
pub(crate) fn from() -> Option<&'static Help> {
    HELP.get()
}
pub(crate) fn tr(s: &'static str) -> &'static str {
    from().map_or(s, |h| (h.tr)(s))
}
pub(crate) fn code() -> &'static str {
    from().map_or("ru", |h| (h.code)())
}
pub(crate) fn get(url: &str) -> Option<String> {
    (from()?.get)(url)
}
/// Не ждать, пока дойдёт.
pub(crate) fn tell(text: String) {
    if let Some(h) = from() {
        std::thread::spawn(move || (h.tell)(&text));
    }
}
pub(crate) fn plural(n: u64, one: &str, many: &str) -> String {
    from().map_or_else(|| format!("{n} {}", if n == 1 { one } else { many }), |h| (h.plural)(n, one, many))
}
pub(crate) fn span(secs: i64) -> String {
    let s = from().map_or_else(|| format!("{}:{:02}", secs / 3600, secs / 60 % 60), |h| (h.span)(secs));
    // «2ч 0м» — просто «2ч».
    match s.split_once(' ') {
        Some((h, _)) if secs % 3600 == 0 => h.into(),
        _ => s,
    }
}
/// «15:04» или «3:04 PM».
pub(crate) fn clock(h: u32, m: u32) -> String {
    if from().is_some_and(|h| h.half) {
        format!("{}:{m:02} {}", (h + 11) % 12 + 1, if h < 12 { "AM" } else { "PM" })
    } else {
        format!("{h:02}:{m:02}")
    }
}
/// Для адреса в сети.
pub(crate) fn quote(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}
pub(crate) fn month_year(y: i32, m: u8) -> String {
    from().map_or_else(|| format!("{m:02}.{y}"), |h| (h.month_year)(y, m))
}
pub(crate) fn long_date(y: i32, m: u8, d: u8) -> String {
    from().map_or_else(|| format!("{d:02}.{m:02}.{y}"), |h| (h.long_date)(y, m, d))
}
pub(crate) fn weekday_short(n: usize) -> &'static str {
    from().map_or(["mo", "tu", "we", "th", "fr", "sa", "su"][n % 7], |h| (h.weekday_short)(n))
}
