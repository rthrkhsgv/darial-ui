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
/// Погода сразу во всех местах, по ключу города.
pub fn air(all: &[City]) -> Vec<(String, Air)> {
    if all.is_empty() {
        return vec![];
    }
    let list = |f: fn(&City) -> f32| all.iter().map(|c| format!("{:.2}", f(c))).collect::<Vec<_>>().join(",");
    let url = format!("https://api.open-meteo.com/v1/forecast?latitude={}&longitude={}&current=temperature_2m,weather_code,is_day&timezone=auto", list(|c| c.lat), list(|c| c.lon));
    let got = get(&url).map(|s| parse_air(&s)).unwrap_or_default();
    all.iter().zip(got).filter_map(|(c, a)| Some((c.key(), a?))).collect()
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
/// Ответ сервера как есть и разобранный.
pub fn ahead(c: &City) -> Option<(String, Ahead)> {
    let what = "hourly=temperature_2m,weather_code,is_day&daily=weather_code,temperature_2m_max,temperature_2m_min&forecast_days=8&timezone=auto";
    let text = get(&format!("https://api.open-meteo.com/v1/forecast?latitude={:.2}&longitude={:.2}&{what}", c.lat, c.lon))?;
    parse_ahead(&text).map(|a| (text, a))
}
pub fn parse_ahead(s: &str) -> Option<Ahead> {
    let v: Value = serde_json::from_str(s).ok()?;
    let hour = |n: usize, t: &Value| {
        let (h, t) = (&v["hourly"], t.as_str()?);
        let o: i64 = t.get(11..13)?.parse().ok()?;
        Some(Hour { at: Day::parse(t)?.number() * 86400 + o * 3600, temp: h["temperature_2m"][n].as_f64()? as f32, code: h["weather_code"][n].as_i64()?, day: h["is_day"][n].as_i64()? == 1 })
    };
    let date = |n: usize, t: &Value| {
        let d = &v["daily"];
        Some(Date { day: Day::parse(t.as_str()?)?, code: d["weather_code"][n].as_i64()?, high: d["temperature_2m_max"][n].as_f64()? as f32, low: d["temperature_2m_min"][n].as_f64()? as f32 })
    };
    let list = |k: &str| v[k]["time"].as_array().into_iter().flatten().enumerate();
    let a = Ahead { hours: list("hourly").filter_map(|(n, t)| hour(n, t)).collect(), days: list("daily").filter_map(|(n, t)| date(n, t)).collect() };
    (!a.days.is_empty()).then_some(a)
}
fn parse_air(s: &str) -> Vec<Option<Air>> {
    let v: Value = serde_json::from_str(s).unwrap_or_default();
    let one = |v: &Value| {
        let c = &v["current"];
        Some(Air { temp: c["temperature_2m"].as_f64()? as f32, code: c["weather_code"].as_i64()?, day: c["is_day"].as_i64() == Some(1), offset: v["utc_offset_seconds"].as_i64().unwrap_or(0) })
    };
    // Для одного места сервер отвечает без списка.
    v.as_array().map_or_else(|| vec![one(&v)], |a| a.iter().map(one).collect())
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
    fn answers_are_read() {
        let one = r#"{"utc_offset_seconds":10800,"current":{"temperature_2m":-3.4,"weather_code":71,"is_day":0}}"#;
        let want = Air { temp: -3.4, code: 71, day: false, offset: 10800 };
        assert_eq!(parse_air(one), [Some(want)]);
        assert_eq!(parse_air(&format!("[{one},{{}}]")), [Some(want), None]);
        assert!(parse_air("нет").iter().all(Option::is_none));
        let c = parse_search(r#"{"results":[{"name":"Владикавказ","latitude":43.0367,"longitude":44.66778,"timezone":"Europe/Moscow","country":"Россия"}]}"#);
        assert_eq!((c[0].name.as_str(), City::load(&c[0].save()).unwrap().zone.as_str()), ("Владикавказ", "Europe/Moscow"));
        assert!(parse_search("{}").is_empty());
        let a = parse_ahead(r#"{"hourly":{"time":["2026-12-27T00:00","2026-12-27T01:00"],"temperature_2m":[1.5,null],"weather_code":[3,3],"is_day":[0,0]},"daily":{"time":["2026-12-27"],"weather_code":[71],"temperature_2m_max":[2.0],"temperature_2m_min":[-4.1]}}"#).unwrap();
        assert_eq!((a.hours.len(), a.hours[0].at, a.days[0].low), (1, 20814 * 86400, -4.1));
        assert!(parse_ahead("{}").is_none() && parse_ahead("").is_none());
    }
}
