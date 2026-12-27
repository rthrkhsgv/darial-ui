//! Дела, события, будильники и дни рождения: что на какой день приходится и когда напомнить.
use crate::days::{length, Day};
use serde_json::{json, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Birthday,
    Event,
    Todo,
    Alarm,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Every {
    #[default]
    Once,
    Day,
    Workday,
    Week,
    Month,
    Year,
}
impl Kind {
    pub const ALL: [Kind; 4] = [Kind::Todo, Kind::Event, Kind::Alarm, Kind::Birthday];
    fn word(self) -> &'static str {
        match self {
            Kind::Birthday => "birthday",
            Kind::Event => "event",
            Kind::Todo => "todo",
            Kind::Alarm => "alarm",
        }
    }
}
impl Every {
    pub const ALL: [(Every, &'static str, &'static str); 6] = [
        (Every::Once, "once", "Never"),
        (Every::Day, "day", "Every day"),
        (Every::Workday, "workday", "On working days"),
        (Every::Week, "week", "Every week"),
        (Every::Month, "month", "Every month"),
        (Every::Year, "year", "Every year"),
    ];
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub id: u64,
    pub kind: Kind,
    pub title: String,
    pub day: Day,
    /// Минуты от полуночи.
    pub time: Option<u16>,
    pub every: Every,
    /// Дни, в которые дело сделано: у повторяющихся их много.
    pub done: Vec<i64>,
    /// Год рождения известен, и он в `day`.
    pub born: bool,
    /// Отложено до этой минуты; счёт минут от 1970 года по местным часам.
    pub later: Option<i64>,
}
pub fn minutes(d: Day, m: i64) -> i64 {
    d.number() * 1440 + m
}

impl Item {
    pub fn falls(&self, d: Day) -> bool {
        if d < self.day && !(self.kind == Kind::Birthday && !self.born) {
            return false;
        }
        // 31-е число и 29 февраля в коротких месяцах приходятся на последний день.
        let last = |day: u8| d.d == day.min(length(d.y, d.m));
        match self.every {
            Every::Once => d == self.day,
            Every::Day => true,
            Every::Workday => d.weekday() < 5,
            Every::Week => d.weekday() == self.day.weekday(),
            Every::Month => last(self.day.d),
            Every::Year => d.m == self.day.m && last(self.day.d),
        }
    }
    pub fn is_done(&self, d: Day) -> bool {
        self.done.contains(&d.number())
    }
    pub fn toggle(&mut self, d: Day) {
        let n = d.number();
        if self.is_done(d) {
            self.done.retain(|x| *x != n)
        } else {
            self.done.push(n)
        }
        // Прошлогодние отметки ни к чему.
        self.done.retain(|x| *x > n - 400);
    }
    /// Сколько исполняется.
    pub fn age(&self, d: Day) -> Option<i32> {
        (self.kind == Kind::Birthday && self.born && d.y > self.day.y).then_some(d.y - self.day.y)
    }
    /// В какую минуту дня напомнить.
    fn moment(&self) -> Option<i64> {
        match self.kind {
            Kind::Birthday => Some(self.time.unwrap_or(540) as i64),
            _ => self.time.map(|t| t as i64),
        }
    }
    /// Пора ли в промежутке (`from`, `to`]; ответ — день, к которому это относится.
    pub fn due(&self, from: i64, to: i64) -> Option<Day> {
        if let Some(l) = self.later {
            return (l > from && l <= to).then(|| Day::of(l.div_euclid(1440)));
        }
        let m = self.moment()?;
        let (a, b) = (from.div_euclid(1440), to.div_euclid(1440));
        (a.max(b - 2)..=b).rev().map(Day::of).find(|d| self.falls(*d) && !self.is_done(*d) && (from + 1..=to).contains(&minutes(*d, m)))
    }
    /// Ближайшее наступление после `now`, не дальше года.
    pub fn next(&self, now: i64) -> Option<i64> {
        let today = Day::of(now.div_euclid(1440));
        if self.kind != Kind::Birthday && self.time.is_none() {
            return None;
        }
        let at = if self.kind == Kind::Birthday { 0 } else { self.time.unwrap_or(0) as i64 };
        let first = if self.every == Every::Once { self.day.number().max(today.number()) } else { today.number() };
        let last = if self.every == Every::Once { first } else { first + 366 };
        (first..=last).map(Day::of).find(|d| self.falls(*d) && !self.is_done(*d) && minutes(*d, at) > now).map(|d| minutes(d, at))
    }
    fn save(&self) -> Value {
        let every = Every::ALL.iter().find(|e| e.0 == self.every).map_or("once", |e| e.1);
        json!({ "id": self.id, "kind": self.kind.word(), "title": self.title, "day": self.day.iso(), "time": self.time.map(|t| format!("{:02}:{:02}", t / 60, t % 60)), "every": every, "done": self.done, "born": self.born, "later": self.later })
    }
    fn load(v: &Value) -> Option<Item> {
        let time = v["time"].as_str().and_then(|t| t.split_once(':')).and_then(|(h, m)| Some(h.parse::<u16>().ok().filter(|h| *h < 24)? * 60 + m.parse::<u16>().ok().filter(|m| *m < 60)?));
        Some(Item {
            // Из номера складываются пункты меню.
            id: v["id"].as_u64().filter(|id| *id < 1 << 40)?,
            kind: Kind::ALL.into_iter().find(|k| v["kind"] == k.word())?,
            title: v["title"].as_str()?.into(),
            day: Day::parse(v["day"].as_str()?)?,
            time,
            every: Every::ALL.iter().find(|e| v["every"] == e.1).map_or(Every::Once, |e| e.0),
            done: v["done"].as_array().into_iter().flatten().filter_map(Value::as_i64).collect(),
            born: v["born"].as_bool().unwrap_or(false),
            later: v["later"].as_i64(),
        })
    }
}

/// «15:30 позвонить», «позвонить в 9.05»: время и всё остальное.
pub fn split(s: &str) -> (Option<u16>, String) {
    let time = |w: &str| -> Option<u16> {
        let (h, m) = w.split_once([':', '.'])?;
        let (h, m): (u16, u16) = ((1..=2).contains(&h.len()).then_some(h)?.parse().ok()?, (m.len() == 2).then_some(m)?.parse().ok()?);
        (h < 24 && m < 60).then_some(h * 60 + m)
    };
    let mut words: Vec<&str> = s.split_whitespace().collect();
    let Some(n) = words.iter().position(|w| time(w.trim_matches([',', ';'])).is_some()) else { return (None, words.join(" ")) };
    let mut at = time(words[n].trim_matches([',', ';']));
    words.remove(n);
    // «3:30 pm»
    if let Some(half) = words.get(n).map(|w| w.to_lowercase()).filter(|w| w == "pm" || w == "am") {
        at = at.map(|t| t % 720 + if half == "pm" { 720 } else { 0 });
        words.remove(n);
    }
    if n > 0 && matches!(words[n - 1].to_lowercase().as_str(), "в" | "во" | "at" | "um" | "à" | "a" | "alle" | "o" | "saat") {
        words.remove(n - 1);
    }
    (at, words.join(" "))
}
/// «Мама 1970»: год рождения и имя.
pub fn born(s: &str, today: i32) -> (Option<i32>, String) {
    let mut words: Vec<&str> = s.split_whitespace().collect();
    let year = |w: &&str| w.trim_matches(['(', ')', ',', '.']).parse::<i32>().ok().filter(|y| (1900..=today).contains(y));
    match words.iter().position(|w| year(w).is_some()) {
        Some(n) => {
            let y = year(&words[n]);
            words.remove(n);
            (y, words.join(" ").trim_end_matches(',').into())
        }
        None => (None, words.join(" ")),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Book {
    pub items: Vec<Item>,
    /// До какой минуты напоминания уже проверены.
    pub seen: i64,
    pub feasts: bool,
    /// Местные праздники; `None`, пока пользователь не решил сам.
    pub local: Option<bool>,
    /// Будить компьютер ради будильника.
    pub wake: bool,
    /// В какой день уже рассказано, что будет завтра.
    pub told: i64,
}
impl Book {
    pub fn parse(s: &str) -> Book {
        let v: Value = serde_json::from_str(s).unwrap_or_default();
        Book {
            items: v["items"].as_array().into_iter().flatten().filter_map(Item::load).collect(),
            seen: v["seen"].as_i64().unwrap_or(0).max(0),
            feasts: v["feasts"].as_bool().unwrap_or(true),
            local: v["local"].as_bool(),
            wake: v["wake"].as_bool().unwrap_or(false),
            told: v["told"].as_i64().unwrap_or(0),
        }
    }
    pub fn text(&self) -> String {
        json!({ "items": self.items.iter().map(Item::save).collect::<Vec<_>>(), "seen": self.seen, "feasts": self.feasts, "local": self.local, "wake": self.wake, "told": self.told }).to_string()
    }
    /// Всё на этот день: сначала без времени, потом по часам.
    pub fn on(&self, d: Day) -> Vec<&Item> {
        let mut v: Vec<&Item> = self.items.iter().filter(|i| i.falls(d)).collect();
        v.sort_by_key(|i| (i.time.is_some(), i.time, i.kind, i.id));
        v
    }
    /// Записать новое; `None`, если нечего.
    pub fn add(&mut self, kind: Kind, text: &str, day: Day, today: Day) -> Option<u64> {
        let (time, rest) = if kind == Kind::Birthday { (None, text.trim().to_string()) } else { split(text) };
        let (year, title) = if kind == Kind::Birthday { born(&rest, today.y) } else { (None, rest) };
        if title.is_empty() && !(kind == Kind::Alarm && time.is_some()) {
            return None;
        }
        // Будильник без времени не прозвенит никогда.
        let time = time.or((kind == Kind::Alarm).then_some(540));
        let id = self.items.iter().map(|i| i.id).max().unwrap_or(0) + 1;
        let day = year.map_or(day, |y| Day { y, m: day.m, d: day.d.min(length(y, day.m)) });
        let every = if kind == Kind::Birthday { Every::Year } else { Every::Once };
        self.items.push(Item { id, kind, title, day, time, every, done: vec![], born: year.is_some(), later: None });
        Some(id)
    }
    pub fn edit(&mut self, id: u64, text: &str, today: Day) {
        let Some(i) = self.items.iter_mut().find(|i| i.id == id) else { return };
        if i.kind == Kind::Birthday {
            let (y, t) = born(text, today.y);
            if !t.is_empty() {
                i.title = t;
            }
            i.born = y.is_some();
            i.day.y = y.unwrap_or(i.day.y);
        } else {
            let (time, t) = split(text);
            if !t.is_empty() || i.kind == Kind::Alarm {
                i.title = t;
            }
            i.time = time.or(i.time.filter(|_| i.kind == Kind::Alarm));
            i.later = None;
        }
    }
    /// То, что пора показать, и день, к которому это относится.
    pub fn due(&mut self, now: i64) -> Vec<(u64, Day)> {
        // После долгого сна — не всё подряд, а за последние полсуток.
        let from = self.seen.clamp(now - 720, now);
        self.seen = now;
        self.items.iter().filter_map(|i| Some((i.id, i.due(from, now)?))).collect()
    }
    pub fn next(&self, now: i64) -> Option<(&Item, i64)> {
        self.items.iter().filter_map(|i| Some((i, i.next(now)?))).min_by_key(|x| x.1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const T: Day = Day { y: 2026, m: 12, d: 27 };
    fn book() -> Book {
        Book::parse("")
    }
    #[test]
    fn times_are_found_in_the_text() {
        for (s, t, r) in [
            ("15:30 позвонить", Some(930), "позвонить"),
            ("позвонить маме в 9.05", Some(545), "позвонить маме"),
            ("Lunch at 1:15 pm today", Some(795), "Lunch today"),
            ("версия 25.99", None, "версия 25.99"),
            ("просто дело", None, "просто дело"),
            ("7:00", Some(420), ""),
        ] {
            assert_eq!(split(s), (t, r.to_string()), "{s}");
        }
        assert_eq!(born("Мама 1970", 2026), (Some(1970), "Мама".into()));
        assert_eq!(born("Группа 2077", 2026), (None, "Группа 2077".into()));
    }
    #[test]
    fn everything_comes_on_its_day() {
        let mut b = book();
        b.add(Kind::Birthday, "Мама 1970", Day::new(2027, 2, 28), T).unwrap();
        b.add(Kind::Todo, "", T, T).ok_or(()).unwrap_err();
        let n = b.add(Kind::Alarm, "7:00 Подъём", T, T).unwrap();
        b.items.iter_mut().find(|i| i.id == n).unwrap().every = Every::Workday;
        assert_eq!(b.on(Day::new(2030, 2, 28))[0].age(Day::new(2030, 2, 28)), Some(60));
        assert!(b.on(T).is_empty(), "воскресенье");
        assert_eq!(b.on(T.plus(1)).len(), 1);
        let mut m = b.items[1].clone();
        (m.every, m.day) = (Every::Month, Day::new(2027, 1, 31));
        assert!(m.falls(Day::new(2027, 2, 28)) && !m.falls(Day::new(2027, 3, 30)) && m.falls(Day::new(2027, 3, 31)));
        assert_eq!(Book::parse(&b.text()), b);
    }
    #[test]
    fn it_rings_once_and_later() {
        let mut b = book();
        let id = b.add(Kind::Alarm, "7:00", T, T).unwrap();
        b.seen = minutes(T, 400);
        assert!(b.due(minutes(T, 419)).is_empty());
        assert_eq!(b.due(minutes(T, 420)), [(id, T)]);
        assert!(b.due(minutes(T, 421)).is_empty());
        b.items[0].later = Some(minutes(T, 431));
        assert!(b.due(minutes(T, 430)).is_empty());
        assert_eq!(b.due(minutes(T, 433)), [(id, T)]);
        // Компьютер спал через полночь.
        let mut b = book();
        b.add(Kind::Event, "23:50 Поезд", T, T).unwrap();
        b.seen = minutes(T, 1000);
        assert_eq!(b.due(minutes(T.plus(1), 60)).len(), 1);
        // А за неделю старого не показывают.
        b.seen = minutes(T, 1000);
        assert!(b.due(minutes(T.plus(7), 60)).is_empty());
    }
    /// Файл мог оборваться или прийти из чужих рук.
    #[test]
    fn any_file_is_survived() {
        let mut b = book();
        b.add(Kind::Birthday, "Мама 1970", Day::new(2027, 2, 28), T).unwrap();
        b.add(Kind::Alarm, "7:00 Подъём", T, T).unwrap();
        b.items[1].every = Every::Month;
        let s = b.text();
        let try_it = |s: &str| {
            let mut b = Book::parse(s);
            b.due(minutes(T, 500));
            let _ = (b.next(minutes(T, 0)), b.on(T).len());
            b.add(Kind::Todo, "x", T, T);
        };
        for n in (0..s.len()).filter(|n| s.is_char_boundary(*n)) {
            try_it(&s[..n]);
            try_it(&format!("{}9{}", &s[..n], &s[n..]));
        }
        for bad in [
            r#"{"items":[{"id":18446744073709551615,"kind":"todo","title":"","day":"2027-01-01"}]}"#,
            r#"{"items":[{"id":1,"kind":"alarm","title":"","day":"2027-02-31","time":"9999:99"}],"seen":-9223372036854775808}"#,
            r#"{"items":{"a":1},"seen":9223372036854775807}"#,
        ] {
            try_it(bad);
        }
    }
    #[test]
    fn the_next_one() {
        let mut b = book();
        b.add(Kind::Event, "18:00 Ужин", T.plus(3), T).unwrap();
        b.add(Kind::Birthday, "Алан", T.plus(1), T).unwrap();
        assert_eq!(b.next(minutes(T, 0)).map(|x| (x.0.title.as_str(), x.1)), Some(("Алан", minutes(T.plus(1), 0))));
        assert_eq!(b.next(minutes(T.plus(1), 5)).unwrap().0.title, "Ужин");
    }
}
