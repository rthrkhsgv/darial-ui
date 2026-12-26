//! English is the source language; the key is the English text itself.
use std::collections::HashMap;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::OnceLock;

/// A language the interface can speak.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Tongue {
    #[default]
    En,
    Pl,
    Ru,
}

static TONGUE: AtomicU8 = AtomicU8::new(Tongue::En as u8);

pub fn speak(t: Tongue) {
    TONGUE.store(t as u8, Ordering::Relaxed);
}
pub fn tongue() -> Tongue {
    match TONGUE.load(Ordering::Relaxed) {
        1 => Tongue::Pl,
        2 => Tongue::Ru,
        _ => Tongue::En,
    }
}
/// `1,5` rather than `1.5`.
pub fn decimal(s: String) -> String {
    if tongue() == Tongue::En {
        s
    } else {
        s.replace('.', ",")
    }
}

/// Short units, which Russian writes in its own letters: `h` is `ч`, `GB` is `ГБ`.
pub fn unit(en: &'static str) -> &'static str {
    if tongue() != Tongue::Ru {
        return en;
    }
    match en {
        "s" => "с",
        "m" => "м",
        "h" => "ч",
        "d" => "д",
        "min" => "мин",
        "km/h" => "км/ч",
        "KB" => "КБ",
        "MB" => "МБ",
        "GB" => "ГБ",
        "TB" => "ТБ",
        _ => en,
    }
}

type Table = HashMap<&'static str, &'static str>;

fn table(t: Tongue) -> Option<&'static Table> {
    static PL: OnceLock<Table> = OnceLock::new();
    static RU: OnceLock<Table> = OnceLock::new();
    let read = |s: &'static str| s.lines().filter_map(|l| l.split_once(" = ")).collect();
    match t {
        Tongue::En => None,
        Tongue::Pl => Some(PL.get_or_init(|| read(include_str!("pl.txt")))),
        Tongue::Ru => Some(RU.get_or_init(|| read(include_str!("ru.txt")))),
    }
}

pub fn tr(en: &'static str) -> &'static str {
    table(tongue()).and_then(|t| t.get(en).copied()).unwrap_or(en)
}
/// Every language has this text.
pub fn known(en: &str) -> bool {
    [Tongue::Pl, Tongue::Ru].into_iter().filter_map(table).all(|t| t.contains_key(en))
}

/// `n` of something, with Polish and Russian plural forms:
/// `plural(5, "app", "apps", ["aplikacja", "aplikacje", "aplikacji"], ["приложение", "приложения", "приложений"])`.
pub fn plural(n: u64, one: &str, many: &str, pl: [&str; 3], ru: [&str; 3]) -> String {
    let few = matches!(n % 10, 2..=4) && !matches!(n % 100, 12..=14);
    let word = match tongue() {
        Tongue::En if n == 1 => one,
        Tongue::En => many,
        Tongue::Pl if n == 1 => pl[0],
        Tongue::Pl => pl[if few { 1 } else { 2 }],
        // 1, 21, 101, but not 11.
        Tongue::Ru if n % 10 == 1 && n % 100 != 11 => ru[0],
        Tongue::Ru => ru[if few { 1 } else { 2 }],
    };
    format!("{n} {word}")
}

const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const MONTHS_PL: [&str; 12] = ["stycznia", "lutego", "marca", "kwietnia", "maja", "czerwca", "lipca", "sierpnia", "września", "października", "listopada", "grudnia"];
const MONTHS_PL_NOM: [&str; 12] = ["Styczeń", "Luty", "Marzec", "Kwiecień", "Maj", "Czerwiec", "Lipiec", "Sierpień", "Wrzesień", "Październik", "Listopad", "Grudzień"];
const DAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
const DAYS_PL: [&str; 7] = ["poniedziałek", "wtorek", "środa", "czwartek", "piątek", "sobota", "niedziela"];
const SHORT_PL: [&str; 7] = ["pon.", "wt.", "śr.", "czw.", "pt.", "sob.", "niedz."];
const MONTHS_RU: [&str; 12] = ["января", "февраля", "марта", "апреля", "мая", "июня", "июля", "августа", "сентября", "октября", "ноября", "декабря"];
const MONTHS_RU_NOM: [&str; 12] = ["Январь", "Февраль", "Март", "Апрель", "Май", "Июнь", "Июль", "Август", "Сентябрь", "Октябрь", "Ноябрь", "Декабрь"];
const DAYS_RU: [&str; 7] = ["понедельник", "вторник", "среда", "четверг", "пятница", "суббота", "воскресенье"];
const SHORT_RU: [&str; 7] = ["пн", "вт", "ср", "чт", "пт", "сб", "вс"];

pub fn weekday(w: usize) -> &'static str {
    match tongue() {
        Tongue::En => DAYS[w % 7],
        Tongue::Pl => DAYS_PL[w % 7],
        Tongue::Ru => DAYS_RU[w % 7],
    }
}
pub fn weekday_short(w: usize) -> &'static str {
    match tongue() {
        Tongue::En => &DAYS[w % 7][..3],
        Tongue::Pl => SHORT_PL[w % 7],
        Tongue::Ru => SHORT_RU[w % 7],
    }
}
pub fn month(m: u8) -> &'static str {
    let i = (m.max(1) as usize - 1) % 12;
    match tongue() {
        Tongue::En => MONTHS[i],
        Tongue::Pl => MONTHS_PL_NOM[i],
        Tongue::Ru => MONTHS_RU_NOM[i],
    }
}
/// Polish and Russian names of days are written small, but not at the beginning of a line.
pub fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str())
}
/// `Thursday, December 24` / `czwartek, 24 grudnia` / `четверг, 24 декабря`.
pub fn long_date(d: crate::date::Date) -> String {
    let i = (d.m.max(1) as usize - 1) % 12;
    let day = weekday(d.weekday());
    match tongue() {
        Tongue::En => format!("{day}, {} {}", MONTHS[i], d.d),
        Tongue::Pl => format!("{day}, {} {}", d.d, MONTHS_PL[i]),
        Tongue::Ru => format!("{day}, {} {}", d.d, MONTHS_RU[i]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn plurals_and_dates() {
        let p = ["plik", "pliki", "plików"];
        let f = |n| plural(n, "file", "files", p, ["файл", "файла", "файлов"]);
        assert_eq!((f(1), f(2)), ("1 file".into(), "2 files".into()));
        speak(Tongue::Pl);
        assert_eq!((0..7).map(|d| capital(weekday(d))).collect::<String>(), "PoniedziałekWtorekŚrodaCzwartekPiątekSobotaNiedziela");
        assert_eq!([f(1), f(3), f(5), f(12), f(22)], ["1 plik", "3 pliki", "5 plików", "12 plików", "22 pliki"].map(String::from));
        assert_eq!(long_date(crate::date::Date::new(2026, 12, 24)), "czwartek, 24 grudnia");
        speak(Tongue::Ru);
        assert_eq!([f(1), f(3), f(5), f(11), f(14), f(21), f(111)], ["1 файл", "3 файла", "5 файлов", "11 файлов", "14 файлов", "21 файл", "111 файлов"].map(String::from));
        assert_eq!(long_date(crate::date::Date::new(2026, 12, 24)), "четверг, 24 декабря");
        assert_eq!((tr("Settings"), decimal("1.5".into()), unit("GB")), ("Настройки", "1,5".into(), "ГБ"));
        speak(Tongue::En);
        assert_eq!(long_date(crate::date::Date::new(2026, 12, 24)), "Thursday, December 24");
    }
    /// A misspelt key would never be found, and a lost `{}` would lose a name.
    #[test]
    fn languages_have_the_same_texts() {
        let (pl, ru) = (table(Tongue::Pl).unwrap(), table(Tongue::Ru).unwrap());
        assert!(pl.len() > 450);
        let odd: Vec<_> = pl.keys().filter(|k| !ru.contains_key(*k)).chain(ru.keys().filter(|k| !pl.contains_key(*k))).collect();
        assert!(odd.is_empty(), "{odd:?}");
        for (en, t) in ru {
            assert_eq!(en.matches("{}").count(), t.matches("{}").count(), "{en}");
            assert!(!t.trim().is_empty(), "{en}");
        }
    }
}
