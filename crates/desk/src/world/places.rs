//! Города: свои четыре сотни и любые другие из сети. Время и погода в них.
use crate::days::{offset, Day};
use crate::globe::{dot3, vec};
use crate::say::{code, get, quote};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::OnceLock;

#[derive(Clone, Debug, PartialEq)]
pub struct City {
    pub name: String,
    pub country: String,
    /// Часовой пояс по-международному: `Europe/Moscow`.
    pub zone: String,
    pub lat: f32,
    pub lon: f32,
    pub known: bool,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Air {
    pub temp: f32,
    pub code: i64,
    pub day: bool,
    /// Сдвиг от Гринвича, который назвал сервер погоды.
    pub offset: i64,
}

fn column(head: &str) -> usize {
    let c = code();
    head.trim_start_matches('@').split('\t').position(|h| h == c).unwrap_or(0)
}
fn named(cells: &[&str], n: usize) -> String {
    cells.get(n).filter(|s| !s.is_empty()).or(cells.first()).map_or(String::new(), |s| s.to_string())
}
pub fn countries() -> &'static HashMap<&'static str, String> {
    static C: OnceLock<HashMap<&'static str, String>> = OnceLock::new();
    C.get_or_init(|| {
        let all = include_str!("../../data/countries.txt");
        let n = column(all.lines().next().unwrap_or(""));
        all.lines()
            .skip(1)
            .filter_map(|l| {
                let c: Vec<_> = l.split('\t').collect();
                Some((*c.first()?, named(&c[1..], n)))
            })
            .collect()
    })
}
pub fn cities() -> &'static [City] {
    static C: OnceLock<Vec<City>> = OnceLock::new();
    C.get_or_init(|| {
        let all = include_str!("../../data/cities.txt");
        let n = column(all.lines().next().unwrap_or(""));
        all.lines()
            .skip(1)
            .filter_map(|l| {
                let c: Vec<_> = l.split('\t').collect();
                Some(City {
                    name: named(c.get(5..)?, n),
                    country: countries().get(c[1]).cloned().unwrap_or_default(),
                    zone: c[0].into(),
                    lat: c[2].parse().ok()?,
                    lon: c[3].parse().ok()?,
                    known: c[4] == "1",
                })
            })
            .collect()
    })
}
fn zone(name: &str) -> Option<&'static str> {
    static Z: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    Z.get_or_init(|| include_str!("../../data/zones.txt").lines().filter_map(|l| l.split_once('\t')).collect()).get(name).copied()
}

impl City {
    pub fn shift(&self, unix: i64, air: Option<&Air>) -> i64 {
        zone(&self.zone).map(|z| offset(z, unix)).or(air.map(|a| a.offset)).unwrap_or(0)
    }
    pub fn same(&self, o: &City) -> bool {
        (self.lat - o.lat).abs() < 0.12 && (self.lon - o.lon).abs() < 0.12
    }
    /// Сдвиги меняются редко, а координаты никогда, поэтому они и есть имя города.
    pub fn key(&self) -> String {
        format!("{:.2},{:.2}", self.lat, self.lon)
    }
    pub fn save(&self) -> Value {
        json!({ "name": self.name, "country": self.country, "zone": self.zone, "lat": self.lat, "lon": self.lon })
    }
    pub fn load(v: &Value) -> Option<City> {
        let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
        let c = City { name: s("name"), country: s("country"), zone: s("zone"), lat: v["lat"].as_f64()? as f32, lon: v["lon"].as_f64()? as f32, known: true };
        // Язык мог смениться: у своих городов имя берётся заново.
        Some(cities().iter().find(|o| o.same(&c)).cloned().unwrap_or(c)).filter(|c| !c.name.is_empty())
    }
}

/// Ближайший город к точке на шаре; известные города перевешивают соседей.
/// Seconds that the clocks at a place are ahead of Greenwich. Without the name of a time zone, those of the nearest city.
pub fn shift(name: &str, lat: f64, lon: f64, unix: i64) -> i64 {
    let near = || nearest(vec(lon as f32, lat as f32)).and_then(|c| zone(&c.zone));
    zone(name).or_else(near).map_or((lon / 15.0).round() as i64 * 3600, |z| offset(z, unix))
}
pub fn nearest(v: [f32; 3]) -> Option<&'static City> {
    let far = |c: &City| dot3(v, vec(c.lon, c.lat)).clamp(-1.0, 1.0).acos().to_degrees() - if c.known { 1.6 } else { 0.0 };
    cities().iter().min_by(|a, b| far(a).total_cmp(&far(b)))
}

fn plain(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| match c {
            'ё' => 'е',
            'é' | 'è' | 'ê' => 'e',
            'á' | 'ã' | 'â' => 'a',
            'ó' | 'õ' | 'ö' => 'o',
            'í' => 'i',
            'ú' | 'ü' => 'u',
            'ç' => 'c',
            '-' => ' ',
            c => c,
        })
        .collect()
}
/// Свои города по началу слова на любом языке.
pub fn find(q: &str) -> Vec<City> {
    let q = plain(q.trim());
    if q.is_empty() {
        return vec![];
    }
    let rows = include_str!("../../data/cities.txt").lines().skip(1);
    let mut out: Vec<(u8, &City)> = rows
        .zip(cities())
        .filter_map(|(l, c)| {
            let best = l
                .split('\t')
                .skip(5)
                .filter(|n| !n.is_empty())
                .map(plain)
                .filter_map(|n| {
                    if n == q {
                        Some(0)
                    } else if n.starts_with(&q) {
                        Some(1)
                    } else if n.split(' ').any(|w| w.starts_with(&q)) {
                        Some(2)
                    } else {
                        None
                    }
                })
                .min()?;
            Some((best * 2 + !c.known as u8, c))
        })
        .collect();
    out.sort_by_key(|o| o.0);
    out.into_iter().map(|o| o.1.clone()).take(6).collect()
}
/// Любой город мира.
pub fn ask(q: &str) -> Vec<City> {
    let lang = code().split('-').next().unwrap_or("en");
    let url = format!("https://geocoding-api.open-meteo.com/v1/search?count=8&language={lang}&format=json&name={}", quote(q.trim()));
    get(&url).map(|s| parse_search(&s)).unwrap_or_default()
}
fn parse_search(s: &str) -> Vec<City> {
    let v: Value = serde_json::from_str(s).unwrap_or_default();
    v["results"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| {
            let c = City {
                name: r["name"].as_str()?.into(),
                country: r["country"].as_str().or(r["admin1"].as_str()).unwrap_or("").into(),
                zone: r["timezone"].as_str()?.into(),
                lat: r["latitude"].as_f64()? as f32,
                lon: r["longitude"].as_f64()? as f32,
                known: false,
            };
            Some(c)
        })
        .collect()
}
/// Погода во всех местах, по ключу города. Кому верить, решает программа: так же, как для города из настроек.
pub fn local(all: &[City]) -> Vec<(String, Local)> {
    let Some(h) = crate::say::from().filter(|_| !all.is_empty()) else { return vec![] };
    let list: Vec<_> = all.iter().map(|c| (c.lat as f64, c.lon as f64, c.zone.clone())).collect();
    all.iter().zip((h.weather)(&list)).filter_map(|(c, w)| Some((c.key(), w?))).collect()
}
/// Час вперёд, по часам самого города.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hour {
    /// Секунды от 1970 года по местному времени.
    pub at: i64,
    pub temp: f32,
    pub code: i64,
    pub day: bool,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Date {
    pub day: Day,
    pub code: i64,
    pub high: f32,
    pub low: f32,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ahead {
    pub hours: Vec<Hour>,
    pub days: Vec<Date>,
}
/// Всё о погоде в одном городе и когда это стало известно.
#[derive(Clone, Debug, PartialEq)]
pub struct Local {
    pub at: i64,
    pub air: Air,
    pub ahead: Ahead,
}
impl Local {
    pub fn save(&self) -> Value {
        let a = &self.air;
        json!({
            "at": self.at,
            "air": [a.temp, a.code, a.day, a.offset],
            "hours": self.ahead.hours.iter().map(|h| json!([h.at, h.temp, h.code, h.day])).collect::<Vec<_>>(),
            "days": self.ahead.days.iter().map(|d| json!([d.day.number(), d.code, d.high, d.low])).collect::<Vec<_>>(),
        })
    }
    pub fn load(v: &Value) -> Option<Local> {
        let a = &v["air"];
        let list = |k: &str| v[k].as_array().into_iter().flatten();
        Some(Local {
            at: v["at"].as_i64()?,
            air: Air { temp: a[0].as_f64()? as f32, code: a[1].as_i64()?, day: a[2].as_bool()?, offset: a[3].as_i64()? },
            ahead: Ahead {
                hours: list("hours").filter_map(|h| Some(Hour { at: h[0].as_i64()?, temp: h[1].as_f64()? as f32, code: h[2].as_i64()?, day: h[3].as_bool()? })).collect(),
                days: list("days")
                    .filter_map(|d| Some(Date { day: Day::of(d[0].as_i64().filter(|n| n.abs() < 100_000)?), code: d[1].as_i64()?, high: d[2].as_f64()? as f32, low: d[3].as_f64()? as f32 }))
                    .collect(),
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_city_has_a_time() {
        assert!(cities().len() > 400);
        for c in cities() {
            assert!(zone(&c.zone).is_some() && !c.name.is_empty(), "{c:?}");
        }
    }
    #[test]
    fn cities_are_found_in_any_language() {
        for q in ["Токио", "tokyo", "東京", "ток"] {
            assert_eq!(find(q).first().map(|c| c.zone.as_str()), Some("Asia/Tokyo"), "{q}");
        }
        assert!(find("нью").iter().any(|c| c.zone == "America/New_York"));
        assert!(find("").is_empty());
    }
    #[test]
    fn a_touch_finds_a_city() {
        assert_eq!(nearest(vec(37.0, 55.0)).unwrap().zone, "Europe/Moscow");
        assert_eq!(nearest(vec(-0.5, 51.0)).unwrap().zone, "Europe/London");
        // Vladikavkaz, and Zurich in summer.
        assert_eq!((shift("", 43.02, 44.68, 1_798_445_400), shift("Europe/Zurich", 0.0, 0.0, 1_782_900_000)), (10800, 7200));
    }
    #[test]
    fn weather_travels_as_text() {
        let day = Day::new(2026, 12, 28);
        let w = Local {
            at: 1_798_451_340,
            air: Air { temp: -3.5, code: 71, day: false, offset: 10800 },
            ahead: Ahead { hours: vec![Hour { at: day.number() * 86400, temp: 1.5, code: 3, day: true }], days: vec![Date { day, code: 45, high: 2.0, low: -4.5 }] },
        };
        assert_eq!(Local::load(&serde_json::from_str(&w.save().to_string()).unwrap()), Some(w));
        // Так она хранилась раньше.
        assert!(Local::load(&json!([1.0, 3, true, 0])).is_none() && Local::load(&json!({ "at": 1, "air": [1.0] })).is_none());
    }
}
