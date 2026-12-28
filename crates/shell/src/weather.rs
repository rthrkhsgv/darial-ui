//! The weather from all who know it: Open-Meteo, Yr of the Norwegian Meteorological Institute, and Yandex with a key of the
//! user's own. Which of them is believed follows from what an airport nearby measures, see `smooth_core::judge`.
use crate::jobs::{Link, Msg};
use crate::telegram::crypt;
use serde_json::{json, Value};
use smooth_core::config::Config;
use smooth_core::date::Date;
use smooth_core::feeds::{self, Sky, Town, Weather};
use smooth_core::forecast::{self, Budget, Origin};
use smooth_core::i18n::tr;
use smooth_core::judge::{around, compose, reports, station, Record};
use smooth_desk::{Ahead, Air, Day, Hour, Local};
use smooth_platform::util::{data_dir, now, thread};
use smooth_platform::web::{self, Ask};
use std::path::PathBuf;
use std::sync::Mutex;

/// How it stands with the key of Yandex.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Yandex {
    pub key: bool,
    pub used: u32,
    /// Why the last request came to nothing.
    pub trouble: Option<&'static str>,
    /// It only wants to be asked more slowly.
    pub hurry: bool,
}
/// Why Yandex said nothing, and whether that was only because of the hurry.
struct No(&'static str, bool);
/// A new key, how it stands with it, and what it brought for which place.
pub type Connected = (Yandex, Option<(f64, f64, Weather)>);
pub struct Answer {
    pub fresh: Vec<Weather>,
    pub yandex: Yandex,
    pub record: Record,
}
/// Yr wants to know who asks, and turns away those who do not say.
const AGENT: &str = concat!("DarialUI/", env!("CARGO_PKG_VERSION"), " github.com/rthrkhsgv");

fn key_file() -> PathBuf {
    data_dir().join("yandex.key")
}
fn key() -> Option<String> {
    String::from_utf8(crypt(&std::fs::read(key_file()).ok()?, false)?).ok().filter(|k| forecast::looks_like_a_key(k))
}
/// How many requests were made. Nothing of what was answered is kept.
fn count_file() -> PathBuf {
    data_dir().join("yandex.json")
}
fn budget() -> Budget {
    std::fs::read(count_file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}
fn today() -> Date {
    Date::of(now())
}
pub fn state() -> Yandex {
    Yandex { key: key().is_some(), used: budget().used(today()), ..Default::default() }
}
pub fn forget() {
    let _ = std::fs::remove_file(key_file());
}

fn ask_yandex(key: &str, t: &Town) -> Result<Weather, No> {
    // Two at once must not count as one.
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let more = budget().take(today()).ok_or(No(tr("The free requests are used up for now"), false))?;
    let head = format!("Content-Type: application/json\r\nX-Yandex-Weather-Key: {key}\r\n");
    let body = forecast::question(t.lat, t.lon);
    let r = web::ask("https://api.weather.yandex.ru/graphql/query", &Ask { agent: "", post: Some((&head, body.as_bytes())) });
    // Without a network nothing has been asked.
    if r.as_ref().err().is_none_or(|e| web::code(e).is_some()) {
        let _ = serde_json::to_vec(&more).map(|b| smooth_core::store::write_atomic(&count_file(), &b));
    }
    match r {
        Ok(j) => forecast::yandex(&j).ok_or(No(tr("Yandex does not answer"), false)),
        Err(e) => Err(match web::code(&e) {
            Some(401 | 403) => No(tr("Yandex does not accept this key"), false),
            Some(429) => No(tr("Yandex asks to wait a little. It will be asked again by itself"), true),
            _ => No(tr("Yandex does not answer"), false),
        }),
    }
}
/// It answers for many places at once.
fn open_meteo(at: &[(f64, f64)]) -> String {
    let list = |f: fn(&(f64, f64)) -> f64| at.iter().map(|p| format!("{:.3}", f(p))).collect::<Vec<_>>().join(",");
    format!(
        "https://api.open-meteo.com/v1/forecast?latitude={}&longitude={}&current=temperature_2m,apparent_temperature,relative_humidity_2m,wind_speed_10m,weather_code,is_day&hourly=temperature_2m,weather_code,precipitation_probability,precipitation,wind_speed_10m&daily=weather_code,temperature_2m_max,temperature_2m_min&timezone=auto&forecast_days=7",
        list(|p| p.0),
        list(|p| p.1)
    )
}
fn ask(o: Origin, t: &Town, yandex: &mut Yandex) -> Option<Weather> {
    match o {
        Origin::OpenMeteo => feeds::weather(&web::get(&open_meteo(&[(t.lat, t.lon)])).ok()?),
        Origin::Yr => {
            let url = format!("https://api.met.no/weatherapi/locationforecast/2.0/complete?lat={:.3}&lon={:.3}", t.lat, t.lon);
            forecast::yr(&web::ask(&url, &Ask { agent: AGENT, post: None }).ok()?, now(), |at| smooth_desk::shift(&t.zone, t.lat, t.lon, at))
        }
        Origin::Yandex => match ask_yandex(&key()?, t) {
            Ok(w) => Some(w),
            Err(No(e, hurry)) => {
                (yandex.trouble, yandex.hurry) = (Some(e), hurry);
                None
            }
        },
    }
}
/// Asks all of `due` at once, and an airport nearby how it really is.
pub fn fetch(link: &Link, t: &Town, due: Vec<Origin>) {
    let (link, t) = (link.clone(), t.clone());
    thread("weather", move || {
        let mut yandex = state();
        let fresh: Vec<Weather> = std::thread::scope(|s| {
            let all: Vec<_> = due
                .iter()
                .map(|o| {
                    let (o, t, mut y) = (*o, &t, yandex.clone());
                    s.spawn(move || (ask(o, t, &mut y), y.trouble, y.hurry))
                })
                .collect();
            all.into_iter()
                .filter_map(|j| {
                    let (w, trouble, hurry) = j.join().ok()?;
                    yandex.hurry |= hurry;
                    yandex.trouble = yandex.trouble.or(trouble);
                    w
                })
                .collect()
        });
        yandex.used = budget().used(today());
        // First what is wanted, then who was right.
        let record = record(TOWNS, &t);
        link.send(Msg::Weather(Answer { fresh: fresh.clone(), yandex, record: record.clone() }));
        // Everybody has to be there: they are compared by the same report.
        if fresh.len() >= 2 && fresh.iter().any(|w| w.from == Origin::Yr) {
            let new = judge(record, &fresh);
            save(TOWNS, &new);
            link.send(Msg::Judged(new));
        }
    });
}
/// How the sources have done, for the last few towns.
const TOWNS: (&str, usize) = ("weather.json", 8);
/// Those on the planet, which is a process of its own.
const CITIES: (&str, usize) = ("cities.json", 24);
fn records(of: (&str, usize)) -> Vec<Record> {
    std::fs::read(data_dir().join(of.0)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}
fn record(of: (&str, usize), t: &Town) -> Record {
    records(of).into_iter().find(|r| r.is_of(t.lat, t.lon)).unwrap_or_else(|| Record::new(t.lat, t.lon))
}
fn save(of: (&str, usize), r: &Record) {
    let mut all = records(of);
    all.retain(|x| !x.is_of(r.lat, r.lon));
    all.insert(0, r.clone());
    all.truncate(of.1);
    let _ = serde_json::to_vec(&all).map(|b| smooth_core::store::write_atomic(&data_dir().join(of.0), &b));
}
fn airports(query: &str) -> Option<String> {
    web::ask(&format!("https://aviationweather.gov/api/data/metar?format=json&{query}"), &Ask { agent: AGENT, post: None }).ok()
}
fn judge(mut r: Record, fresh: &[Weather]) -> Record {
    let at = now();
    r.height = r.height.or_else(|| [Origin::OpenMeteo, Origin::Yr].iter().find_map(|o| fresh.iter().find(|w| w.from == *o)?.height));
    if r.station.is_none() && at - r.looked > 86400 {
        let [s, w, n, e] = around(r.lat, r.lon);
        if let Some(j) = airports(&format!("bbox={s},{w},{n},{e}&hours=3")) {
            r.looked = at;
            r.station = station(&j, r.lat, r.lon, r.height);
        }
    }
    if let Some(id) = r.station.as_ref().map(|s| s.id.clone()) {
        let real = airports(&format!("ids={id}&hours={}", r.hours(at))).map(|j| reports(&j, &id)).unwrap_or_default();
        r.check(&real, fresh, at);
        r.note(fresh, at);
    }
    r
}
/// The weather of the cities on the planet, found like that of the town, but without Yandex: its requests are too few for
/// that. Runs in the process of the planet.
pub fn cities(all: &[(f64, f64, String)]) -> Vec<Option<Local>> {
    static KEPT: Mutex<Vec<(usize, i64, Weather)>> = Mutex::new(vec![]);
    static PLACES: Mutex<Vec<(f64, f64)>> = Mutex::new(vec![]);
    let source = Config::load(&crate::app::file("config.toml")).weather.source;
    let towns: Vec<Town> = all.iter().map(|(lat, lon, zone)| Town { name: String::new(), region: String::new(), lat: *lat, lon: *lon, zone: zone.clone() }).collect();
    let ids: Vec<usize> = {
        let mut p = PLACES.lock().unwrap_or_else(|e| e.into_inner());
        towns
            .iter()
            .map(|t| {
                p.iter().position(|x| *x == (t.lat, t.lon)).unwrap_or_else(|| {
                    p.push((t.lat, t.lon));
                    p.len() - 1
                })
            })
            .collect()
    };
    let kept = || KEPT.lock().unwrap_or_else(|e| e.into_inner());
    let due = |o: Origin| -> Vec<usize> {
        let (k, at) = (kept(), now());
        (0..ids.len()).filter(|n| !k.iter().any(|x| x.0 == ids[*n] && x.2.from == o && at - x.1 < lasts(o) - 120)).collect()
    };
    let (many, single) = (due(Origin::OpenMeteo), due(Origin::Yr));
    let mut fresh: Vec<(usize, Weather)> = std::thread::scope(|s| {
        let towns = &towns;
        // A few at a time: it is a free service.
        let yr: Vec<_> = (0..3)
            .map(|k| {
                let mine: Vec<usize> = single.iter().copied().skip(k).step_by(3).collect();
                s.spawn(move || mine.into_iter().filter_map(|n| Some((n, ask(Origin::Yr, &towns[n], &mut Yandex::default())?))).collect::<Vec<_>>())
            })
            .collect();
        let mut got = if many.is_empty() { vec![] } else { several(&many.iter().map(|n| (towns[*n].lat, towns[*n].lon)).collect::<Vec<_>>()) };
        got.truncate(many.len());
        let mut out: Vec<_> = many.iter().copied().zip(got).filter_map(|(n, w)| Some((n, w?))).collect();
        out.extend(yr.into_iter().filter_map(|j| j.join().ok()).flatten());
        out
    });
    let at = now();
    {
        let mut k = kept();
        k.retain(|x| at - x.1 < 3 * 3600 && !fresh.iter().any(|f| ids[f.0] == x.0 && f.1.from == x.2.from));
        k.extend(fresh.iter().map(|(n, w)| (ids[*n], at, w.clone())));
    }
    let out = towns
        .iter()
        .zip(&ids)
        .map(|(t, id)| {
            let mine: Vec<_> = kept().iter().filter(|x| x.0 == *id).map(|x| (x.1, x.2.clone())).collect();
            let w = compose(&mine.iter().map(|x| x.1.clone()).collect::<Vec<_>>(), source, &record(CITIES, t))?;
            let at = mine.iter().find(|x| x.1.from == w.from).map_or(at, |x| x.0);
            Some(local(&w, t, at))
        })
        .collect();
    // Who was right matters from the next time on, and nobody has to wait for it.
    fresh.retain(|f| single.contains(&f.0));
    if !fresh.is_empty() {
        thread("judge", move || {
            static ONE: Mutex<()> = Mutex::new(());
            let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
            for (n, t) in towns.iter().enumerate() {
                let mine: Vec<Weather> = fresh.iter().filter(|f| f.0 == n).map(|f| f.1.clone()).collect();
                if mine.len() >= 2 {
                    save(CITIES, &judge(record(CITIES, t), &mine));
                }
            }
        });
    }
    out
}
fn several(at: &[(f64, f64)]) -> Vec<Option<Weather>> {
    let v: Value = web::get(&open_meteo(at)).ok().and_then(|j| serde_json::from_str(&j).ok()).unwrap_or_default();
    // For one place there is no list.
    v.as_array().map_or_else(|| vec![feeds::weather(&v.to_string())], |a| a.iter().map(|v| feeds::weather(&v.to_string())).collect())
}
/// In the form that the planet knows.
fn local(w: &Weather, t: &Town, at: i64) -> Local {
    let code = |s: Sky| match s {
        Sky::Clear => 0,
        Sky::Partly => 2,
        Sky::Cloudy => 3,
        Sky::Fog => 45,
        Sky::Rain => 61,
        Sky::Snow => 71,
        Sky::Storm => 95,
    };
    let offset = smooth_desk::shift(&t.zone, t.lat, t.lon, at);
    // The hours have no date. The first of them is this one or one beside it.
    let this = (at + offset).div_euclid(3600);
    let mut hour = w.hours.first().map_or(0, |h| this - 1 + (h.0 as i64 - (this - 1)).rem_euclid(24));
    let mut hours = vec![];
    for h in &w.hours {
        hour += (h.0 as i64 - hour).rem_euclid(24);
        hours.push(Hour { at: hour * 3600, temp: h.1, code: code(h.2), day: smooth_desk::light(t.lat, t.lon, hour * 3600 - offset) });
    }
    let days = w.days.iter().map(|d| smooth_desk::Date { day: Day::of(d.0.days()), code: code(d.3), high: d.2, low: d.1 }).collect();
    Local { at, air: Air { temp: w.temp, code: code(w.sky), day: w.day, offset }, ahead: Ahead { hours, days } }
}
/// Which of its hours are light in the town of the settings.
pub fn lit(st: &crate::state::State, w: &Weather) -> Vec<bool> {
    let at = st.weathers.iter().find(|x| x.1.from == w.from).map_or_else(smooth_platform::util::now, |x| x.0);
    let day = st.cfg.weather.town.as_ref().map(|t| local(w, t, at).ahead.hours);
    day.map_or_else(|| w.hours.iter().map(|h| (6..21).contains(&h.0)).collect(), |v| v.iter().map(|h| h.day).collect())
}
/// What the planet is told about the town of the settings.
pub fn for_planet(st: &crate::state::State) -> String {
    let c = &st.cfg.weather;
    let town = st.weather.as_ref().zip(c.town.as_ref()).map(|(w, t)| {
        let at = st.weathers.iter().find(|x| x.1.from == w.from).map_or(0, |x| x.0);
        local(w, t, at).save()
    });
    json!({ "source": format!("{:?}", c.source), "town": town }).to_string()
}
/// How long an answer is good for, in seconds. Yr changes once an hour, and the requests to Yandex are few.
pub fn lasts(o: Origin) -> i64 {
    if o == Origin::OpenMeteo {
        30 * 60
    } else {
        60 * 60
    }
}

/// Tries a new key, and keeps it if it works. What it brings is used: Yandex turns away whoever asks twice in a row.
pub fn connect(link: &Link, key: &str, t: Option<&Town>) {
    let (link, key) = (link.clone(), key.trim().to_string());
    let own = t.is_some();
    let t = t.cloned().unwrap_or(Town { name: String::new(), region: String::new(), lat: 55.75, lon: 37.62, zone: String::new() });
    thread("yandex", move || {
        let r = if !forecast::looks_like_a_key(&key) { Err(No(tr("This does not look like a key of Yandex"), false)) } else { ask_yandex(&key, &t) };
        // Told to wait is not told that the key is wrong.
        let r = match r {
            Ok(w) => Ok((None, Some((t.lat, t.lon, w)).filter(|_| own))),
            Err(No(e, true)) => Ok((Some(e), None)),
            Err(No(e, false)) => Err(e),
        };
        let r = r.and_then(|(trouble, w)| {
            let kept = crypt(key.as_bytes(), true).is_some_and(|b| std::fs::write(key_file(), b).is_ok());
            kept.then(|| (Yandex { trouble, hurry: trouble.is_some(), ..state() }, w)).ok_or(tr("The key could not be kept"))
        });
        link.send(Msg::Yandex(r));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_planet_gets_the_same_weather() {
        let t = Town { name: "x".into(), region: String::new(), lat: 43.02, lon: 44.68, zone: "Europe/Moscow".into() };
        // 23:49 on 28 December in Vladikavkaz.
        let at = 1_798_490_940;
        let first = Date::new(2026, 12, 28);
        let w = Weather {
            temp: -1.0,
            feels: -4.0,
            wind: 5.0,
            humidity: None,
            sky: Sky::Fog,
            day: false,
            hours: (0..24).map(|n| (((23 + n) % 24) as u8, n as f32, Sky::Snow, 0.0)).collect(),
            days: (0..7).map(|n| (first.add(n), n as f32, n as f32 + 3.0, Sky::Rain)).collect(),
            from: Origin::Yr,
            whose: vec![],
            ahead: vec![],
            height: None,
        };
        let l = local(&w, &t, at);
        assert_eq!((l.air.temp, l.air.code, l.air.day, l.air.offset), (-1.0, 45, false, 10800));
        let midnight = first.days() * 86400;
        assert_eq!(l.ahead.hours.iter().take(3).map(|h| (h.at - midnight) / 3600).collect::<Vec<_>>(), [23, 24, 25]);
        // Light from eight to sixteen, as it is there in winter.
        assert_eq!(l.ahead.hours.iter().map(|h| h.day as usize).sum::<usize>(), 9);
        assert!(!l.ahead.hours[8].day && l.ahead.hours[9].day);
        assert_eq!((l.ahead.hours.len(), l.ahead.days[1].day.number(), l.ahead.days[1].high), (24, first.days() + 1, 4.0));
        // Also when the next hour is the first one, or the last one still is.
        let early = |h: u8| local(&Weather { hours: vec![(h, 0.0, Sky::Clear, 0.0)], ..w.clone() }, &t, at).ahead.hours[0].at - midnight;
        assert_eq!((early(0), early(22)), (24 * 3600, 22 * 3600));
    }
}
