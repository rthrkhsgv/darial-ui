//! The weather of the other sources: Yr, which is the Norwegian Meteorological Institute, and Yandex. That of Open-Meteo is
//! read in `feeds`. All of them end up as the same `Weather`.
use crate::date::Date;
use crate::feeds::{Sky, Weather};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Whom to ask.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Source {
    /// Yandex if there is a key for it, or else Open-Meteo.
    #[default]
    Auto,
    OpenMeteo,
    Yr,
    Yandex,
}
/// Who answered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    OpenMeteo,
    Yr,
    Yandex,
}
impl Origin {
    pub fn name(self) -> &'static str {
        match self {
            Origin::OpenMeteo => "Open-Meteo",
            Origin::Yr => "Yr, MET Norway",
            Origin::Yandex => "Yandex",
        }
    }
    /// Where its data is, and the terms it comes with.
    pub fn page(self) -> &'static str {
        match self {
            Origin::OpenMeteo => "https://open-meteo.com/",
            Origin::Yr => "https://www.yr.no/",
            Origin::Yandex => "https://yandex.ru/pogoda",
        }
    }
}
/// In this order, until one answers.
pub fn order(s: Source, key: bool) -> Vec<Origin> {
    use Origin::*;
    let mut all = match s {
        Source::Auto | Source::Yandex => vec![Yandex, OpenMeteo, Yr],
        Source::OpenMeteo => vec![OpenMeteo, Yr, Yandex],
        Source::Yr => vec![Yr, OpenMeteo, Yandex],
    };
    all.retain(|o| *o != Yandex || key);
    all
}

/// The free key of Yandex is good for 30 requests a day and 1000 a month. Some are left alone, as a clock may be wrong.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Budget {
    /// Days since 1970, and requests on it.
    pub day: i64,
    pub today: u32,
    /// Months since the year 0, and requests in it.
    pub month: i64,
    pub so_far: u32,
}
impl Budget {
    pub const DAY: u32 = 30;
    fn at(self, d: Date) -> Budget {
        let (day, month) = (d.days(), d.y as i64 * 12 + d.m as i64);
        Budget { day, today: if day == self.day { self.today } else { 0 }, month, so_far: if month == self.month { self.so_far } else { 0 } }
    }
    pub fn used(self, d: Date) -> u32 {
        self.at(d).today
    }
    /// One more request, if that is still allowed.
    pub fn take(self, d: Date) -> Option<Budget> {
        let b = self.at(d);
        (b.today < Budget::DAY - 2 && b.so_far < 970).then_some(Budget { today: b.today + 1, so_far: b.so_far + 1, ..b })
    }
}

/// `2026-12-28T11:00:00+03:00` or with `Z`: seconds since 1970, and the date and the hour as written.
fn moment(s: &str) -> Option<(i64, Date, u8)> {
    let day = Date::parse(s.get(..10)?)?;
    let n = |r: std::ops::Range<usize>| s.get(r)?.parse::<i64>().ok();
    let (h, m) = (n(11..13)?, n(14..16)?);
    let sec = n(17..19).unwrap_or(0);
    if !(0..24).contains(&h) || !(0..60).contains(&m) {
        return None;
    }
    // Fractions of a second may stand before the zone.
    let zone = s.get(19..)?.trim_start_matches(|c: char| c == '.' || c.is_ascii_digit());
    let shift = match zone.as_bytes() {
        [] | [b'Z', ..] => 0,
        [sign @ (b'+' | b'-'), ..] => {
            let v = zone.get(1..3)?.parse::<i64>().ok()? * 60 + zone.get(4..6).and_then(|m| m.parse::<i64>().ok()).unwrap_or(0);
            v * if *sign == b'-' { -60 } else { 60 }
        }
        _ => return None,
    };
    Some((day.days() * 86400 + h * 3600 + m * 60 + sec - shift, day, h as u8))
}
fn num(v: &Value) -> Option<f32> {
    v.as_f64().map(|v| v as f32)
}

/// What the air feels like in the shade, after Steadman: from the temperature, the humidity in percent and the wind in m/s.
fn feels(t: f32, humidity: f32, wind: f32) -> f32 {
    let steam = humidity / 100.0 * 6.105 * (17.27 * t / (237.7 + t)).exp();
    t + 0.33 * steam - 0.70 * wind - 4.0
}
/// `lightrainshowers_day`
fn symbol(s: &str) -> Sky {
    let s = s.split('_').next().unwrap_or("");
    match s {
        _ if s.contains("thunder") => Sky::Storm,
        _ if s.contains("snow") || s.contains("sleet") => Sky::Snow,
        _ if s.contains("rain") => Sky::Rain,
        "clearsky" | "fair" => Sky::Clear,
        "partlycloudy" => Sky::Partly,
        "fog" => Sky::Fog,
        _ => Sky::Cloudy,
    }
}
/// How much a sky says about a day: rain in the afternoon counts for more than a clear morning.
fn weight(s: Sky) -> u8 {
    match s {
        Sky::Clear => 0,
        Sky::Partly => 1,
        Sky::Fog => 2,
        Sky::Cloudy => 3,
        Sky::Rain => 4,
        Sky::Snow => 5,
        Sky::Storm => 6,
    }
}
/// The sky of a day, from those between morning and evening: the one seen most, but a good deal of rain comes first.
fn whole(all: &[Sky]) -> Sky {
    let count = |s: Sky| all.iter().filter(|x| **x == s).count();
    let wet = [Sky::Storm, Sky::Snow, Sky::Rain].into_iter().find(|s| count(*s) * 4 >= all.len().max(1) && count(*s) > 0);
    wet.or_else(|| all.iter().copied().max_by_key(|s| (count(*s), weight(*s)))).unwrap_or(Sky::Cloudy)
}

/// The answer of `locationforecast`. Its times are those of Greenwich: `shift` seconds make them local. `now`: seconds since 1970.
pub fn yr(json: &str, now: i64, shift: impl Fn(i64) -> i64) -> Option<Weather> {
    let v: Value = serde_json::from_str(json).ok()?;
    let all: Vec<(i64, &Value)> = v["properties"]["timeseries"].as_array()?.iter().filter_map(|t| Some((moment(t["time"].as_str()?)?.0, &t["data"]))).collect();
    let place = |t: i64| {
        let l = t + shift(t);
        (Date::from_days(l.div_euclid(86400)), (l.rem_euclid(86400) / 3600) as u8)
    };
    // First by the hour, later by six.
    let part = |d: &Value| ["next_1_hours", "next_6_hours", "next_12_hours"].into_iter().find_map(|k| d[k]["summary"]["symbol_code"].as_str().map(str::to_string));
    let air = |d: &Value| num(&d["instant"]["details"]["air_temperature"]);
    let from = all.iter().rposition(|t| t.0 <= now).unwrap_or(0);
    // An old answer is no weather.
    let (at, first) = all.get(from).filter(|t| (now - t.0).abs() < 6 * 3600)?;
    let d = &first["instant"]["details"];
    let (temp, humidity, wind) = (air(first)?, num(&d["relative_humidity"]), num(&d["wind_speed"]).unwrap_or(0.0));
    let code = part(first)?;
    let (_, hour) = place(*at);
    let day = if code.ends_with("_night") { false } else { code.ends_with("_day") || (7..19).contains(&hour) };
    let hours = all[from..]
        .iter()
        .take_while(|t| t.0 < at + 24 * 3600)
        .filter_map(|(t, d)| {
            let rain = num(&d["next_1_hours"]["details"]["probability_of_precipitation"]).unwrap_or(0.0);
            Some((place(*t).1, air(d)?, symbol(&part(d)?), rain))
        })
        .collect();
    let mut days: Vec<(Date, f32, f32, Vec<Sky>)> = vec![];
    for (t, d) in &all[from..] {
        let (date, hour) = place(*t);
        let Some(a) = air(d) else { continue };
        if days.last().is_none_or(|l| l.0 != date) {
            days.push((date, a, a, vec![]));
        }
        let Some(l) = days.last_mut() else { continue };
        let more = &d["next_6_hours"]["details"];
        // Six hours that reach into the night belong to the next day as well: only what is measured counts there.
        let (low, high) = if hour < 18 { (num(&more["air_temperature_min"]).unwrap_or(a), num(&more["air_temperature_max"]).unwrap_or(a)) } else { (a, a) };
        (l.1, l.2) = (l.1.min(a).min(low), l.2.max(a).max(high));
        if let Some(s) = part(d).filter(|_| (7..21).contains(&hour) || l.3.is_empty()) {
            l.3.push(symbol(&s));
        }
    }
    let days = days.into_iter().map(|(d, l, h, s)| (d, l, h, whole(&s))).collect();
    Some(Weather { temp, feels: feels(temp, humidity.unwrap_or(60.0), wind), wind: wind * 3.6, humidity, sky: symbol(&code), day, hours, days, from: Origin::Yr, rest: None })
}

/// What Yandex is asked. It is the question of its own plugin for smart homes, which the free key is made for.
pub fn question(lat: f64, lon: f64) -> String {
    let q = format!(
        "{{ serverTime weatherByPoint(request: {{ lat: {lat:.4}, lon: {lon:.4} }}) {{ now {{ condition daytime feelsLike temperature windSpeed precProbability }} forecast {{ days {{ time hours {{ time condition temperature precProbability }} summary {{ day {{ condition }} }} }} }} }} }}"
    );
    serde_json::json!({ "query": q }).to_string()
}
fn condition(s: &str) -> Sky {
    match s {
        "CLEAR" => Sky::Clear,
        "PARTLY_CLOUDY" => Sky::Partly,
        "LIGHT_RAIN" | "RAIN" | "HEAVY_RAIN" | "SHOWERS" => Sky::Rain,
        "SLEET" | "LIGHT_SNOW" | "SNOW" | "SNOWFALL" => Sky::Snow,
        "HAIL" | "THUNDERSTORM" | "THUNDERSTORM_WITH_RAIN" | "THUNDERSTORM_WITH_HAIL" => Sky::Storm,
        "FOG" | "MIST" => Sky::Fog,
        _ => Sky::Cloudy,
    }
}
pub fn yandex(json: &str) -> Option<Weather> {
    let v: Value = serde_json::from_str(json).ok()?;
    let v = &v["data"];
    let (now, w) = (moment(v["serverTime"].as_str()?)?.0, &v["weatherByPoint"]);
    let n = &w["now"];
    let temp = num(&n["temperature"])?;
    let chance = |v: &Value| num(&v["precProbability"]).unwrap_or(0.0) * 100.0;
    let (mut hours, mut days) = (vec![], vec![]);
    for d in w["forecast"]["days"].as_array()? {
        let all: Vec<_> = d["hours"].as_array()?.iter().filter_map(|h| Some((moment(h["time"].as_str()?)?, num(&h["temperature"])?, condition(h["condition"].as_str()?), chance(h)))).collect();
        hours.extend(all.iter().filter(|h| h.0 .0 + 3600 > now).map(|h| (h.0 .2, h.1, h.2, h.3)));
        // The hours know best which day it is there.
        let date = all.first().map(|h| h.0 .1).or_else(|| moment(d["time"].as_str()?).map(|m| m.1));
        let (Some(date), false) = (date, all.is_empty()) else { continue };
        let (low, high) = all.iter().fold((f32::MAX, f32::MIN), |m, h| (m.0.min(h.1), m.1.max(h.1)));
        let sky = d["summary"]["day"]["condition"].as_str().map_or_else(|| whole(&all.iter().filter(|h| (7..21).contains(&h.0 .2)).map(|h| h.2).collect::<Vec<_>>()), condition);
        days.push((date, low, high, sky));
    }
    hours.truncate(24);
    Some(Weather {
        temp,
        feels: num(&n["feelsLike"]).unwrap_or(temp),
        wind: num(&n["windSpeed"]).unwrap_or(0.0) * 3.6,
        humidity: None,
        sky: condition(n["condition"].as_str()?),
        day: n["daytime"].as_str() != Some("NIGHT"),
        hours,
        days,
        from: Origin::Yandex,
        rest: None,
    })
}
/// A source that only knows the next days is carried on by another one.
pub fn carry_on(w: &mut Weather, more: &Weather) {
    let Some(last) = w.days.last().map(|d| d.0) else { return };
    let new: Vec<_> = more.days.iter().filter(|d| d.0 > last).copied().collect();
    if !new.is_empty() {
        w.days.extend(new);
        w.rest = Some(more.from);
    }
}
/// Only this may become a part of a request.
pub fn looks_like_a_key(s: &str) -> bool {
    (16..=128).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_times_with_zones() {
        let z = moment("2026-12-28T08:00:00Z").unwrap();
        assert_eq!((z.1, z.2), (Date::new(2026, 12, 28), 8));
        assert_eq!(moment("2026-12-28T11:00:00+03:00").unwrap(), (z.0, z.1, 11));
        assert_eq!(moment("2026-12-28T11:00:00.111484847+03:00").unwrap().0, z.0);
        assert_eq!(moment("2026-12-28T02:30:00-05:30").unwrap().0, z.0);
        for bad in ["", "2026-12-28", "2026-12-28T99:00:00Z", "2026-12-28T08:00:00+x", "2026-12-28T08:00:00+", "завтраТ08:00:00Z"] {
            assert!(moment(bad).is_none(), "{bad}");
        }
    }
    #[test]
    fn reads_yr() {
        let at = |t: &str, a: f32, one: &str, six: &str| {
            let mut d = serde_json::json!({ "instant": { "details": { "air_temperature": a, "relative_humidity": 64.2, "wind_speed": 5.0 } } });
            if !one.is_empty() {
                d["next_1_hours"] = serde_json::json!({ "summary": { "symbol_code": one }, "details": { "precipitation_amount": 0.0 } });
            }
            d["next_6_hours"] = serde_json::json!({ "summary": { "symbol_code": six }, "details": { "air_temperature_max": a + 2.0, "air_temperature_min": a - 1.0 } });
            serde_json::json!({ "time": t, "data": d })
        };
        let j = serde_json::json!({ "properties": { "timeseries": [
            at("2026-12-28T07:00:00Z", 5.0, "fog", "cloudy"), at("2026-12-28T08:00:00Z", 6.5, "partlycloudy_day", "cloudy"), at("2026-12-28T09:00:00Z", 7.0, "lightrainshowers_day", "rain"),
            at("2026-12-28T21:00:00Z", 1.0, "clearsky_night", "fair_night"), at("2026-12-29T06:00:00Z", -2.0, "", "heavysnow"), at("2026-12-29T12:00:00Z", 0.0, "", "heavysnowandthunder"),
        ] } })
        .to_string();
        let now = moment("2026-12-28T08:40:00Z").unwrap().0;
        let w = yr(&j, now, |_| 3 * 3600).unwrap();
        assert_eq!((w.temp, w.wind, w.sky, w.day, w.from), (6.5, 18.0, Sky::Partly, true, Origin::Yr));
        assert!((0.5..3.0).contains(&w.feels), "{}", w.feels);
        // Midnight in Vladikavkaz is nine in the evening in Greenwich.
        assert_eq!(w.hours.iter().map(|h| h.0).collect::<Vec<_>>(), [11, 12, 0, 9]);
        assert_eq!((w.days[0].0, w.days[0].1, w.days[0].2, w.days[0].3), (Date::new(2026, 12, 28), 5.5, 9.0, Sky::Rain));
        assert_eq!((w.days[1].0, w.days[1].3), (Date::new(2026, 12, 29), Sky::Storm));
        assert!(yr(&j, now + 9 * 86400, |_| 0).is_none() && yr("{}", now, |_| 0).is_none() && yr("x", now, |_| 0).is_none());
    }
    /// In the form of the sample in Yandex's own plugin.
    #[test]
    fn reads_yandex() {
        let hour = |d: u8, h: u8, t: i32, c: &str| serde_json::json!({ "time": format!("2026-12-{d}T{h:02}:00:00+03:00"), "condition": c, "temperature": t, "precProbability": 0.35 });
        let day = |d: u8, c: &str| serde_json::json!({ "time": format!("2026-12-{d}T00:00:00+03:00"), "hours": (0..24).map(|h| hour(d, h, h as i32 - 10, c)).collect::<Vec<_>>(), "summary": { "day": { "condition": c } } });
        let j = serde_json::json!({ "data": { "serverTime": "2026-12-28T14:47:26.111484847+03:00", "weatherByPoint": {
            "now": { "condition": "LIGHT_SNOW", "daytime": "NIGHT", "feelsLike": -9, "temperature": -4, "windSpeed": 5.0, "precProbability": 0.8 },
            "forecast": { "days": [day(28, "SNOWFALL"), day(29, "OVERCAST")] } } } });
        let mut w = yandex(&j.to_string()).unwrap();
        assert_eq!((w.temp, w.feels, w.wind, w.sky, w.day, w.humidity), (-4.0, -9.0, 18.0, Sky::Snow, false, None));
        assert_eq!((w.hours.len(), w.hours[0].0, w.hours[0].3.round()), (24, 14, 35.0));
        assert_eq!(w.days, [(Date::new(2026, 12, 28), -10.0, 13.0, Sky::Snow), (Date::new(2026, 12, 29), -10.0, 13.0, Sky::Cloudy)]);
        let more = Weather { days: (27..32).map(|d| (Date::new(2026, 12, 1).add(d - 1), 1.0, 2.0, Sky::Clear)).collect(), from: Origin::OpenMeteo, ..w.clone() };
        carry_on(&mut w, &more);
        assert_eq!((w.days.len(), w.days[1].2, w.days[2].0, w.rest), (4, 13.0, Date::new(2026, 12, 30), Some(Origin::OpenMeteo)));
        assert!(yandex(r#"{"errors":[{"message":"x"}],"data":null}"#).is_none() && yandex("").is_none());
        assert!(serde_json::from_str::<Value>(&question(43.02, 44.68)).unwrap()["query"].as_str().unwrap().contains("lat: 43.0200, lon: 44.6800"));
    }
    #[test]
    fn the_free_requests_last() {
        let d = Date::new(2026, 12, 31);
        let mut b = Budget::default();
        let mut n = 0;
        while let Some(x) = b.take(d) {
            (b, n) = (x, n + 1);
        }
        assert_eq!((n, b.used(d), b.used(d.add(1))), (28, 28, 0));
        assert!(b.take(d.add(1)).is_some_and(|b| b.today == 1 && b.so_far == 1));
        assert!(Budget { so_far: 970, ..b }.take(d).is_none());
    }
    #[test]
    fn another_one_steps_in() {
        use Origin::*;
        assert_eq!(order(Source::Auto, false), [OpenMeteo, Yr]);
        assert_eq!(order(Source::Auto, true), [Yandex, OpenMeteo, Yr]);
        assert_eq!(order(Source::Yr, true), [Yr, OpenMeteo, Yandex]);
        assert_eq!(order(Source::Yandex, false), [OpenMeteo, Yr]);
        assert!(looks_like_a_key("0a1b2c3d-1111-2222-3333-444455556666") && !looks_like_a_key("a\r\nHost: x aaaaaaaaaaaaa") && !looks_like_a_key("short"));
    }
}
