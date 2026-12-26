//! Счёт дней без Windows: числа, недели, Пасха, луна и часовые пояса.

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Day {
    pub y: i32,
    pub m: u8,
    pub d: u8,
}
impl Day {
    pub fn new(y: i32, m: u8, d: u8) -> Day {
        Day { y, m, d }
    }
    /// Дней с 1 января 1970.
    pub fn number(self) -> i64 {
        let y = self.y as i64 - (self.m <= 2) as i64;
        let era = y.div_euclid(400);
        let yoe = y.rem_euclid(400);
        let doy = (153 * ((self.m as i64 + 9) % 12) + 2) / 5 + self.d as i64 - 1;
        era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
    }
    pub fn of(n: i64) -> Day {
        let z = n + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let m = if mp < 10 { mp + 3 } else { mp - 9 } as u8;
        Day { y: (yoe + era * 400 + (m <= 2) as i64) as i32, m, d: (doy - (153 * mp + 2) / 5 + 1) as u8 }
    }
    pub fn plus(self, n: i64) -> Day {
        Day::of(self.number() + n)
    }
    /// 0 — понедельник.
    pub fn weekday(self) -> usize {
        (self.number() + 3).rem_euclid(7) as usize
    }
    /// Номер дня в году с единицы.
    pub fn of_year(self) -> i64 {
        self.number() - Day::new(self.y, 1, 1).number() + 1
    }
    /// На `n` месяцев дальше; 31-е становится последним числом.
    pub fn months(self, n: i32) -> Day {
        let all = self.y * 12 + self.m as i32 - 1 + n;
        let (y, m) = (all.div_euclid(12), all.rem_euclid(12) as u8 + 1);
        Day { y, m, d: self.d.min(length(y, m)) }
    }
    pub fn iso(self) -> String {
        format!("{:04}-{:02}-{:02}", self.y, self.m, self.d)
    }
    pub fn parse(s: &str) -> Option<Day> {
        let mut p = s.get(..10)?.split('-');
        let d = Day { y: p.next()?.parse().ok()?, m: p.next()?.parse().ok()?, d: p.next()?.parse().ok()? };
        ((1..=12).contains(&d.m) && d.d >= 1 && d.d <= length(d.y, d.m)).then_some(d)
    }
    /// Номер недели по ISO.
    pub fn week(self) -> i64 {
        let thursday = self.plus(3 - self.weekday() as i64);
        (thursday.of_year() - 1) / 7 + 1
    }
}
pub fn leap(y: i32) -> bool {
    y % 4 == 0 && (y % 100 != 0 || y % 400 == 0)
}
pub fn length(y: i32, m: u8) -> u8 {
    match m {
        2 => 28 + leap(y) as u8,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}
/// Православная Пасха по новому стилю.
pub fn orthodox_easter(y: i32) -> Day {
    let (a, b, c) = (y % 4, y % 7, y % 19);
    let d = (19 * c + 15) % 30;
    let e = (2 * a + 4 * b - d + 34) % 7;
    let n = d + e + 114;
    Day::new(y, (n / 31) as u8, (n % 31 + 1) as u8).plus((y / 100 - y / 400 - 2) as i64)
}

/// Возраст луны в долях месяца: 0 — новолуние, 0.5 — полнолуние.
pub fn moon(d: Day) -> f32 {
    // От новолуния 6 января 2000 в 18:14 по Гринвичу; берётся полдень.
    let t = d.number() as f64 + 0.5 - (10_962.0 + 0.7597);
    (t / 29.530_588_853).rem_euclid(1.0) as f32
}
pub fn moon_name(p: f32) -> &'static str {
    match ((p * 8.0).round() as i32).rem_euclid(8) {
        0 => "New moon",
        1 => "Waxing crescent",
        2 => "First quarter",
        3 => "Waxing moon",
        4 => "Full moon",
        5 => "Waning moon",
        6 => "Last quarter",
        _ => "Waning crescent",
    }
}

/// Сдвиг от Гринвича в секундах по строке POSIX, такой как `EST5EDT,M3.2.0,M11.1.0`.
pub fn offset(tz: &str, unix: i64) -> i64 {
    fn name(s: &str) -> &str {
        if let Some(r) = s.strip_prefix('<') {
            r.split_once('>').map_or("", |p| p.1)
        } else {
            s.trim_start_matches(|c: char| c.is_ascii_alphabetic())
        }
    }
    /// `-3`, `5:30`; ответ в секундах и остаток строки.
    fn time(s: &str) -> (i64, &str) {
        let end = s.find(|c: char| !(c.is_ascii_digit() || matches!(c, ':' | '+' | '-'))).unwrap_or(s.len());
        let (v, rest) = s.split_at(end);
        let neg = v.starts_with('-');
        let secs = v.trim_start_matches(['+', '-']).split(':').zip([3600, 60, 1]).map(|(n, k)| n.parse::<i64>().unwrap_or(0) * k).sum::<i64>();
        (if neg { -secs } else { secs }, rest)
    }
    /// Когда наступает `M3.2.0/2` или `J60`: секунды от начала года по местным часам.
    fn moment(r: &str, y: i32) -> i64 {
        let (d, t) = r.split_once('/').map_or((r, 7200), |(d, t)| (d, time(t).0));
        let first = Day::new(y, 1, 1);
        let day = if let Some(m) = d.strip_prefix('M') {
            let v: Vec<i64> = m.split('.').filter_map(|n| n.parse().ok()).collect();
            let [m, w, wd] = v[..] else { return 0 };
            let start = Day::new(y, m as u8, 1);
            // Здесь воскресенье — ноль, а у нас понедельник.
            let shift = ((wd + 6) % 7 - start.weekday() as i64).rem_euclid(7);
            let mut n = shift + (w - 1) * 7;
            while n >= length(y, m as u8) as i64 {
                n -= 7;
            }
            start.number() - first.number() + n
        } else if let Some(j) = d.strip_prefix('J') {
            let n: i64 = j.parse().unwrap_or(1);
            n - 1 + (leap(y) && n >= 60) as i64
        } else {
            d.parse().unwrap_or(0)
        };
        day * 86400 + t
    }
    let (std, rest) = time(name(tz));
    let std = -std;
    if rest.is_empty() {
        return std;
    }
    let after = name(rest);
    let (dst, rules) = if after.starts_with(',') {
        (std + 3600, after)
    } else {
        let (v, r) = time(after);
        (-v, r)
    };
    let mut r = rules.trim_start_matches(',').split(',');
    let (Some(on), Some(off)) = (r.next(), r.next()) else { return std };
    let y = Day::of((unix + std).div_euclid(86400)).y;
    let start = Day::new(y, 1, 1).number() * 86400;
    let (on, off) = (start + moment(on, y) - std, start + moment(off, y) - dst);
    let summer = if on < off { unix >= on && unix < off } else { unix >= on || unix < off };
    if summer {
        dst
    } else {
        std
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn days_count_both_ways() {
        for (y, m, d, n, w) in [(1970, 1, 1, 0, 3), (2026, 12, 27, 20814, 6), (2024, 2, 29, 19782, 3), (1998, 10, 24, 10523, 5)] {
            let a = Day::new(y, m, d);
            assert_eq!((a.number(), a.weekday(), Day::of(n)), (n, w, a));
        }
        assert_eq!(Day::new(2027, 1, 31).months(1), Day::new(2027, 2, 28));
        assert_eq!(Day::new(2027, 1, 31).months(-1), Day::new(2026, 12, 31));
        assert_eq!((Day::new(2027, 1, 1).week(), Day::new(2026, 12, 28).week(), Day::new(2027, 1, 4).week()), (53, 53, 1));
        assert_eq!((Day::parse("2027-02-29"), Day::parse("2028-02-29")), (None, Some(Day::new(2028, 2, 29))));
    }
    #[test]
    fn easter() {
        for (y, m, d) in [(2024, 5, 5), (2025, 4, 20), (2026, 4, 12), (2027, 5, 2)] {
            assert_eq!(orthodox_easter(y), Day::new(y, m, d));
        }
    }
    #[test]
    fn the_moon() {
        // Полнолуние 24 декабря 2026, новолуние 7 января 2027.
        assert!((moon(Day::new(2026, 12, 24)) - 0.5).abs() < 0.03);
        let n = moon(Day::new(2027, 1, 7));
        assert!(!(0.03..=0.97).contains(&n), "{n}");
        assert_eq!(moon_name(0.99), "New moon");
    }
    #[test]
    fn zones() {
        let (winter, summer) = (1_798_372_800, 1_781_956_800);
        for (tz, w, s) in [
            ("MSK-3", 3.0, 3.0),
            ("EST5EDT,M3.2.0,M11.1.0", -5.0, -4.0),
            ("IST-5:30", 5.5, 5.5),
            ("CET-1CEST,M3.5.0,M10.5.0/3", 1.0, 2.0),
            ("AEST-10AEDT,M10.1.0,M4.1.0/3", 11.0, 10.0),
            ("<+00>0", 0.0, 0.0),
            ("<+0545>-5:45", 5.75, 5.75),
        ] {
            assert_eq!((offset(tz, winter), offset(tz, summer)), ((w * 3600.0) as i64, (s * 3600.0) as i64), "{tz}");
        }
        // Последнее воскресенье марта 2027 — 28-е, в час ночи по Гринвичу.
        let turn = Day::new(2027, 3, 28).number() * 86400 + 3600;
        let cet = "CET-1CEST,M3.5.0,M10.5.0/3";
        assert_eq!((offset(cet, turn - 1), offset(cet, turn)), (3600, 7200));
    }
}
