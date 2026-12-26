//! Праздники и выходные: из сети, а для России есть и свои, на случай без неё.
use crate::days::{length, orthodox_easter, Day};
use crate::{host, say};
use serde_json::{json, Value};
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq)]
pub struct Feast {
    pub day: Day,
    pub name: String,
    /// Нерабочий.
    pub off: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Work {
    Work,
    Off,
    /// Рабочий, но на час короче.
    Short,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Year {
    pub feasts: Vec<Feast>,
    /// По букве на день года: 0 — рабочий, 1 — выходной, 2 — короткий.
    pub work: String,
}
impl Year {
    pub fn work(&self, d: Day) -> Work {
        match self.work.as_bytes().get(d.of_year() as usize - 1) {
            Some(b'1') => Work::Off,
            Some(b'2') => Work::Short,
            Some(_) => Work::Work,
            None if d.weekday() > 4 || self.feasts.iter().any(|f| f.day == d && f.off) => Work::Off,
            None => Work::Work,
        }
    }
}

fn nth(y: i32, m: u8, weekday: usize, n: i64) -> Day {
    let first = Day::new(y, m, 1);
    first.plus((weekday as i64 - first.weekday() as i64).rem_euclid(7) + (n - 1) * 7)
}
fn last(y: i32, m: u8, weekday: usize) -> Day {
    let end = Day::new(y, m, length(y, m));
    end.plus(-(end.weekday() as i64 - weekday as i64).rem_euclid(7))
}
/// Россия: нерабочие дни по Трудовому кодексу и известные даты.
fn russia(y: i32) -> Vec<Feast> {
    let ru = say::code() == "ru" || say::code() == "os";
    let mut out: Vec<Feast> = vec![];
    let mut put = |day: Day, a: &str, b: &str, off: bool| out.push(Feast { day, name: if ru { a } else { b }.into(), off });
    for d in 1..=8 {
        let (a, b) = match d {
            1 => ("Новый год", "New Year"),
            7 => ("Рождество Христово", "Orthodox Christmas"),
            _ => ("Новогодние каникулы", "New Year holidays"),
        };
        put(Day::new(y, 1, d), a, b, true);
    }
    for (m, d, a, b, off) in [
        (1, 14, "Старый Новый год", "Old New Year", false),
        (1, 25, "Татьянин день, день студента", "Students' Day", false),
        (2, 14, "День святого Валентина", "Valentine's Day", false),
        (2, 23, "День защитника Отечества", "Defender of the Fatherland Day", true),
        (3, 8, "Международный женский день", "International Women's Day", true),
        (4, 1, "День смеха", "April Fools' Day", false),
        (4, 12, "День космонавтики", "Cosmonautics Day", false),
        (5, 1, "Праздник Весны и Труда", "Spring and Labour Day", true),
        (5, 9, "День Победы", "Victory Day", true),
        (6, 1, "День защиты детей", "Children's Day", false),
        (6, 12, "День России", "Russia Day", true),
        (6, 22, "День памяти и скорби", "Day of Remembrance and Sorrow", false),
        (7, 8, "День семьи, любви и верности", "Family Day", false),
        (8, 22, "День Государственного флага", "Flag Day", false),
        (9, 1, "День знаний", "Knowledge Day", false),
        (10, 5, "День учителя", "Teachers' Day", false),
        (11, 4, "День народного единства", "Unity Day", true),
        (12, 31, "Канун Нового года", "New Year's Eve", false),
    ] {
        put(Day::new(y, m, d), a, b, off);
    }
    put(orthodox_easter(y), "Пасха", "Orthodox Easter", false);
    put(nth(y, 10, 6, 3), "День отца в России", "Father's Day", false);
    put(last(y, 11, 6), "День матери", "Mother's Day", false);
    out
}
/// Северная Осетия.
pub fn ossetia(y: i32) -> Vec<Feast> {
    let ru = say::code() == "ru" || say::code() == "os";
    let f = |day, a: &str, b: &str| Feast { day, name: if ru { a } else { b }.into(), off: false };
    let mut out = vec![
        f(Day::new(y, 1, 14), "Ног бон", "Nog Bon, Ossetian New Year"),
        f(Day::new(y, 5, 15), "День осетинского языка и литературы", "Day of the Ossetian language"),
        f(Day::new(y, 10, 15), "День рождения Коста Хетагурова", "Birthday of Kosta Khetagurov"),
    ];
    let start = nth(y, 11, 6, 3);
    out.extend((0..8).map(|n| f(start.plus(n), "Джеоргуыба", "Dzheorguyba")));
    out
}
/// Что известно и без сети.
pub fn known(cc: &str, y: i32) -> Year {
    if cc != "RU" {
        return Year::default();
    }
    // Переносы 2027 года по постановлению правительства; другие годы приходят из сети.
    let mut y27 = String::new();
    if y == 2027 {
        let feasts = russia(y);
        let mut d = Day::new(y, 1, 1);
        while d.y == y {
            let off = match (d.m, d.d) {
                (2, 20) => false,
                (2, 22) | (11, 5) | (12, 31) => true,
                _ => d.weekday() > 4 || feasts.iter().any(|f| f.off && f.day == d) || d.weekday() == 0 && feasts.iter().any(|f| f.off && f.day.m > 1 && (f.day == d.plus(-1) || f.day == d.plus(-2))),
            };
            y27.push(if off { '1' } else { '0' });
            d = d.plus(1);
        }
    }
    Year { feasts: russia(y), work: y27 }
}
fn parse(json: &str) -> Vec<Feast> {
    let v: Value = serde_json::from_str(json).unwrap_or_default();
    let en = say::code() == "en";
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|f| {
            let everywhere = f["global"].as_bool().unwrap_or(true);
            Some(Feast {
                day: Day::parse(f["date"].as_str()?)?,
                name: f[if en { "name" } else { "localName" }].as_str()?.into(),
                off: everywhere && f["types"].as_array().is_none_or(|t| t.iter().any(|t| t == "Public")),
            })
        })
        .collect()
}
/// Спросить сеть. Долго, поэтому не в окне.
pub fn ask(cc: &str, y: i32) -> Option<Year> {
    let mut out = known(cc, y);
    let mut any = false;
    if cc != "RU" {
        let l = say::get(&format!("https://date.nager.at/api/v3/PublicHolidays/{y}/{cc}")).map(|s| parse(&s)).unwrap_or_default();
        any |= !l.is_empty();
        out.feasts = l;
    }
    if matches!(cc, "RU" | "KZ" | "BY") {
        let days = if crate::days::leap(y) { 366 } else { 365 };
        if let Some(s) = say::get(&format!("https://isdayoff.ru/api/getdata?year={y}&cc={}&pre=1", cc.to_lowercase())).filter(|s| s.len() == days && s.bytes().all(|b| b.is_ascii_digit())) {
            out.work = s;
            any = true;
        }
    }
    any.then_some(out)
}

const FILE: &str = "holidays.json";
pub fn remembered() -> HashMap<(String, i32), (Year, i64)> {
    let v: Value = host::read(FILE).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    v.as_array()
        .into_iter()
        .flatten()
        .filter(|y| y["language"] == say::code())
        .filter_map(|y| {
            let feasts = y["feasts"].as_array()?.iter().filter_map(|f| Some(Feast { day: Day::parse(f[0].as_str()?)?, name: f[1].as_str()?.into(), off: f[2].as_bool()? })).collect();
            Some(((y["country"].as_str()?.to_string(), y["year"].as_i64()? as i32), (Year { feasts, work: y["work"].as_str()?.into() }, y["at"].as_i64()?)))
        })
        .collect()
}
pub fn remember(all: &HashMap<(String, i32), (Year, i64)>) {
    let v: Vec<Value> = all.iter().map(|((c, y), (l, at))| json!({ "language": say::code(), "country": c, "year": y, "at": at, "work": l.work, "feasts": l.feasts.iter().map(|f| json!([f.day.iso(), f.name, f.off])).collect::<Vec<_>>() })).collect();
    host::write(FILE, &Value::from(v).to_string());
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn russian_days_off() {
        let y = known("RU", 2027);
        assert_eq!(y.work.len(), 365);
        let off = |m, d| y.work(Day::new(2027, m, d));
        for (m, d) in [(1, 1), (1, 8), (2, 22), (2, 23), (3, 8), (5, 3), (5, 10), (6, 14), (11, 4), (11, 5), (12, 31)] {
            assert_eq!(off(m, d), Work::Off, "{d}.{m}");
        }
        for (m, d) in [(1, 11), (2, 20), (12, 30)] {
            assert_eq!(off(m, d), Work::Work, "{d}.{m}");
        }
        // Без сети в других странах выходные — просто выходные.
        assert_eq!((known("DE", 2027).work(Day::new(2027, 1, 2)), known("DE", 2027).work(Day::new(2027, 1, 4))), (Work::Off, Work::Work));
    }
    #[test]
    fn moving_feasts() {
        let day = |v: Vec<Feast>, n: &str| v.into_iter().find(|f| f.name.contains(n)).map(|f| f.day);
        assert_eq!(day(ossetia(2024), "Джеоргуыба"), Some(Day::new(2024, 11, 17)));
        assert_eq!(day(ossetia(2023), "Джеоргуыба"), Some(Day::new(2023, 11, 19)));
        assert_eq!(day(russia(2026), "День матери"), Some(Day::new(2026, 11, 29)));
        assert_eq!(day(russia(2026), "отца в России"), Some(Day::new(2026, 10, 18)));
    }
    #[test]
    fn answers_are_read() {
        let l = parse(
            r#"[{"date":"2027-01-01","localName":"Neujahr","name":"New Year's Day","global":true,"types":["Public"]},{"date":"2027-01-06","localName":"Heilige Drei Könige","name":"Epiphany","global":false,"types":["Public"]}]"#,
        );
        assert_eq!((l.len(), l[0].name.as_str(), l[0].off, l[1].off), (2, "Neujahr", true, false));
        assert!(parse("").is_empty());
    }
}
