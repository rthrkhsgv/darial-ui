//! The weather from all who know it: Open-Meteo, Yr of the Norwegian Meteorological Institute, and Yandex with a key of the
//! user's own. Which of them is believed follows from what an airport nearby measures, see `smooth_core::judge`.
use crate::jobs::{Link, Msg};
use crate::telegram::crypt;
use smooth_core::date::Date;
use smooth_core::feeds::{self, Town, Weather};
use smooth_core::forecast::{self, Budget, Origin};
use smooth_core::i18n::tr;
use smooth_core::judge::{around, reports, station, Record};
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
}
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
    Yandex { key: key().is_some(), used: budget().used(today()), trouble: None }
}
pub fn forget() {
    let _ = std::fs::remove_file(key_file());
}

fn ask_yandex(key: &str, t: &Town) -> Result<Weather, &'static str> {
    // Two at once must not count as one.
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let more = budget().take(today()).ok_or(tr("The free requests are used up for now"))?;
    let head = format!("Content-Type: application/json\r\nX-Yandex-Weather-Key: {key}\r\n");
    let body = forecast::question(t.lat, t.lon);
    let r = web::ask("https://api.weather.yandex.ru/graphql/query", &Ask { agent: "", post: Some((&head, body.as_bytes())) });
    // Without a network nothing has been asked.
    if r.as_ref().err().is_none_or(|e| web::code(e).is_some()) {
        let _ = serde_json::to_vec(&more).map(|b| smooth_core::store::write_atomic(&count_file(), &b));
    }
    match r {
        Ok(j) => forecast::yandex(&j).ok_or(tr("Yandex does not answer")),
        Err(e) => Err(match web::code(&e) {
            Some(401 | 403) => tr("Yandex does not accept this key"),
            Some(429) => tr("The free requests are used up for now"),
            _ => tr("Yandex does not answer"),
        }),
    }
}
fn ask(o: Origin, t: &Town, yandex: &mut Yandex) -> Option<Weather> {
    match o {
        Origin::OpenMeteo => {
            let url = format!(
                "https://api.open-meteo.com/v1/forecast?latitude={:.3}&longitude={:.3}&current=temperature_2m,apparent_temperature,relative_humidity_2m,wind_speed_10m,weather_code,is_day&hourly=temperature_2m,weather_code,precipitation_probability,precipitation,wind_speed_10m&daily=weather_code,temperature_2m_max,temperature_2m_min&timezone=auto&forecast_days=7",
                t.lat, t.lon
            );
            feeds::weather(&web::get(&url).ok()?)
        }
        Origin::Yr => {
            let url = format!("https://api.met.no/weatherapi/locationforecast/2.0/complete?lat={:.3}&lon={:.3}", t.lat, t.lon);
            forecast::yr(&web::ask(&url, &Ask { agent: AGENT, post: None }).ok()?, now(), |at| smooth_desk::shift(&t.zone, t.lat, t.lon, at))
        }
        Origin::Yandex => match ask_yandex(&key()?, t) {
            Ok(w) => Some(w),
            Err(e) => {
                yandex.trouble = Some(e);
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
                    s.spawn(move || (ask(o, t, &mut y), y.trouble))
                })
                .collect();
            all.into_iter()
                .filter_map(|j| {
                    let (w, trouble) = j.join().ok()?;
                    yandex.trouble = yandex.trouble.or(trouble);
                    w
                })
                .collect()
        });
        yandex.used = budget().used(today());
        // First what is wanted, then who was right.
        let record = record(&t);
        link.send(Msg::Weather(Answer { fresh: fresh.clone(), yandex, record: record.clone() }));
        // Everybody has to be there: they are compared by the same report.
        if fresh.len() >= 2 && fresh.iter().any(|w| w.from == Origin::Yr) {
            let new = judge(record, &fresh);
            save(&new);
            link.send(Msg::Judged(new));
        }
    });
}
/// How the sources have done, for the last few towns.
fn record_file() -> PathBuf {
    data_dir().join("weather.json")
}
fn records() -> Vec<Record> {
    std::fs::read(record_file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}
fn record(t: &Town) -> Record {
    records().into_iter().find(|r| r.is_of(t.lat, t.lon)).unwrap_or_else(|| Record::new(t.lat, t.lon))
}
fn save(r: &Record) {
    let mut all = records();
    all.retain(|x| !x.is_of(r.lat, r.lon));
    all.insert(0, r.clone());
    all.truncate(8);
    let _ = serde_json::to_vec(&all).map(|b| smooth_core::store::write_atomic(&record_file(), &b));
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
/// How long an answer is good for, in seconds. Yr changes once an hour, and the requests to Yandex are few.
pub fn lasts(o: Origin) -> i64 {
    if o == Origin::OpenMeteo {
        30 * 60
    } else {
        60 * 60
    }
}

/// Tries a new key, and keeps it if it works.
pub fn connect(link: &Link, key: &str, t: Option<&Town>) {
    let (link, key) = (link.clone(), key.trim().to_string());
    let t = t.cloned().unwrap_or(Town { name: String::new(), region: String::new(), lat: 55.75, lon: 37.62, zone: String::new() });
    thread("yandex", move || {
        let r = if !forecast::looks_like_a_key(&key) { Err(tr("This does not look like a key of Yandex")) } else { ask_yandex(&key, &t).map(|_| ()) };
        let r = r.and_then(|_| {
            let kept = crypt(key.as_bytes(), true).is_some_and(|b| std::fs::write(key_file(), b).is_ok());
            kept.then(state).ok_or(tr("The key could not be kept"))
        });
        link.send(Msg::Yandex(r));
    });
}
