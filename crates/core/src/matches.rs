//! When those who are followed play, and how it stands. Here is football; other sports are in `sports`. Read from what the site of ESPN itself uses, and for the
//! lower Russian leagues, which ESPN does not know, from what the site of the league, fnl.pro, uses.
use crate::date::{Date, DAY};
use serde::{Deserialize, Serialize};
use serde_json::Value;

const BASE: &str = "https://site.api.espn.com/apis/site/v2/sports/soccer";
const FNL: &str = "https://fnl-app.fnl.pro/api/v1";
/// Its leagues: number, address, name.
const FNL_LEAGUES: [(u32, &str, &str); 3] = [(100, "pari", "Первая лига"), (200, "leon-a", "Вторая лига А"), (300, "leon-b", "Вторая лига Б")];

/// Teams and matches of fnl.pro are `fnl-200-299`: the league, then the number there.
fn fnl(id: &str) -> Option<(u32, u32)> {
    let (league, n) = id.strip_prefix("fnl-")?.split_once('-')?;
    Some((league.parse().ok()?, n.parse().ok()?))
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Team {
    pub id: String,
    pub name: String,
    /// The game or the league, or the club of a player: the same name may stand for several.
    pub at: String,
}
/// A team or somebody who can be chosen, and where they play: `eng.1`, `NBA`, or the team of a player.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    pub team: Team,
    pub league: String,
    /// `basketball`, and its `nba`.
    pub sport: String,
    pub slug: String,
    /// The page that says for whom somebody plays, if that is not known yet.
    pub look: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Stage {
    #[default]
    Ahead,
    Playing,
    /// Between the halves.
    Pause,
    Over,
    /// Postponed or called off.
    Off,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Side {
    pub id: String,
    pub name: String,
    pub goals: Option<u32>,
    /// What stands there when it is no number: `155/6`, `P3`.
    pub mark: String,
    /// Where its sign can be fetched, if the id does not say so.
    pub pic: String,
}
impl Side {
    /// `2`, `155/6`, or nothing before it begins.
    pub fn says(&self) -> String {
        self.goals.map_or_else(|| self.mark.clone(), |n| n.to_string())
    }
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Game {
    pub id: String,
    /// Seconds since 1970, UTC.
    pub at: i64,
    /// The hour is known, not only the day.
    pub timed: bool,
    pub league: String,
    /// `eng.1`, for the board.
    pub slug: String,
    pub home: Side,
    pub away: Side,
    pub stage: Stage,
    /// `67'`
    pub clock: String,
    /// Empty for football.
    pub sport: String,
    /// Its page, if that cannot be known from the rest.
    pub link: String,
}
impl Game {
    pub fn on(&self) -> bool {
        matches!(self.stage, Stage::Playing | Stage::Pause)
    }
    /// Whether it concerns somebody who is followed, or belongs to a tournament that is.
    pub fn has(&self, team: &str) -> bool {
        match crate::sports::whom(team) {
            Some(crate::sports::Whom::All { sport, league }) => self.slug == league && (self.sport == sport || self.sport.is_empty() && sport == "soccer"),
            _ => self.home.id == team || self.away.id == team,
        }
    }
    /// One of those who are followed themselves, not only their tournament.
    pub fn own(&self, teams: &[Team]) -> bool {
        teams.iter().any(|t| !t.id.starts_with("l:") && self.has(&t.id))
    }
    /// It is on, or could be: a match with extra time and penalties takes less than four hours.
    pub fn near(&self, now: i64) -> bool {
        let days = if matches!(self.sport.as_str(), "golf" | "cricket") { 6 } else { 1 };
        self.on() && now - self.at < days * DAY || self.stage == Stage::Ahead && self.timed && (-300..4 * 3600).contains(&(now - self.at))
    }
    /// Against a whole field, not against somebody.
    pub fn alone(&self) -> bool {
        self.away.id.is_empty()
    }
    /// `Chelsea 2 : 1 Fulham`, `Verstappen – Monaco GP · Race, P1`
    pub fn line(&self) -> String {
        let (h, a) = (self.home.says(), self.away.says());
        match (self.alone(), h.is_empty() && a.is_empty()) {
            (false, false) => format!("{} {h} : {a} {}", self.home.name, self.away.name),
            (true, false) => format!("{} – {}, {h}", self.home.name, self.away.name),
            _ => format!("{} – {}", self.home.name, self.away.name),
        }
    }
    /// A goal is news where there are few of them.
    fn counts(&self) -> bool {
        matches!(self.sport.as_str(), "" | "hockey")
    }
    pub fn page(&self) -> String {
        if !self.sport.is_empty() {
            return crate::sports::page(self);
        }
        match fnl(&self.id) {
            Some((l, n)) => format!("https://fnl.pro/{}/matches/{n}", FNL_LEAGUES.iter().find(|x| x.0 == l).map_or("leon-a", |x| x.1)),
            None => format!("https://www.espn.com/soccer/match/_/gameId/{}", self.id),
        }
    }
    pub fn score(&self) -> Option<(u32, u32)> {
        Some((self.home.goals?, self.away.goals?))
    }
}

/// Ids and league names end up in addresses.
pub(crate) fn plain(s: &str) -> bool {
    !s.is_empty() && s.len() < 40 && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}
pub fn schedule_urls(team: &str, now: i64) -> Vec<String> {
    if let Some(w) = crate::sports::whom(team) {
        return crate::sports::urls(w, now);
    }
    if let Some((l, n)) = fnl(team) {
        return ["matchesResult", "calendar"].map(|w| format!("{FNL}/team/{w}?leagueId={l}&teamId={n}")).into();
    }
    if !plain(team) {
        return vec![];
    }
    let u = format!("{BASE}/all/teams/{team}/schedule");
    vec![u.clone(), u + "?fixture=true"]
}
/// The board of a league on the day of this match. Days there begin at midnight in New York.
pub fn board_url(g: &Game) -> Option<String> {
    if !g.sport.is_empty() {
        return crate::sports::board(g);
    }
    if let Some((l, _)) = fnl(&g.id) {
        return Some(format!("{FNL}/center/calendar/matches/slider?leagueId={l}"));
    }
    let d = Date::of(g.at - 5 * 3600).key().replace('-', "");
    plain(&g.slug).then(|| format!("{BASE}/{}/scoreboard?dates={d}", g.slug))
}
/// Where to look for a team or somebody called this. `key`: also in esports.
pub fn search_urls(q: &str, key: bool) -> Vec<String> {
    let russian = q.chars().any(|c| ('а'..='я').contains(&c.to_lowercase().next().unwrap_or(c)));
    let mut v: Vec<_> = FNL_LEAGUES.iter().filter(|_| russian).map(|l| format!("{FNL}/info/teamMap?leagueId={}", l.0)).collect();
    v.extend(crate::sports::search_urls(q, key));
    v
}
/// Teams on such a page. The list of a league holds all of them, so the name is looked for here.
pub fn found(json: &str, url: &str, q: &str) -> Vec<Found> {
    let Some(league) = url.strip_prefix(FNL).and_then(|u| u.rsplit('=').next()?.parse::<u32>().ok()) else { return crate::sports::found(json) };
    let v: Value = serde_json::from_str(json).unwrap_or_default();
    let q = q.trim().to_lowercase();
    let one = |t: &Value| {
        let name = words(&t["teamTitle"]);
        let id = format!("fnl-{league}-{}", t["teamId"].as_u64()?);
        name.to_lowercase().contains(&q).then(|| Found {
            team: Team { id, name, ..Default::default() },
            league: FNL_LEAGUES.iter().find(|l| l.0 == league).map_or("", |l| l.2).into(),
            sport: "soccer".into(),
            ..Default::default()
        })
    };
    v.as_array().into_iter().flatten().filter_map(one).collect()
}
pub fn crest_url(team: &str) -> Option<String> {
    if let Some(w) = crate::sports::whom(team) {
        return crate::sports::face(w);
    }
    if let Some((l, n)) = fnl(team) {
        return Some(format!("https://s3.fnl.pro:9000/fnl/team/team-{l}-{n}"));
    }
    plain(team).then(|| format!("https://a.espncdn.com/i/teamlogos/soccer/500/{team}.png"))
}

pub(crate) fn words(v: &Value) -> String {
    v.as_str().unwrap_or("").chars().filter(|c| !c.is_control()).take(60).collect()
}

/// Matches of a team or of a day; both are written alike. `url` is where the answer came from.
pub fn games(json: &str, url: &str, teams: &[Team]) -> Vec<Game> {
    if let Some((sport, league)) = crate::sports::about(url) {
        return crate::sports::games(json, sport, league, teams);
    }
    if url.starts_with(crate::sports::PANDA) {
        return crate::sports::esports(json);
    }
    let v: Value = serde_json::from_str(json).unwrap_or_default();
    if let Some(all) = v["matches"].as_array() {
        return all.iter().filter_map(fnl_game).collect();
    }
    // The board of one league says only once which it is.
    let (name, slug) = (words(&v["leagues"][0]["name"]), words(&v["leagues"][0]["slug"]));
    let whole = |mut g: Game| {
        if g.slug.is_empty() && plain(&slug) {
            (g.league, g.slug) = (name.clone(), slug.clone());
        }
        g
    };
    v["events"].as_array().into_iter().flatten().filter_map(game).map(whole).collect()
}
fn fnl_game(m: &Value) -> Option<Game> {
    let league = m["leagueId"].as_u64()?;
    let stage = match (m["status"].as_str()?, m["statusExtended"].as_str().unwrap_or("")) {
        ("END", _) => Stage::Over,
        ("BEGIN", "END_FIRST_HALF") => Stage::Pause,
        ("BEGIN", _) => Stage::Playing,
        _ => Stage::Ahead,
    };
    let side = |s: &Value| {
        let goals = s["score"].as_u64().map(|n| n as u32).filter(|_| stage != Stage::Ahead);
        Some(Side { id: format!("fnl-{league}-{}", s["teamId"].as_u64()?), name: words(&s["name"]), goals, ..Default::default() })
    };
    // The hour is that of Moscow. Until it is settled there is only the first of the days it may be.
    let timed = m["date"].is_string();
    let day = if timed { crate::usage::moment(&m["date"])? } else { crate::usage::moment(&m["estimatedDate"])? + 15 * 3600 };
    let clock = words(&m["matchTimeStr"]);
    Some(Game {
        id: format!("fnl-{league}-{}", m["matchId"].as_u64()?),
        at: day - 3 * 3600,
        timed,
        league: FNL_LEAGUES.iter().find(|l| l.0 as u64 == league).map_or("ФНЛ", |l| l.2).into(),
        slug: String::new(),
        home: side(&m["home"])?,
        away: side(&m["guest"])?,
        stage,
        clock: if clock.is_empty() { clock } else { format!("{clock}'") },
        ..Default::default()
    })
}
fn game(e: &Value) -> Option<Game> {
    let id = words(&e["id"]);
    let c = &e["competitions"][0];
    let side = |which: &str| {
        let s = c["competitors"].as_array()?.iter().find(|s| s["homeAway"] == which)?;
        // On the board a score is a word, in a schedule it has parts.
        let goals = s["score"].as_str().or(s["score"]["displayValue"].as_str()).and_then(|n| n.trim().parse().ok());
        let t = &s["team"];
        let name = Some(words(&t["shortDisplayName"])).filter(|n| !n.is_empty()).unwrap_or_else(|| words(&t["displayName"]));
        let id = words(&t["id"]);
        plain(&id).then_some(Side { id, name, goals, ..Default::default() })
    };
    let (home, away) = (side("home")?, side("away")?);
    let s = if c["status"].is_object() { &c["status"] } else { &e["status"] };
    let kind = s["type"]["name"].as_str().unwrap_or("");
    let off = ["POSTPONED", "CANCELED", "CANCELLED", "ABANDONED", "SUSPENDED", "FORFEIT"].iter().any(|k| kind.ends_with(k));
    let stage = match s["type"]["state"].as_str()? {
        _ if off => Stage::Off,
        "in" if kind.ends_with("HALFTIME") => Stage::Pause,
        "in" => Stage::Playing,
        "post" => Stage::Over,
        _ => Stage::Ahead,
    };
    let mut g = Game {
        at: crate::usage::moment(&e["date"])?,
        timed: e["timeValid"].as_bool().or(c["timeValid"].as_bool()).unwrap_or(true),
        league: words(&e["league"]["name"]),
        slug: words(&e["league"]["slug"]),
        clock: words(&s["displayClock"]),
        id: plain(&id).then_some(id)?,
        home,
        away,
        stage,
        ..Default::default()
    };
    if matches!(g.stage, Stage::Ahead | Stage::Off) {
        // The board writes 0 : 0 before it begins.
        (g.home.goals, g.away.goals) = (None, None);
    }
    Some(g)
}

/// What is known of all chosen teams, by time. A match that has just been played is missing from the schedules for a while.
pub fn merge(old: &[Game], new: Vec<Game>, teams: &[Team], now: i64) -> Vec<Game> {
    let mut all: Vec<Game> = vec![];
    for g in new {
        if !all.iter().any(|x| x.id == g.id) {
            // The schedule of a match that is on may not know that yet.
            let was = old.iter().find(|x| x.id == g.id && g.stage == Stage::Ahead && matches!(x.stage, Stage::Playing | Stage::Pause | Stage::Over));
            all.push(was.cloned().unwrap_or(g));
        }
    }
    all.extend(old.iter().filter(|g| g.at > now - 2 * DAY && g.stage != Stage::Ahead && !new_has(&all, &g.id)).cloned().collect::<Vec<_>>());
    all.retain(|g| teams.iter().any(|t| g.has(&t.id)) && g.at > now - 120 * DAY);
    all.sort_by(|a, b| (a.at, &a.id).cmp(&(b.at, &b.id)));
    all
}
fn new_has(all: &[Game], id: &str) -> bool {
    all.iter().any(|x| x.id == id)
}

/// Take over what the board says. Returns the matches in which a goal has been scored or taken back, or that ended.
pub fn update(all: &mut [Game], board: &[Game]) -> Vec<Game> {
    let mut news = vec![];
    for g in all {
        let Some(b) = board.iter().find(|b| b.id == g.id) else { continue };
        let was = (g.stage, g.score());
        (g.at, g.stage, g.home.goals, g.away.goals) = (b.at, b.stage, b.home.goals, b.away.goals);
        g.clock.clone_from(&b.clock);
        g.home.mark.clone_from(&b.home.mark);
        g.away.mark.clone_from(&b.away.mark);
        let goal = g.counts() && was.1.is_some_and(|s| g.score().is_some_and(|n| n != s));
        let over = matches!(was.0, Stage::Playing | Stage::Pause) && g.stage == Stage::Over;
        if goal || over {
            news.push(g.clone());
        }
    }
    news
}

/// The one for the bar: what is on, what has just ended, then what comes next.
/// Those of one's own teams go before the rest of a tournament.
pub fn main<'a>(all: &'a [Game], teams: &[Team], now: i64) -> Option<&'a Game> {
    let on = |g: &&Game| g.on() && g.near(now);
    let over = |g: &&Game| g.stage == Stage::Over && (0..5 * 3600).contains(&(now - g.at));
    let own = |g: &&Game| g.own(teams);
    let today = |g: &&Game| g.stage == Stage::Ahead && (-4 * 3600..12 * 3600).contains(&(g.at - now));
    (all.iter().find(|g| on(g) && own(g)))
        .or_else(|| all.iter().rev().find(|g| over(g) && own(g)))
        .or_else(|| all.iter().find(|g| today(g) && own(g)))
        .or_else(|| all.iter().find(on))
        .or_else(|| all.iter().rev().find(over))
        .or_else(|| all.iter().find(|g| g.stage == Stage::Ahead && g.at > now - 4 * 3600))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn event(id: &str, date: &str, state: &str, name: &str, score: &str) -> String {
        let side = |w: &str, id: &str, n: &str, s: &str| format!(r#"{{"homeAway":"{w}","team":{{"id":"{id}","shortDisplayName":"{n}"}},"score":{s}}}"#);
        let (h, a) = score.split_once('|').unwrap();
        format!(
            r#"{{"id":"{id}","date":"{date}","timeValid":true,"league":{{"name":"English Premier League","slug":"eng.1"}},"competitions":[{{"competitors":[{},{}],"status":{{"displayClock":"45'+2'","type":{{"name":"STATUS_{name}","state":"{state}"}}}}}}]}}"#,
            side("home", "361", "Newcastle", h),
            side("away", "363", "Chelsea", a)
        )
    }
    fn read(e: &[String]) -> Vec<Game> {
        games(&format!(r#"{{"events":[{}]}}"#, e.join(",")), "", &[])
    }
    const AT: i64 = 1798315200; // 2026-12-26T20:00Z

    #[test]
    fn schedules_and_boards_are_read_alike() {
        let g = read(&[
            event("1", "2026-12-26T20:00Z", "pre", "SCHEDULED", "\"0\"|\"0\""),
            event("2", "2026-12-26T20:00Z", "in", "FIRST_HALF", "\"1\"|\"2\""),
            event("3", "2026-12-20T20:00Z", "post", "FULL_TIME", r#"{"value":0.0,"displayValue":"0"}|{"displayValue":"3"}"#),
            event("4", "2026-12-20T20:00Z", "in", "HALFTIME", "\"1\"|\"1\""),
            event("5", "2026-12-20T20:00Z", "post", "POSTPONED", "\"0\"|\"0\""),
            event("../6", "2026-12-20T20:00Z", "post", "FULL_TIME", "\"0\"|\"0\""),
        ]);
        assert_eq!(
            g.iter().map(|g| (g.stage, g.score())).collect::<Vec<_>>(),
            [(Stage::Ahead, None), (Stage::Playing, Some((1, 2))), (Stage::Over, Some((0, 3))), (Stage::Pause, Some((1, 1))), (Stage::Off, None)]
        );
        assert_eq!((g[0].at, g[1].clock.as_str(), g[0].home.name.as_str()), (AT, "45'+2'", "Newcastle"));
        assert!(board_url(&g[0]).unwrap().ends_with("/eng.1/scoreboard?dates=20261226"));
        // Two in the morning in London is still the evening before in New York.
        assert!(board_url(&Game { at: AT + 6 * 3600, ..g[0].clone() }).unwrap().ends_with("20261226"));
        assert!(board_url(&Game { slug: "a/b".into(), ..g[0].clone() }).is_none());
        assert!(["", "[]", r#"{"events":[{},3,{"competitions":[]}]}"#].iter().all(|j| games(j, "", &[]).is_empty()));
    }
    #[test]
    fn the_board_brings_goals() {
        let mut all = read(&[event("1", "2026-12-26T20:00Z", "pre", "SCHEDULED", "null|null")]);
        assert!(all[0].near(AT) && all[0].near(AT + 3600) && !all[0].near(AT - 3600));
        let board = |s: &str, k: &str, n: &str| read(&[event("1", "2026-12-26T20:00Z", s, k, n)]);
        assert!(update(&mut all, &board("in", "FIRST_HALF", "\"0\"|\"0\"")).is_empty(), "the beginning is no goal");
        assert_eq!(update(&mut all, &board("in", "FIRST_HALF", "\"0\"|\"1\"")).len(), 1);
        assert!(update(&mut all, &board("in", "HALFTIME", "\"0\"|\"1\"")).is_empty());
        assert_eq!(update(&mut all, &board("post", "FULL_TIME", "\"0\"|\"1\"")).len(), 1);
        assert!(update(&mut all, &board("post", "FULL_TIME", "\"0\"|\"1\"")).is_empty());
        assert!(!all[0].near(AT + 7200));
        assert_eq!(all[0].slug, "eng.1");
    }
    #[test]
    fn a_schedule_does_not_undo_the_board() {
        let teams = [Team { id: "363".into(), ..Default::default() }];
        let played = read(&[event("1", "2026-12-26T20:00Z", "post", "FULL_TIME", "\"0\"|\"1\"")]);
        let late = read(&[event("1", "2026-12-26T20:00Z", "pre", "SCHEDULED", "null|null"), event("2", "2026-12-30T20:00Z", "pre", "SCHEDULED", "null|null")]);
        let m = merge(&played, late, &teams, AT + 9000);
        assert_eq!(m.iter().map(|g| g.stage).collect::<Vec<_>>(), [Stage::Over, Stage::Ahead]);
        assert_eq!(merge(&played, vec![], &teams, AT + 9000).len(), 1);
        assert!(merge(&played, vec![], &teams, AT + 9 * DAY).is_empty());
        assert!(merge(&m, m.clone(), &[], AT).is_empty());
        // For the bar.
        assert_eq!(main(&m, &[], AT + 9000).unwrap().id, "1");
        assert_eq!(main(&m, &[], AT + DAY).unwrap().id, "2");
        assert!(main(&[], &[], AT).is_none());
    }
    #[test]
    fn a_whole_tournament() {
        let all = [Team { id: "l:soccer:eng.1".into(), ..Default::default() }];
        let e = |id: &str, home: &str, state: &str, name: &str| {
            event(id, "2026-12-26T20:00Z", state, name, "\"1\"|\"0\"")
                .replace(r#""id":"361""#, &format!(r#""id":"{home}""#))
                .replace(r#","league":{"name":"English Premier League","slug":"eng.1"}"#, "")
        };
        let json =
            format!(r#"{{"leagues":[{{"name":"English Premier League","slug":"eng.1"}}],"events":[{},{}]}}"#, e("1", "1", "in", "FIRST_HALF"), e("2", "2", "in", "FIRST_HALF").replace("363", "99"));
        let url = &schedule_urls(&all[0].id, AT)[0];
        assert!(url.ends_with("/soccer/eng.1/scoreboard?limit=300&dates=20261216-20270209"), "{url}");
        let g = merge(&[], games(&json, url, &all), &all, AT);
        assert_eq!(g.iter().map(|g| (g.id.as_str(), g.league.as_str(), g.slug.as_str())).collect::<Vec<_>>(), [("1", "English Premier League", "eng.1"), ("2", "English Premier League", "eng.1")]);
        assert!(board_url(&g[0]).is_some() && !g[0].own(&all));
        // One's own team goes first.
        assert_eq!(main(&g, &all, AT).unwrap().id, "1");
        assert_eq!(main(&g, &[all[0].clone(), Team { id: "2".into(), ..Default::default() }], AT).unwrap().id, "2");
        assert!(merge(&g, g.clone(), &[Team { id: "l:soccer:esp.1".into(), ..Default::default() }], AT).is_empty());
    }
    #[test]
    fn the_russian_leagues_have_their_own_source() {
        let m = |id: u32, date: &str, status: &str, more: &str, time: &str, a: u32, b: u32| {
            format!(
                r#"{{"leagueId":200,"matchId":{id},"status":"{status}","statusExtended":"{more}","matchTimeStr":{time},{date},"home":{{"teamId":299,"name":"Алания","score":{a}}},"guest":{{"teamId":294,"name":"Сибирь","score":{b}}}}}"#
            )
        };
        let json = format!(
            r#"{{"location":{{}},"matches":[{},{},{},{},{{}}]}}"#,
            m(1, r#""date":"2026-11-08 17:00""#, "END", "END", "\"94\"", 4, 1),
            m(2, r#""date":"2026-11-08 17:00""#, "BEGIN", "START_SECOND_HALF", "\"67\"", 1, 0),
            m(3, r#""date":"2026-11-08 17:00""#, "BEGIN", "END_FIRST_HALF", "\"45\"", 1, 0),
            m(4, r#""date":null,"estimatedDate":"2027-03-05""#, "FUTURE", "FUTURE", "null", 0, 0),
        );
        let g = games(&json, "", &[]);
        assert_eq!(
            g.iter().map(|g| (g.stage, g.score(), g.timed)).collect::<Vec<_>>(),
            [(Stage::Over, Some((4, 1)), true), (Stage::Playing, Some((1, 0)), true), (Stage::Pause, Some((1, 0)), true), (Stage::Ahead, None, false)]
        );
        // Five in the evening in Moscow.
        assert_eq!((g[0].at % DAY / 3600, g[1].clock.as_str(), Date::of(g[3].at).key().as_str()), (14, "67'", "2027-03-05"));
        assert_eq!(g[0].page(), "https://fnl.pro/leon-a/matches/1");
        assert!(g[0].has("fnl-200-299") && board_url(&g[1]).unwrap().ends_with("slider?leagueId=200"));
        assert!(schedule_urls("fnl-200-299", 0)[1].ends_with("team/calendar?leagueId=200&teamId=299"));
        assert!(schedule_urls("363", 0)[1].ends_with("all/teams/363/schedule?fixture=true"));
        // Names.
        assert_eq!((search_urls("Алан", false).len(), search_urls("Chelsea", false).len()), (5, 2));
        let f = found(r#"[{"teamId":299,"teamTitle":"Алания"},{"teamId":275,"teamTitle":"Амкар-Пермь"}]"#, &search_urls("алан", false)[1], " алан");
        assert_eq!(
            f,
            [Found {
                team: Team { id: "fnl-200-299".into(), name: "Алания".into(), ..Default::default() }, league: "Вторая лига А".into(), sport: "soccer".into(), ..Default::default()
            }]
        );
    }
}
