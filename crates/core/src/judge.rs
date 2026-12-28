//! Whose weather to believe. Airports measure the real weather once or twice an hour. What each source said is held against
//! that, for each town apart: about now, about tomorrow and about each day after it. Whoever was wrong the least is believed.
//!
//! Forecasts are kept until their day has come. Those of Yandex are not, as its terms forbid that: it is judged by what it says
//! about now, and nothing but the size of its error is kept.
use crate::date::Date;
use crate::feeds::{Sky, Weather};
use crate::forecast::{order, Origin, Source};
use serde::{Deserialize, Serialize};
use serde_json::Value;

const HOUR: i64 = 3600;
/// Forecasts are compared at 0, 6, 12 and 18 o'clock in Greenwich, since all sources have those hours, however far away.
pub const STEP: i64 = 6 * HOUR;
/// So many millimetres in six hours are rain, and not a mere chance of it.
const WET: f32 = 0.3;
const DAYS: u8 = 5;

/// What is expected at a time.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sample {
    pub at: i64,
    pub temp: f32,
    /// km/h
    pub wind: f32,
    /// Rain or snow within the six hours that follow.
    pub wet: bool,
}
impl Sample {
    pub fn new(at: i64, temp: f32, wind: f32, millimetres: f32) -> Sample {
        Sample { at, temp, wind, wet: millimetres >= WET }
    }
}
/// What was measured.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Report {
    pub at: i64,
    pub temp: f32,
    pub wind: f32,
    pub wet: bool,
    pub fog: bool,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Station {
    pub id: String,
    pub name: String,
    pub height: f32,
    pub km: f32,
}

fn km(a: (f64, f64), b: (f64, f64)) -> f32 {
    let (x, y) = ((b.1 - a.1).to_radians() * ((a.0 + b.0) / 2.0).to_radians().cos(), (b.0 - a.0).to_radians());
    (6371.0 * (x * x + y * y).sqrt()) as f32
}
/// The area to look for airports in: south, west, north, east.
pub fn around(lat: f64, lon: f64) -> [f64; 4] {
    let wide = 0.55 / lat.to_radians().cos().max(0.2);
    [lat - 0.55, lon - wide, lat + 0.55, lon + wide].map(|v| (v * 100.0).round() / 100.0)
}
/// The best airport to compare with. One in another valley, or far above the town, says little about it.
pub fn station(json: &str, lat: f64, lon: f64, height: Option<f32>) -> Option<Station> {
    let v: Value = serde_json::from_str(json).ok()?;
    let all = v.as_array()?.iter().filter_map(|r| {
        r["temp"].as_f64()?;
        let s = Station {
            id: r["icaoId"].as_str().filter(|s| s.len() == 4 && s.bytes().all(|b| b.is_ascii_alphanumeric()))?.into(),
            name: r["name"].as_str().unwrap_or("").split(',').next().unwrap_or("").trim().into(),
            height: r["elev"].as_f64()? as f32,
            km: km((lat, lon), (r["lat"].as_f64()?, r["lon"].as_f64()?)),
        };
        (s.km <= 60.0 && height.is_none_or(|h| (h - s.height).abs() <= 500.0)).then_some(s)
    });
    all.min_by(|a, b| a.km.total_cmp(&b.km))
}
/// What the airport measured, oldest first.
pub fn reports(json: &str, id: &str) -> Vec<Report> {
    let v: Value = serde_json::from_str(json).unwrap_or_default();
    let mut all: Vec<Report> = v
        .as_array()
        .into_iter()
        .flatten()
        .filter(|r| r["icaoId"] == id)
        .filter_map(|r| {
            // What falls in the vicinity does not fall here.
            let wx: Vec<&str> = r["wxString"].as_str().unwrap_or("").split_whitespace().filter(|w| !w.starts_with("VC") && !w.starts_with("RE")).collect();
            let any = |of: &[&str]| wx.iter().any(|w| of.iter().any(|o| w.contains(o)));
            Some(Report {
                at: r["obsTime"].as_i64()?,
                temp: r["temp"].as_f64()? as f32,
                // Knots.
                wind: r["wspd"].as_f64().unwrap_or(0.0) as f32 * 1.852,
                wet: any(&["RA", "SN", "DZ", "PL", "GR", "GS", "SG", "UP"]),
                fog: any(&["FG"]),
            })
        })
        .collect();
    all.sort_by_key(|r| r.at);
    all.dedup_by_key(|r| r.at);
    all
}

/// How wrong a source has been. What is long ago fades away, as the seasons and the sources change.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Score {
    pub n: f32,
    /// Sums of the errors as a whole, and in degrees alone.
    pub all: f32,
    pub deg: f32,
}
impl Score {
    fn add(&mut self, deg: f32, more: f32, keep: f32) {
        (self.n, self.all, self.deg) = (self.n * keep + 1.0, self.all * keep + deg.min(12.0) + more, self.deg * keep + deg.min(12.0));
    }
    pub fn degrees(&self) -> f32 {
        self.deg / self.n.max(0.001)
    }
    fn mean(&self) -> f32 {
        self.all / self.n.max(0.001)
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Waiting {
    /// Days ahead when it was said.
    far: u8,
    by: Origin,
    said: Sample,
}
/// All that is known about how the sources do in one town.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Record {
    pub lat: f64,
    pub lon: f64,
    /// Metres above the sea.
    pub height: Option<f32>,
    pub station: Option<Station>,
    /// When a station was looked for.
    pub looked: i64,
    /// The last report that was compared with what is said about now.
    last: i64,
    waiting: Vec<Waiting>,
    scores: Vec<(Origin, u8, Score)>,
}
fn error(said: (f32, f32, bool), real: (f32, f32, bool)) -> (f32, f32) {
    ((said.0 - real.0).abs(), if said.2 != real.2 { 2.0 } else { 0.0 } + (said.1 - real.1).abs().min(20.0) * 0.1)
}
fn wet(s: Sky) -> bool {
    matches!(s, Sky::Rain | Sky::Snow | Sky::Storm)
}

impl Record {
    pub fn new(lat: f64, lon: f64) -> Record {
        Record { lat, lon, ..Default::default() }
    }
    pub fn is_of(&self, lat: f64, lon: f64) -> bool {
        km((self.lat, self.lon), (lat, lon)) < 3.0
    }
    pub fn score(&self, by: Origin, far: u8) -> Option<Score> {
        self.scores.iter().find(|s| s.0 == by && s.1 == far).map(|s| s.2).filter(|s| s.n > 0.0)
    }
    fn put(&mut self, by: Origin, far: u8, e: (f32, f32)) {
        let i = self.scores.iter().position(|s| s.0 == by && s.1 == far).unwrap_or_else(|| {
            self.scores.push((by, far, Score::default()));
            self.scores.len() - 1
        });
        // About a day and a half of hours, and about a week of days.
        self.scores[i].2.add(e.0, e.1, if far == 0 { 0.97 } else { 0.965 });
    }
    /// It gets colder by 6.5 degrees with each kilometre up.
    fn here(&self, temp: f32) -> f32 {
        match (&self.station, self.height) {
            (Some(s), Some(h)) => temp - (h - s.height) * 0.0065,
            _ => temp,
        }
    }
    /// How many hours of reports are needed for all that waits.
    pub fn hours(&self, now: i64) -> i64 {
        self.waiting.iter().filter(|w| ripe(w, now)).map(|w| (now - w.said.at) / HOUR + 2).max().unwrap_or(2).clamp(2, 120)
    }
    /// Holds what was said against what was measured. `fresh` has just been fetched.
    pub fn check(&mut self, real: &[Report], fresh: &[Weather], now: i64) {
        if let Some(r) = real.last().filter(|r| (now - r.at).abs() < 80 * 60 && r.at > self.last) {
            self.last = r.at;
            for w in fresh {
                let mut e = error((w.temp, w.wind, wet(w.sky)), (self.here(r.temp), r.wind, r.wet));
                e.1 += if (w.sky == Sky::Fog) != r.fog { 1.0 } else { 0.0 };
                self.put(w.from, 0, e);
            }
        }
        let (ripe, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut self.waiting).into_iter().partition(|w| ripe(w, now));
        self.waiting = rest;
        for w in ripe {
            let at = w.said.at;
            let close = real.iter().filter(|r| (r.at - at).abs() <= 45 * 60).min_by_key(|r| (r.at - at).abs());
            let during: Vec<_> = real.iter().filter(|r| r.at > at && r.at <= at + STEP).collect();
            match close {
                Some(r) if during.len() >= 3 => {
                    let e = error((w.said.temp, w.said.wind, w.said.wet), (self.here(r.temp), r.wind, during.iter().any(|r| r.wet)));
                    self.put(w.by, w.far, e);
                }
                // The airport may be silent, or the network away.
                _ if now - at < 5 * 24 * HOUR && real.is_empty() => self.waiting.push(w),
                _ => {}
            }
        }
    }
    /// Keeps what is said about the days to come, if both who may be kept have spoken: they are compared on the same days.
    pub fn note(&mut self, fresh: &[Weather], now: i64) {
        let kept: Vec<&Weather> = fresh.iter().filter(|w| w.from != Origin::Yandex && !w.ahead.is_empty()).collect();
        if kept.len() < 2 || self.station.is_none() {
            return;
        }
        for w in &kept {
            for s in w.ahead.iter().filter(|s| s.at % STEP == 0 && s.at > now) {
                let far = ((s.at - now) as f64 / 86400.0).round() as u8;
                let known = self.waiting.iter().any(|x| x.by == w.from && x.far == far && x.said.at == s.at);
                let all = kept.iter().all(|k| k.ahead.iter().any(|x| x.at == s.at));
                if (1..=DAYS).contains(&far) && !known && all {
                    self.waiting.push(Waiting { far, by: w.from, said: *s });
                }
            }
        }
    }
    /// Who is believed about a day so far ahead. Without a record that is Yr in the North of Europe, for which it has a finer
    /// model of its own, and Open-Meteo elsewhere.
    pub fn best(&self, far: u8, among: &[Origin]) -> Option<Origin> {
        let north = (54.0..=72.0).contains(&self.lat) && (4.0..=32.0).contains(&self.lon);
        let first = if north { [Origin::Yr, Origin::OpenMeteo] } else { [Origin::OpenMeteo, Origin::Yr] };
        let rank = |o: &Origin| {
            if *o == Origin::Yandex {
                if far == 0 {
                    0
                } else {
                    9
                }
            } else {
                1 + first.iter().position(|f| f == o).unwrap_or(2)
            }
        };
        let mut all = among.to_vec();
        all.sort_by_key(rank);
        let mut best = *all.first()?;
        let enough = |o: Origin| self.score(o, far.min(DAYS)).filter(|s| s.n >= if far == 0 { 2.9 } else { 3.7 });
        // Nobody is replaced without having been measured.
        let Some(mut now) = enough(best) else { return Some(best) };
        for o in &all[1..] {
            // Clearly better, or else it would go to and fro.
            if let Some(s) = enough(*o).filter(|s| s.mean() < now.mean() * 0.93) {
                (best, now) = (*o, s);
            }
        }
        Some(best)
    }
}
fn ripe(w: &Waiting, now: i64) -> bool {
    w.said.at + STEP + HOUR / 2 <= now
}

/// One forecast out of all. With `Auto` each day is taken from whoever is believed about it; otherwise from the one that was
/// chosen, for as far as it goes.
pub fn compose(all: &[Weather], source: Source, record: &Record) -> Option<Weather> {
    let get = |o: Origin| all.iter().find(|w| w.from == o);
    let here: Vec<Origin> = all.iter().map(|w| w.from).collect();
    let base = match source {
        Source::Auto => record.best(0, &here)?,
        _ => order(source, true).into_iter().find(|o| here.contains(o))?,
    };
    let mut out = get(base)?.clone();
    let first: Date = out.days.first()?.0;
    let day = |o: Origin, d: Date| get(o).and_then(|w| w.days.iter().find(|x| x.0 == d)).copied();
    let mut days = vec![out.days[0]];
    let mut whose = vec![base];
    for n in 1..7u8 {
        let date = first.add(n as i64);
        let able: Vec<Origin> = here.iter().copied().filter(|o| day(*o, date).is_some()).collect();
        let who = if source != Source::Auto && able.contains(&base) { Some(base) } else { record.best(n, &able) };
        let Some((who, d)) = who.and_then(|o| Some((o, day(o, date)?))) else { break };
        days.push(d);
        whose.push(who);
    }
    (out.days, out.whose) = (days, whose);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    const T0: i64 = 1_798_416_000; // 2026-12-28 00:00 in Greenwich
    fn weather(from: Origin, temp: f32, sky: Sky, off: f32) -> Weather {
        let first = Date::new(2026, 12, 28);
        let days = if from == Origin::Yandex { 2 } else { 7 };
        Weather {
            temp,
            feels: temp,
            wind: 10.0,
            humidity: None,
            sky,
            day: true,
            hours: vec![],
            days: (0..days).map(|n| (first.add(n), off, off + 5.0, Sky::Clear)).collect(),
            from,
            whose: vec![],
            ahead: (0..28).map(|n| Sample::new(T0 + n * STEP, off, 10.0, 0.0)).collect(),
            height: Some(700.0),
        }
    }
    fn record() -> Record {
        Record { height: Some(500.0), station: Some(Station { id: "URMO".into(), height: 500.0, ..Default::default() }), ..Record::new(43.02, 44.68) }
    }
    fn calm(from: i64, to: i64, temp: f32) -> Vec<Report> {
        (0..).map(|n| from + n * 1800).take_while(|t| *t <= to).map(|at| Report { at, temp, wind: 10.0, wet: false, fog: false }).collect()
    }
    /// As the service answered on 28 December 2026.
    #[test]
    fn reads_what_airports_measure() {
        let j = r#"[{"icaoId":"URMO","obsTime":1798451340,"temp":3,"dewp":3,"wspd":6,"wdir":300,"wxString":"FG","lat":43.204,"lon":44.608,"elev":505,"name":"Vladikavkaz Arpt, SE, RU"},
          {"icaoId":"URMO","obsTime":1798448400,"temp":5,"wspd":4,"wdir":"VRB","wxString":"-SHRA BR","lat":43.204,"lon":44.608,"elev":505,"name":"Vladikavkaz Arpt, SE, RU"},
          {"icaoId":"URMO","obsTime":1798446600,"temp":5,"wspd":4,"wxString":"VCSH","lat":43.204,"lon":44.608,"elev":505},
          {"icaoId":"HIGH","obsTime":1798451340,"temp":-9,"wspd":6,"lat":43.03,"lon":44.68,"elev":2400,"name":"Peak"}, {"icaoId":"URMN","lat":43.51,"lon":43.63,"elev":445}]"#;
        let s = station(j, 43.02, 44.68, Some(692.0)).unwrap();
        assert_eq!((s.id.as_str(), s.name.as_str(), s.km.round()), ("URMO", "Vladikavkaz Arpt", 21.0));
        let r = reports(j, "URMO");
        assert_eq!(r.iter().map(|r| (r.wet, r.fog)).collect::<Vec<_>>(), [(false, false), (true, false), (false, true)]);
        assert!((r[2].wind - 11.1).abs() < 0.1);
        for bad in ["", "{}", "[1]", r#"[{"icaoId":"a/b?"}]"#] {
            assert!(station(bad, 0.0, 0.0, None).is_none() && reports(bad, "URMO").is_empty());
        }
        let [s, w, n, e] = around(43.02, 44.68);
        assert!(s < 43.02 && n > 43.02 && w < 44.68 && e > 44.68);
    }
    #[test]
    fn believes_whoever_was_right_about_now() {
        let mut r = record();
        let all = [weather(Origin::OpenMeteo, 9.0, Sky::Clear, 0.0), weather(Origin::Yr, 3.4, Sky::Fog, 0.0), weather(Origin::Yandex, 5.0, Sky::Cloudy, 0.0)];
        let who = |r: &Record| compose(&all, Source::Auto, r).unwrap().from;
        assert_eq!(who(&r), Origin::Yandex);
        for n in 1..=5 {
            let now = T0 + n * HOUR;
            let real = [Report { at: now - 600, temp: 3.0, wind: 10.0, wet: false, fog: true }];
            r.check(&real, &all, now);
            // The same report again is no new knowledge.
            r.check(&real, &all, now + 60);
        }
        assert_eq!(who(&r), Origin::Yr);
        assert!((r.score(Origin::Yr, 0).unwrap().degrees() - 0.4).abs() < 0.01 && r.score(Origin::Yr, 0).unwrap().n < 5.01);
        // An old report is not about now.
        r.check(&[Report { at: T0 + 6 * HOUR, temp: 9.0, wind: 0.0, wet: true, fog: false }], &all, T0 + 9 * HOUR);
        assert!(r.score(Origin::Yr, 0).unwrap().n < 5.01);
        assert_eq!(compose(&all, Source::OpenMeteo, &r).unwrap().from, Origin::OpenMeteo);
    }
    #[test]
    fn believes_whoever_was_right_about_the_day() {
        let mut r = record();
        // Tomorrow Yr is right, about the days after it Open-Meteo.
        let say = |now: i64| {
            let mut yr = weather(Origin::Yr, 0.0, Sky::Clear, 1.0);
            yr.ahead.iter_mut().filter(|s| s.at - now > 36 * HOUR).for_each(|s| s.temp = 8.0);
            let mut om = weather(Origin::OpenMeteo, 0.0, Sky::Clear, 2.0);
            om.ahead.iter_mut().filter(|s| s.at - now <= 36 * HOUR).for_each(|s| s.wet = true);
            [yr, om, weather(Origin::Yandex, 0.0, Sky::Clear, 30.0)]
        };
        for n in 0..5 * 24 {
            let now = T0 + n * HOUR + 60;
            let all = say(now);
            let real = calm(now - r.hours(now) * HOUR, now, 1.0);
            r.check(&real, &all, now);
            r.note(&all, now);
        }
        let w = compose(&say(T0), Source::Auto, &r).unwrap();
        assert_eq!((w.whose[1], w.whose[2], w.whose[3]), (Origin::Yr, Origin::OpenMeteo, Origin::OpenMeteo));
        assert_eq!((w.days.len(), w.whose.len()), (7, 7));
        assert!(r.waiting.iter().all(|w| w.by != Origin::Yandex) && r.score(Origin::Yandex, 1).is_none());
        assert!(r.waiting.len() < 250, "{}", r.waiting.len());
        // It survives being written down.
        assert_eq!(serde_json::from_str::<Record>(&serde_json::to_string(&r).unwrap()).unwrap(), r);
    }
    #[test]
    fn works_without_a_record() {
        let all = [weather(Origin::Yandex, 1.0, Sky::Clear, 1.0), weather(Origin::Yr, 2.0, Sky::Clear, 2.0), weather(Origin::OpenMeteo, 3.0, Sky::Clear, 3.0)];
        let r = Record::new(43.0, 44.7);
        assert_eq!(compose(&all, Source::Yandex, &r).unwrap().whose, [&[Origin::Yandex; 2][..], &[Origin::OpenMeteo; 5]].concat());
        assert_eq!(compose(&all, Source::Auto, &Record::new(59.9, 10.7)).unwrap().whose[1], Origin::Yr);
        assert_eq!(compose(&all[..1], Source::Yr, &r).unwrap().days.len(), 2);
        assert!(compose(&[], Source::Auto, &r).is_none());
        // Higher up it is colder than at the airport.
        assert!((Record { height: Some(1500.0), ..record() }.here(10.0) - 3.5).abs() < 0.01);
    }
}
