//! All that is not football: teams of other sports, people who compete by themselves, and esports. Teams and people come from
//! what the site of ESPN uses, esports from PandaScore with a key of the user's own.
use crate::date::{Date, DAY};
use crate::matches::{plain, words, Found, Game, Side, Stage, Team};
use serde_json::Value;

const SITE: &str = "https://site.api.espn.com/apis/site/v2/sports";
const WEB: &str = "https://site.web.api.espn.com/apis/common/v3";
pub const PANDA: &str = "https://api.pandascore.co";
/// Where people compete by themselves, and the league when none is said.
const ALONE: [(&str, &str); 4] = [("tennis", "atp"), ("mma", "ufc"), ("racing", "f1"), ("golf", "pga")];
/// Whose teams have a page with all their games. For the others the games of the league are gone through.
const PAGES: [&str; 4] = ["basketball", "football", "hockey", "baseball"];

/// What an id stands for: `t:basketball:nba:13`, `a:tennis:atp:2383`, `e:126688`, and a whole tournament `l:soccer:uefa.champions` or `l:esports:4197`. Those of football have no colon.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Whom<'a> {
    Team { sport: &'a str, league: &'a str, id: &'a str },
    One { sport: &'a str, league: &'a str, id: &'a str },
    Esports(&'a str),
    All { sport: &'a str, league: &'a str },
}
pub fn whom(id: &str) -> Option<Whom<'_>> {
    let p: Vec<_> = id.split(':').collect();
    if !p.iter().all(|x| plain(x)) {
        return None;
    }
    match p[..] {
        ["t", sport, league, id] => Some(Whom::Team { sport, league, id }),
        ["a", sport, league, id] => Some(Whom::One { sport, league, id }),
        ["e", id] => Some(Whom::Esports(id)),
        ["l", sport, league] => Some(Whom::All { sport, league }),
        _ => None,
    }
}
fn alone(sport: &str) -> bool {
    ALONE.iter().any(|a| a.0 == sport)
}
/// One against the field: a place instead of an opponent.
fn field(sport: &str) -> bool {
    matches!(sport, "racing" | "golf")
}

/// The name of a sport, to be translated.
pub fn sport_name(sport: &str) -> &'static str {
    match sport {
        "" | "soccer" => "Football",
        "basketball" => "Basketball",
        "hockey" => "Ice hockey",
        "baseball" => "Baseball",
        "football" => "American football",
        "tennis" => "Tennis",
        "mma" => "Martial arts",
        "racing" => "Motor racing",
        "golf" => "Golf",
        "rugby" | "rugby-league" => "Rugby",
        "cricket" => "Cricket",
        "volleyball" => "Volleyball",
        "esports" => "Esports",
        _ => "Sport",
    }
}

/// The sport of somebody who is followed.
pub fn sport_of(id: &str) -> &'static str {
    sport_name(match whom(id) {
        Some(Whom::Team { sport, .. } | Whom::One { sport, .. } | Whom::All { sport, .. }) => sport,
        Some(Whom::Esports(_)) => "esports",
        None => "soccer",
    })
}

pub fn urls(w: Whom, now: i64) -> Vec<String> {
    let day = |d: i64| Date::of(now + d * DAY).key().replace('-', "");
    match w {
        Whom::Team { sport, league, id } if PAGES.contains(&sport) => vec![format!("{SITE}/{sport}/{league}/teams/{id}/schedule")],
        Whom::Team { sport, league, .. } => vec![format!("{SITE}/{sport}/{league}/scoreboard?limit=300&dates={}-{}", day(-10), day(21))],
        Whom::One { sport: sport @ ("mma" | "racing"), league, .. } => {
            let (from, to) = if sport == "mma" { (-30, 60) } else { (-10, 30) };
            vec![format!("{SITE}/{sport}/{league}/scoreboard?limit=100&dates={}-{}", day(from), day(to))]
        }
        Whom::One { sport, league, .. } => vec![format!("{SITE}/{sport}/{league}/scoreboard")],
        Whom::All { sport: "esports", league } => vec![format!("{PANDA}/matches?filter[league_id]={league}&sort=-begin_at&per_page=60")],
        Whom::All { sport, league } => {
            // Cups pause for weeks, and in the big leagues somebody plays every evening.
            let (from, to) = match sport {
                "soccer" => (-10, 45),
                "mma" => (-30, 60),
                "racing" | "golf" => (-10, 30),
                "football" => (-7, 14),
                _ => (-3, 7),
            };
            vec![format!("{SITE}/{sport}/{league}/scoreboard?limit=300&dates={}-{}", day(from), day(to))]
        }
        Whom::Esports(id) => vec![format!("{PANDA}/matches?filter[opponent_id]={id}&sort=-begin_at&per_page=30")],
    }
}
pub fn board(g: &Game) -> Option<String> {
    if g.sport == "esports" {
        return Some(format!("{PANDA}/matches?filter[id]={}", g.id.strip_prefix("e-")?));
    }
    if !plain(&g.sport) || !plain(&g.slug) {
        return None;
    }
    let u = format!("{SITE}/{}/{}/scoreboard", g.sport, g.slug);
    // Those last for days, and the board shows what is on.
    Some(if matches!(g.sport.as_str(), "tennis" | "golf" | "racing") { u } else { format!("{u}?limit=300&dates={}", Date::of(g.at - 5 * 3600).key().replace('-', "")) })
}
pub fn page(g: &Game) -> String {
    let n = &g.id;
    match (g.sport.as_str(), g.slug.as_str()) {
        ("esports", _) if g.link.starts_with("https://") => g.link.clone(),
        ("esports", _) => "https://pandascore.co/".into(),
        ("tennis", _) => "https://www.espn.com/tennis/scoreboard".into(),
        ("mma", _) => "https://www.espn.com/mma/fightcenter".into(),
        ("golf", _) => "https://www.espn.com/golf/leaderboard".into(),
        ("racing", l) => format!("https://www.espn.com/{l}/schedule"),
        ("basketball" | "football" | "hockey" | "baseball", l) => format!("https://www.espn.com/{l}/game/_/gameId/{n}"),
        (s, _) => format!("https://www.espn.com/{s}/"),
    }
}
/// A photo of somebody. The signs of teams are named in the answers themselves.
pub fn face(w: Whom) -> Option<String> {
    let Whom::One { sport, id, .. } = w else { return None };
    let sport = if sport == "racing" { "rpm" } else { sport };
    Some(format!("https://a.espncdn.com/i/headshots/{sport}/players/full/{id}.png"))
}
/// Pictures are fetched from nowhere else.
pub fn picture(url: &str) -> bool {
    let host = url.strip_prefix("https://").and_then(|u| u.split('/').next()).unwrap_or("");
    host == "a.espncdn.com" || host == "s.espncdn.com" || host.ends_with(".pandascore.co")
}

// Searching.

pub fn search_urls(q: &str, key: bool) -> Vec<String> {
    let mut v = vec![];
    for q in latin(q) {
        let q = crate::search::encode(&q);
        v.extend([format!("{WEB}/search?type=team&limit=20&query={q}"), format!("{WEB}/search?type=player&limit=8&query={q}")]);
    }
    if key {
        // Of the same organisation one is called Team Spirit there and another only Spirit.
        let q = crate::search::encode(&bare(latin(q).first().map_or(q, |q| q)));
        v.extend([format!("{PANDA}/teams?search[name]={q}&per_page=100"), format!("{PANDA}/players?search[name]={q}&per_page=20"), format!("{PANDA}/leagues?search[name]={q}&per_page=20")]);
    }
    v
}
/// A name without what half of all teams are called, unless nothing else is in it.
fn bare(name: &str) -> String {
    let own = |w: &&str| !["team", "esports", "esport", "gaming", "club"].contains(&w.to_lowercase().as_str());
    let left = name.split_whitespace().filter(own).collect::<Vec<_>>().join(" ");
    if left.is_empty() {
        name.trim().into()
    } else {
        left
    }
}
/// How close a name is to what was typed; less is closer.
fn far(name: &str, q: &str) -> usize {
    let (name, q) = (name.to_lowercase(), bare(q));
    let (bare, q) = (bare(&name), q.as_str());
    match () {
        _ if name == q || bare == q => 0,
        _ if bare.starts_with(&format!("{q} ")) => 1,
        _ if name.split_whitespace().any(|w| w == q) => 2,
        _ if name.starts_with(q) => 3,
        _ if name.contains(q) => 4,
        _ => 5,
    }
}
/// The closest first, and not so many of one sport or game that the others find no room.
pub fn arrange(mut all: Vec<Found>, q: &str) -> Vec<Found> {
    let typed = q.trim().to_lowercase();
    let known: Vec<_> = latin(q).iter().map(|q| q.to_lowercase()).chain([typed]).collect();
    let far = |f: &Found| known.iter().map(|q| far(&f.team.name, q)).min().unwrap_or(9);
    // Of one kind the third and those after it stand behind all others.
    all.sort_by_key(|f| (far(f), f.team.name.chars().count()));
    let mut seen = std::collections::BTreeMap::<(String, String), usize>::new();
    let mut out: Vec<(usize, Found)> = vec![];
    for f in all {
        let kind = (f.sport.clone(), if f.sport == "esports" { f.slug.clone() } else { String::new() });
        let n = seen.entry(kind).or_default();
        *n += 1;
        out.push((far(&f).min(3) / 3 + (*n - 1) / 2, f));
    }
    out.sort_by_key(|x| x.0);
    out.into_iter().map(|x| x.1).collect()
}
/// Somebody who plays for a team is followed through it. If the search does not say which, this page does.
pub fn asks_team(sport: &str, league: &str, id: &str) -> Option<String> {
    (plain(sport) && plain(league) && plain(id)).then(|| format!("{WEB}/sports/{sport}/{league}/athletes/{id}"))
}
pub fn team_of(json: &str, f: &Found) -> Option<Found> {
    let v: Value = serde_json::from_str(json).ok()?;
    let t = &v["athlete"]["team"];
    let (id, name) = (words(&t["id"]), words(&t["displayName"]));
    plain(&id).then(|| Found { team: Team { id: team_id(&f.sport, &f.slug, &id), name: f.team.name.clone(), at: name.clone() }, league: name, look: None, ..f.clone() })
}
fn team_id(sport: &str, league: &str, id: &str) -> String {
    if sport == "soccer" {
        id.into()
    } else {
        format!("t:{sport}:{league}:{id}")
    }
}
/// The last part of `s:40~l:46~a:1966`, or the plain id.
fn number(v: &Value, kind: &str) -> String {
    let uid = v["uid"].as_str().unwrap_or("").split('~').find_map(|p| p.strip_prefix(kind)?.strip_prefix(':')).unwrap_or("").to_string();
    if plain(&uid) {
        uid
    } else {
        words(&v["id"])
    }
}
fn league_name(slug: &str) -> String {
    if slug.contains('.') || slug.len() > 5 {
        slug.replace('-', " ")
    } else {
        slug.to_uppercase()
    }
}
/// Teams and people in an answer to a search.
pub fn found(json: &str) -> Vec<Found> {
    let v: Value = serde_json::from_str(json).unwrap_or_default();
    if let Some(all) = v.as_array() {
        return all.iter().filter_map(gamer).collect();
    }
    v["items"].as_array().into_iter().flatten().filter_map(item).collect()
}
fn item(t: &Value) -> Option<Found> {
    let (sport, mut slug, name) = (words(&t["sport"]), words(&t["league"]), words(&t["displayName"]));
    let person = t["type"] == "player";
    if let (true, Some(a)) = (slug.is_empty(), ALONE.iter().find(|a| a.0 == sport)) {
        slug = a.1.into();
    }
    if name.is_empty() || !plain(&sport) || !plain(&slug) {
        return None;
    }
    let one = |id: String, league: String, look| Some(Found { team: Team { id, name: name.clone(), at: league.clone() }, league, sport: sport.clone(), slug: slug.clone(), look });
    if !person {
        let id = number(t, "t");
        let league = if sport == "soccer" { slug.clone() } else { league_name(&slug) };
        return if plain(&id) && !alone(&sport) { one(team_id(&sport, &slug, &id), league, None) } else { None };
    }
    let id = number(t, "a");
    if !plain(&id) {
        return None;
    }
    if alone(&sport) {
        return one(format!("a:{sport}:{slug}:{id}"), league_name(&slug), None);
    }
    let of = t["teamRelationships"].as_array().into_iter().flatten().map(|r| &r["core"]).find(|c| plain(&words(&c["id"])));
    match of {
        Some(c) => one(team_id(&sport, &slug, &words(&c["id"])), words(&c["displayName"]), None),
        None => one(String::new(), String::new(), asks_team(&sport, &slug, &id)),
    }
}
fn gamer(t: &Value) -> Option<Found> {
    let game = words(&t["videogame"]["name"]);
    if !game.is_empty() {
        let (id, name) = (t["id"].as_u64()?, words(&t["name"]));
        return (!name.is_empty()).then(|| Found { team: Team { id: format!("l:esports:{id}"), name, at: game.clone() }, league: game, sport: "esports".into(), slug: "leagues".into(), look: None });
    }
    // A player is followed through the team.
    let of = t.get("current_team");
    let id = of.unwrap_or(t)["id"].as_u64()?;
    let game = words(&t["current_videogame"]["name"]);
    let league = of.map_or(game.clone(), |of| format!("{} · {game}", words(&of["name"])));
    let name = words(&t["name"]);
    // Whoever has played nothing for years is in no game.
    (!name.is_empty() && !game.is_empty()).then(|| Found { team: Team { id: format!("e:{id}"), name, at: game.clone() }, league, sport: "esports".into(), slug: game, ..Default::default() })
}

/// Names as they are written in Russian and what the source calls them, when it is more than other letters.
const NAMES: [(&str, &str); 66] = [
    ("реал мадрид", "real madrid"),
    ("реал", "real madrid"),
    ("барселона", "barcelona"),
    ("барса", "barcelona"),
    ("атлетико", "atletico madrid"),
    ("челси", "chelsea"),
    ("ливерпуль", "liverpool"),
    ("арсенал", "arsenal"),
    ("тоттенхэм", "tottenham"),
    ("манчестер сити", "manchester city"),
    ("манчестер юнайтед", "manchester united"),
    ("ньюкасл", "newcastle"),
    ("бавария", "bayern munich"),
    ("боруссия", "borussia dortmund"),
    ("ювентус", "juventus"),
    ("милан", "ac milan"),
    ("интер", "internazionale"),
    ("наполи", "napoli"),
    ("рома", "as roma"),
    ("псж", "paris saint-germain"),
    ("галатасарай", "galatasaray"),
    ("фенербахче", "fenerbahce"),
    ("бешикташ", "besiktas"),
    ("зенит", "zenit"),
    ("спартак", "spartak moscow"),
    ("цска", "cska moscow"),
    ("локомотив", "lokomotiv moscow"),
    ("краснодар", "krasnodar"),
    ("лейкерс", "lakers"),
    ("селтикс", "celtics"),
    ("уорриорз", "warriors"),
    ("чикаго буллз", "chicago bulls"),
    ("буллз", "bulls"),
    ("майами", "miami heat"),
    ("денвер", "denver nuggets"),
    ("никс", "knicks"),
    ("рейнджерс", "rangers"),
    ("вашингтон", "washington capitals"),
    ("питтсбург", "pittsburgh penguins"),
    ("леброн", "lebron james"),
    ("джеймс", "lebron james"),
    ("карри", "stephen curry"),
    ("дончич", "luka doncic"),
    ("йокич", "nikola jokic"),
    ("джокович", "djokovic"),
    ("алькарас", "alcaraz"),
    ("синнер", "sinner"),
    ("надаль", "nadal"),
    ("зверев", "alexander zverev"),
    ("циципас", "tsitsipas"),
    ("свёнтек", "swiatek"),
    ("швёнтек", "swiatek"),
    ("ферстаппен", "verstappen"),
    ("хэмилтон", "lewis hamilton"),
    ("хэмильтон", "lewis hamilton"),
    ("леклер", "leclerc"),
    ("норрис", "norris"),
    ("алонсо", "fernando alonso"),
    ("макгрегор", "mcgregor"),
    ("джон джонс", "jon jones"),
    ("топурия", "topuria"),
    ("чимаев", "chimaev"),
    ("перейра", "alex pereira"),
    ("месси", "messi"),
    ("роналду", "ronaldo"),
    ("холанд", "haaland"),
];
/// What to ask for: the name itself, and one in Russian letters in Latin ones.
fn latin(q: &str) -> Vec<String> {
    let low = q.trim().to_lowercase();
    if !low.chars().any(|c| ('а'..='я').contains(&c) || c == 'ё') {
        return vec![q.trim().into()];
    }
    let known = NAMES.iter().find(|n| n.0 == low).or_else(|| NAMES.iter().find(|n| low.chars().count() >= 4 && n.0.starts_with(&low)));
    if let Some(n) = known {
        return vec![n.1.into()];
    }
    vec![low.chars().map(sound).collect()]
}
fn sound(c: char) -> String {
    const ALL: &str = "а=a б=b в=v г=g д=d е=e ё=e ж=zh з=z и=i й=y к=k л=l м=m н=n о=o п=p р=r с=s т=t у=u ф=f х=kh ц=ts ч=ch ш=sh щ=shch ъ= ы=y ь= э=e ю=yu я=ya";
    ALL.split(' ').find_map(|p| p.strip_prefix(c)?.strip_prefix('=')).map_or_else(|| c.to_string(), str::to_string)
}

// Reading.

/// The sport and the league an address asks about.
pub fn about(url: &str) -> Option<(&str, &str)> {
    let mut p = url.strip_prefix(SITE)?.split(['/', '?']).skip(1);
    let (sport, league) = (p.next()?, p.next()?);
    (sport != "soccer").then_some((sport, league))
}
/// All games in an answer; of races and tournaments only what concerns those who are followed.
pub fn games(json: &str, sport: &str, slug: &str, teams: &[Team]) -> Vec<Game> {
    let v: Value = serde_json::from_str(json).unwrap_or_default();
    let league = [&v["leagues"][0]["abbreviation"], &v["leagues"][0]["name"]].into_iter().map(words).find(|n| !n.is_empty() && n.chars().count() < 12).unwrap_or_else(|| league_name(slug));
    let all = teams.iter().any(|t| whom(&t.id) == Some(Whom::All { sport, league: slug }));
    let mut out = vec![];
    for e in v["events"].as_array().into_iter().flatten() {
        let groups = e["groupings"].as_array().into_iter().flatten().flat_map(|g| g["competitions"].as_array().into_iter().flatten());
        let last = e["competitions"].as_array().map_or(0, Vec::len);
        for (n, c) in e["competitions"].as_array().into_iter().flatten().chain(groups).enumerate() {
            if field(sport) {
                out.extend(placed(e, c, sport, slug, &league, teams));
            } else {
                let g = duel(e, c, sport, slug, &league, teams);
                // Of an evening of fights whoever follows them all sees the main one, which comes last.
                let ours = |g: &Game| sport != "mma" || !all || n + 1 == last || teams.iter().any(|t| !t.id.starts_with("l:") && g.has(&t.id));
                out.extend(g.filter(ours));
            }
        }
    }
    out
}
fn stage(s: &Value) -> Option<Stage> {
    let kind = s["type"]["name"].as_str().unwrap_or("");
    let off = ["POSTPONED", "CANCELED", "CANCELLED", "ABANDONED", "SUSPENDED", "FORFEIT"].iter().any(|k| kind.ends_with(k));
    Some(match s["type"]["state"].as_str()? {
        _ if off => Stage::Off,
        "in" if kind.ends_with("HALFTIME") || kind.ends_with("END_PERIOD") => Stage::Pause,
        "in" => Stage::Playing,
        "post" => Stage::Over,
        _ => Stage::Ahead,
    })
}
/// `3 · 4:21` where there are quarters, `Top 5th` where there are none.
fn clock(s: &Value, sport: &str) -> String {
    let (n, t) = (s["period"].as_u64().unwrap_or(0), words(&s["displayClock"]));
    match sport {
        "rugby" | "rugby-league" => t,
        "baseball" => words(&s["type"]["shortDetail"]).chars().take(12).collect(),
        "cricket" | "tennis" | "golf" => String::new(),
        "volleyball" | "racing" => {
            if n > 0 {
                n.to_string()
            } else {
                String::new()
            }
        }
        _ if n == 0 => t,
        _ if t.is_empty() || t == "0.0" || t == "0:00" => n.to_string(),
        _ => format!("{n} · {t}"),
    }
}
fn name(t: &Value, sport: &str) -> String {
    let short = if sport == "cricket" { String::new() } else { words(&t["shortDisplayName"]) };
    [short, words(&t["displayName"]), words(&t["fullName"])].into_iter().find(|n| !n.is_empty()).unwrap_or_default()
}
fn when(e: &Value, c: &Value) -> Option<(i64, bool)> {
    let at = crate::usage::moment(&c["date"]).or_else(|| crate::usage::moment(&e["date"]))?;
    Some((at, c["timeValid"].as_bool().unwrap_or(true)))
}
fn duel(e: &Value, c: &Value, sport: &str, slug: &str, league: &str, teams: &[Team]) -> Option<Game> {
    let all = c["competitors"].as_array().filter(|a| a.len() == 2)?;
    let s = if c["status"].is_object() { &c["status"] } else { &e["status"] };
    let stage = stage(s)?;
    let begun = !matches!(stage, Stage::Ahead | Stage::Off);
    let side = |s: &Value| {
        // Two who play together: `3782-261`. Whoever of them is followed stands for both.
        let pair = s["roster"].is_object();
        let person = pair || s["athlete"].is_object();
        let t = if pair {
            &s["roster"]
        } else if person {
            &s["athlete"]
        } else {
            &s["team"]
        };
        let (mut id, name) = (words(&s["id"]), name(t, sport));
        let ours = |id: &&str| teams.iter().any(|t| whom(&t.id) == Some(Whom::One { sport, league: slug, id }));
        if let Some(one) = id.split('-').find(ours).filter(|_| pair).map(str::to_string) {
            id = one;
        }
        if !plain(&id) || name.is_empty() {
            return None;
        }
        let pic = [&t["logo"], &t["logos"][0]["href"]].into_iter().filter_map(Value::as_str).find(|u| picture(u)).unwrap_or("").to_string();
        let mut x = Side { id: format!("{}:{sport}:{slug}:{id}", if person { "a" } else { "t" }), name, pic, ..Default::default() };
        if begun {
            // On the board a score is a word, in a schedule it has parts.
            let score = s["score"].as_str().or(s["score"]["displayValue"].as_str()).unwrap_or("").trim();
            x.goals = score.parse().ok();
            if x.goals.is_none() {
                x.mark = score.split_whitespace().next().unwrap_or("").chars().take(8).collect();
            }
            if sport == "mma" && stage == Stage::Over {
                x.mark = if s["winner"] == true { "W" } else { "L" }.into();
            }
        }
        Some(x)
    };
    let first = all.iter().position(|s| s["homeAway"] == "home").or_else(|| all.iter().position(|s| s["order"] == 1)).unwrap_or(0);
    let (mut home, mut away) = (side(&all[first])?, side(&all[1 - first])?);
    let mut clock = if begun && stage != Stage::Over { clock(s, sport) } else { String::new() };
    if sport == "tennis" && begun {
        let sets = |s: &Value| s["linescores"].as_array().into_iter().flatten().filter_map(|l| Some((l["value"].as_f64()? as u32, l["winner"] == true))).collect::<Vec<_>>();
        let (h, a) = (sets(&all[first]), sets(&all[1 - first]));
        (home.goals, away.goals) = (Some(h.iter().filter(|x| x.1).count() as u32), Some(a.iter().filter(|x| x.1).count() as u32));
        if let (Some(h), Some(a), true) = (h.last(), a.last(), stage != Stage::Over) {
            clock = format!("{}–{}", h.0, a.0);
        }
    }
    let (at, timed) = when(e, c)?;
    // A fight and a match of tennis belong to an evening or a tournament, a game of teams to a league.
    let league = if alone(sport) { words(&e["shortName"]) } else { league.into() };
    let id = words(&c["id"]);
    Some(Game { id: plain(&id).then_some(id)?, at, timed, league, slug: slug.into(), home, away, stage, clock, sport: sport.into(), link: String::new() })
}
/// A race or a tournament, once for everybody who is followed in it.
fn placed(e: &Value, c: &Value, sport: &str, slug: &str, league: &str, teams: &[Team]) -> Vec<Game> {
    let kind = words(&c["type"]["abbreviation"]);
    let (id, event) = (words(&c["id"]), [words(&e["shortName"]), words(&e["name"])].into_iter().find(|n| !n.is_empty()).unwrap_or_default());
    let s = if c["status"].is_object() { &c["status"] } else { &e["status"] };
    let (Some(stage), Some((at, timed)), true) = (stage(s), when(e, c), plain(&id) && !kind.starts_with("FP")) else { return vec![] };
    let all = c["competitors"].as_array().map_or(&[][..], |a| a);
    let what = if sport == "racing" && !kind.is_empty() { format!("{event} · {kind}") } else { event };
    let one = |t: &Team| {
        let (s1, l1, who) = match whom(&t.id)? {
            Whom::One { sport, league, id } => (sport, league, id),
            Whom::All { sport, league } => (sport, league, ""),
            _ => return None,
        };
        // The whole of it is told by who leads.
        let place = if who.is_empty() { (!all.is_empty()).then(|| all.iter().position(|x| x["order"] == 1).unwrap_or(0)) } else { all.iter().position(|x| x["id"] == who) };
        // Before it begins nobody may be named yet.
        if (s1, l1) != (sport, slug) || place.is_none() && !all.is_empty() {
            return None;
        }
        let mut home = Side { id: t.id.clone(), name: t.name.clone(), ..Default::default() };
        if let (Some(n), false) = (place, matches!(stage, Stage::Ahead | Stage::Off)) {
            let n = all[n]["order"].as_u64().filter(|n| *n > 0).unwrap_or(n as u64 + 1);
            let leads = &all[place.unwrap_or(0)]["athlete"];
            home.mark = if who.is_empty() { [&leads["shortName"], &leads["displayName"]].into_iter().map(words).find(|n| !n.is_empty()).unwrap_or_default() } else { format!("P{n}") };
        }
        let away = Side { name: what.clone(), ..Default::default() };
        let clock = if matches!(stage, Stage::Playing | Stage::Pause) { clock(s, sport) } else { String::new() };
        Some(Game {
            id: if who.is_empty() { id.clone() } else { format!("{id}-{who}") },
            at,
            timed,
            league: league.into(),
            slug: slug.into(),
            home,
            away,
            stage,
            clock,
            sport: sport.into(),
            link: String::new(),
        })
    };
    teams.iter().filter_map(one).collect()
}

/// Matches as PandaScore tells them.
pub fn esports(json: &str) -> Vec<Game> {
    let v: Value = serde_json::from_str(json).unwrap_or_default();
    v.as_array().into_iter().flatten().filter_map(esport).collect()
}
fn esport(m: &Value) -> Option<Game> {
    let stage = match m["status"].as_str()? {
        "running" => Stage::Playing,
        "finished" => Stage::Over,
        "canceled" | "postponed" => Stage::Off,
        _ => Stage::Ahead,
    };
    let side = |n: usize| {
        let o = &m["opponents"][n]["opponent"];
        let id = o["id"].as_u64()?;
        let goals = m["results"].as_array()?.iter().find(|r| r["team_id"].as_u64().or(r["player_id"].as_u64()) == Some(id)).and_then(|r| r["score"].as_u64()).map(|n| n as u32);
        let pic = o["image_url"].as_str().filter(|u| picture(u)).unwrap_or("").to_string();
        Some(Side { id: format!("e:{id}"), name: words(&o["name"]), goals: goals.filter(|_| matches!(stage, Stage::Playing | Stage::Over)), pic, ..Default::default() })
    };
    let at = crate::usage::moment(&m["begin_at"]).or_else(|| crate::usage::moment(&m["scheduled_at"]))?;
    let league = [words(&m["videogame"]["name"]), words(&m["league"]["name"])].into_iter().filter(|n| !n.is_empty()).collect::<Vec<_>>().join(" · ");
    let stream = m["streams_list"].as_array().into_iter().flatten().filter(|s| s["main"] == true).find_map(|s| s["raw_url"].as_str());
    let link = stream.filter(|u| ["https://www.twitch.tv/", "https://www.youtube.com/"].iter().any(|h| u.starts_with(h))).unwrap_or("").to_string();
    Some(Game {
        id: format!("e-{}", m["id"].as_u64()?),
        at,
        timed: true,
        league,
        slug: m["league_id"].as_u64().or(m["league"]["id"].as_u64()).map_or(String::new(), |n| n.to_string()),
        home: side(0)?,
        away: side(1)?,
        stage,
        clock: String::new(),
        sport: "esports".into(),
        link,
    })
}
/// Only this may become a part of an address.
pub fn looks_like_a_key(key: &str) -> bool {
    (20..=100).contains(&key.len()) && key.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::matches::board_url;
    fn team(id: &str) -> Team {
        Team { id: id.into(), name: "Us".into(), ..Default::default() }
    }
    /// Cut down from real answers.
    fn event(name: &str, more: &str) -> String {
        format!(r#"{{"leagues":[{{"abbreviation":"NBA"}}],"events":[{{"date":"2026-12-28T18:00Z","name":"{name}","shortName":"{name}",{more}}}]}}"#)
    }

    #[test]
    fn whoever_is_followed() {
        assert_eq!(whom("t:basketball:nba:13"), Some(Whom::Team { sport: "basketball", league: "nba", id: "13" }));
        assert_eq!(whom("a:tennis:atp:2383"), Some(Whom::One { sport: "tennis", league: "atp", id: "2383" }));
        assert_eq!(whom("e:126688"), Some(Whom::Esports("126688")));
        for no in ["363", "fnl-200-299", "", "t:a:b", "t:../x:y:1", "x:1", "e:"] {
            assert_eq!(whom(no), None, "{no}");
        }
        // 2026-12-28T12:00Z
        let at = 1798459200;
        assert!(urls(whom("t:hockey:nhl:23").unwrap(), at)[0].ends_with("/hockey/nhl/teams/23/schedule"));
        assert!(urls(whom("a:mma:ufc:1").unwrap(), at)[0].ends_with("/mma/ufc/scoreboard?limit=100&dates=20261128-20270226"));
        assert!(urls(whom("e:5").unwrap(), at)[0].contains("filter[opponent_id]=5"));
        assert_eq!(about(&urls(whom("a:tennis:wta:1").unwrap(), at)[0]), Some(("tennis", "wta")));
        assert_eq!(about("https://site.api.espn.com/apis/site/v2/sports/soccer/eng.1/scoreboard?dates=1"), None);
        assert!(picture("https://a.espncdn.com/i/x.png") && picture("https://cdn.pandascore.co/x.png") && !picture("https://evil.co/a.espncdn.com") && !picture("http://a.espncdn.com/x"));
    }
    #[test]
    fn names_in_russian_letters() {
        for (q, want) in [("Овечкин", "ovechkin"), ("Махачев", "makhachev"), ("Лейкерс", "lakers"), ("ферстап", "verstappen"), ("Lakers", "Lakers"), ("Щукин Ъ", "shchukin ")]
        {
            assert_eq!(latin(q), [want], "{q}");
        }
        assert_eq!((search_urls("Lakers", false).len(), search_urls("spirit", true).len()), (2, 5));
    }
    #[test]
    fn a_game_of_teams() {
        let side = |w: &str, id: u32, n: &str, s: u32| {
            format!(r#"{{"id":"{id}","homeAway":"{w}","team":{{"shortDisplayName":"{n}","logo":"https://a.espncdn.com/i/{id}.png"}},"score":{{"displayValue":"{s}"}}}}"#)
        };
        let json = |state: &str, kind: &str| {
            let c = format!(
                r#""competitions":[{{"id":"401","date":"2026-12-28T18:00Z","status":{{"period":3,"displayClock":"4:21","type":{{"state":"{state}","name":"{kind}"}}}},"competitors":[{},{}]}}]"#,
                side("away", 9, "Warriors", 88),
                side("home", 13, "Lakers", 91)
            );
            event("x", &c)
        };
        let g = games(&json("in", "STATUS_IN_PROGRESS"), "basketball", "nba", &[]).remove(0);
        assert_eq!((g.line().as_str(), g.clock.as_str(), g.league.as_str()), ("Lakers 91 : 88 Warriors", "3 · 4:21", "NBA"));
        assert!(g.has("t:basketball:nba:13") && !g.alone() && g.home.pic.ends_with("/13.png"));
        assert!(board_url(&g).unwrap().ends_with("/basketball/nba/scoreboard?limit=300&dates=20261228"));
        assert_eq!(g.page(), "https://www.espn.com/nba/game/_/gameId/401");
        // Points are no goals, the end is news.
        let mut all = vec![Game { home: Side { goals: Some(80), ..g.home.clone() }, ..g.clone() }];
        assert!(crate::matches::update(&mut all, std::slice::from_ref(&g)).is_empty());
        assert_eq!(crate::matches::update(&mut all, &games(&json("post", "STATUS_FINAL"), "basketball", "nba", &[])).len(), 1);
        let g = games(&json("pre", "STATUS_SCHEDULED"), "basketball", "nba", &[]).remove(0);
        assert_eq!((g.line().as_str(), g.stage, g.score()), ("Lakers – Warriors", Stage::Ahead, None));
    }
    #[test]
    fn tennis_counts_sets() {
        let one = |w: &str, id: &str, who: &str, l: &str| format!(r#"{{"id":"{id}","homeAway":"{w}",{who},"linescores":[{l}]}}"#);
        let json = event(
            "Open",
            &format!(
                r#""groupings":[{{"competitions":[{{"id":"7","date":"2026-12-28T18:00Z","status":{{"type":{{"state":"in","name":"STATUS_IN_PROGRESS"}}}},"competitors":[{},{}]}}]}}]"#,
                one("home", "630", r#""athlete":{"displayName":"Ana"}"#, r#"{"value":2,"winner":false},{"value":7,"winner":true},{"value":5}"#),
                one("away", "3782-261", r#""roster":{"shortDisplayName":"C. A / R. N"}"#, r#"{"value":6,"winner":true},{"value":5,"winner":false},{"value":1}"#),
            ),
        );
        let g = games(&json, "tennis", "atp", &[team("a:tennis:atp:261")]).remove(0);
        assert_eq!((g.score(), g.clock.as_str(), g.league.as_str()), (Some((1, 1)), "5–1", "Open"));
        assert!(g.has("a:tennis:atp:261") && g.away.name == "C. A / R. N");
        assert!(board_url(&g).unwrap().ends_with("/tennis/atp/scoreboard"));
    }
    #[test]
    fn fights_and_overs() {
        let c = |sport: &str, more: &str, a: &str, b: &str| {
            let json = event("UFC 330", &format!(r#""competitions":[{{"id":"1","date":"2026-12-28T18:00Z","status":{{"type":{{"state":"post","name":"{more}"}}}},"competitors":[{a},{b}]}}]"#));
            games(&json, sport, "ufc", &[]).remove(0)
        };
        let f = c("mma", "STATUS_FINAL", r#"{"id":"2","order":2,"winner":true,"athlete":{"displayName":"B"}}"#, r#"{"id":"1","order":1,"winner":false,"athlete":{"displayName":"A"}}"#);
        assert_eq!((f.line().as_str(), f.league.as_str()), ("A L : W B", "UFC 330"));
        let f = c(
            "cricket",
            "",
            r#"{"id":"1","homeAway":"home","team":{"displayName":"A","shortDisplayName":"a"},"score":"155/6"}"#,
            r#"{"id":"2","homeAway":"away","team":{"displayName":"B"},"score":"125/3 (16/20 ov, target 156)"}"#,
        );
        assert_eq!(f.line(), "A 155/6 : 125/3 B");
    }
    #[test]
    fn a_race_is_one_against_all() {
        let c = |id: u32, kind: &str, state: &str, who: &str| {
            format!(r#"{{"id":"{id}","date":"2026-12-28T18:00Z","type":{{"abbreviation":"{kind}"}},"status":{{"period":22,"type":{{"state":"{state}","name":"X"}}}},"competitors":[{who}]}}"#)
        };
        let who = r#"{"id":"5498","order":1},{"id":"4665","order":2}"#;
        let json = event("Baku GP", &format!(r#""competitions":[{},{},{}]"#, c(1, "FP1", "post", who), c(2, "Qual", "post", who), c(3, "Race", "pre", "")));
        let g = games(&json, "racing", "f1", &[team("a:racing:f1:4665"), team("a:racing:f1:1"), team("363")]);
        assert_eq!(
            g.iter().map(|g| (g.id.as_str(), g.line())).collect::<Vec<_>>(),
            [("2-4665", "Us – Baku GP · Qual, P2".to_string()), ("3-4665", "Us – Baku GP · Race".into()), ("3-1", "Us – Baku GP · Race".into())]
        );
        assert!(g.iter().all(|g| g.alone()) && g[0].has("a:racing:f1:4665"));
    }
    #[test]
    fn whole_tournaments() {
        let c = |id: u32, kind: &str, state: &str, who: &str| {
            format!(r#"{{"id":"{id}","date":"2026-12-28T18:00Z","type":{{"abbreviation":"{kind}"}},"status":{{"type":{{"state":"{state}","name":"X"}}}},"competitors":[{who}]}}"#)
        };
        let who = r#"{"id":"5498","order":2,"athlete":{"shortName":"C. Leclerc"}},{"id":"4665","order":1,"athlete":{"shortName":"M. Verstappen"}}"#;
        let f1 = event("Baku GP", &format!(r#""competitions":[{},{}]"#, c(1, "Race", "post", who), c(2, "Race", "pre", "")));
        let g = games(&f1, "racing", "f1", &[team("l:racing:f1")]);
        assert_eq!(g.iter().map(|g| (g.id.as_str(), g.line())).collect::<Vec<_>>(), [("1", "Us – Baku GP · Race, M. Verstappen".to_string()), ("2", "Us – Baku GP · Race".into())]);
        assert!(g[0].has("l:racing:f1") && !g[0].has("l:racing:irl"));
        // Of an evening of fights only the last, and those of whoever is followed.
        let two = |a: u32, b: u32| format!(r#"{{"id":"{a}","order":1,"athlete":{{"displayName":"A{a}"}}}},{{"id":"{b}","order":2,"athlete":{{"displayName":"A{b}"}}}}"#);
        let ufc = event("UFC 330", &format!(r#""competitions":[{},{},{}]"#, c(1, "", "pre", &two(1, 2)), c(2, "", "pre", &two(3, 4)), c(3, "", "pre", &two(5, 6))));
        let ids = |t: &[Team]| games(&ufc, "mma", "ufc", t).iter().map(|g| g.id.clone()).collect::<Vec<_>>();
        assert_eq!(ids(&[team("l:mma:ufc")]), ["3"]);
        assert_eq!(ids(&[team("l:mma:ufc"), team("a:mma:ufc:3")]), ["2", "3"]);
        // Esports.
        let l = found(r#"[{"id":4197,"name":"ESL Pro League","videogame":{"name":"Counter-Strike"}}]"#).remove(0);
        assert_eq!((l.team.id.as_str(), l.league.as_str()), ("l:esports:4197", "Counter-Strike"));
        assert!(urls(whom("l:esports:4197").unwrap(), 0)[0].contains("filter[league_id]=4197"));
        assert_eq!(sport_of("l:esports:4197"), "Esports");
    }
    #[test]
    fn whom_a_search_finds() {
        let f = found(
            r#"{"items":[
            {"id":"1068","uid":"s:600~t:1068","type":"team","displayName":"Atlético de Madrid","league":"esp.1","sport":"soccer"},
            {"id":"13","uid":"s:40~l:46~t:13","type":"team","displayName":"Los Angeles Lakers","league":"nba","sport":"basketball"},
            {"id":"2383","type":"player","displayName":"Daniil Medvedev","league":"atp","sport":"tennis"},
            {"id":"3101","type":"player","displayName":"Alex Ovechkin","league":"nhl","sport":"hockey","teamRelationships":[{"core":{"id":"23","displayName":"Washington Capitals"}}]},
            {"id":"1966","type":"player","displayName":"LeBron James","league":"nba","sport":"basketball"},
            {"id":"../9","type":"team","displayName":"x","league":"nba","sport":"basketball"}]}"#,
        );
        let short: Vec<_> = f.iter().map(|f| (f.team.id.as_str(), f.team.name.as_str(), f.league.as_str())).collect();
        assert_eq!(
            short,
            [
                ("1068", "Atlético de Madrid", "esp.1"),
                ("t:basketball:nba:13", "Los Angeles Lakers", "NBA"),
                ("a:tennis:atp:2383", "Daniil Medvedev", "ATP"),
                ("t:hockey:nhl:23", "Alex Ovechkin", "Washington Capitals"),
                ("", "LeBron James", "")
            ]
        );
        assert!(f[4].look.as_ref().unwrap().ends_with("/sports/basketball/nba/athletes/1966"));
        let l = team_of(r#"{"athlete":{"team":{"id":"13","displayName":"Los Angeles Lakers"}}}"#, &f[4]).unwrap();
        assert_eq!((l.team.id.as_str(), l.team.name.as_str(), l.league.as_str()), ("t:basketball:nba:13", "LeBron James", "Los Angeles Lakers"));
        assert!(team_of("{}", &f[4]).is_none());
        let e = found(
            r#"[{"id":5,"name":"Spirit","current_videogame":{"name":"Dota 2"}},{"id":7,"name":"donk","current_videogame":{"name":"Counter-Strike"},"current_team":{"id":5,"name":"Spirit"}},{"id":8,"name":"free","current_team":null}]"#,
        );
        assert_eq!(e.iter().map(|f| (f.team.id.as_str(), f.league.as_str())).collect::<Vec<_>>(), [("e:5", "Dota 2"), ("e:5", "Spirit · Counter-Strike")]);
    }
    /// One organisation has a team in every game, each with a number of its own.
    #[test]
    fn every_game_finds_room() {
        let games = ["Dota 2", "Counter-Strike", "Valorant", "PUBG", "Mobile Legends"];
        let team = |id: usize, name: &str, game: &str| format!(r#"{{"id":{id},"name":"{name}","current_videogame":{{"name":"{game}"}}}}"#);
        let mut all: Vec<_> = (0..12).map(|n| team(n, &format!("Spirited {n}"), "Dota 2")).collect();
        all.extend(games.iter().enumerate().map(|(n, g)| team(100 + n, "Team Spirit", g)));
        all.push(r#"{"id":900,"name":"Spirit","current_videogame":null}"#.into());
        let mut f: Vec<_> = (0..8).map(|n| Found { team: Team { id: n.to_string(), name: format!("Spirit of {n}"), ..Default::default() }, sport: "soccer".into(), ..Default::default() }).collect();
        f.extend(found(&format!("[{}]", all.join(","))));
        let a = arrange(f, " Spirit");
        let first: Vec<_> = a.iter().take(7).map(|f| f.team.id.as_str()).collect();
        assert_eq!(first, ["e:100", "e:101", "e:102", "e:103", "e:104", "0", "1"], "all games of the team, then the others");
        assert_eq!(a.len(), 25);
        // One of them is only called Spirit.
        let one = found(&format!("[{},{},{}]", team(1, "Spirit Academy", "Dota 2"), team(2, "Team Spirit", "Dota 2"), team(3, "Spirit", "Counter-Strike")));
        assert_eq!(arrange(one, "Team Spirit").iter().map(|f| f.team.id.as_str()).collect::<Vec<_>>(), ["e:3", "e:2", "e:1"]);
        assert!(search_urls("Team Spirit", true)[2].contains("search[name]=Spirit&"));
        assert_eq!((bare("Team Liquid"), bare("team"), bare("Gaming Gladiators")), ("Liquid".into(), "team".into(), "Gladiators".into()));
    }
    #[test]
    fn esports_are_read() {
        let m = |status: &str| {
            format!(
                r#"[{{"id":9,"status":"{status}","begin_at":"2026-12-28T18:00:00Z","videogame":{{"name":"Dota 2"}},"league_id":77,"league":{{"name":"DreamLeague"}},"results":[{{"team_id":6,"score":1}},{{"team_id":5,"score":2}}],
            "opponents":[{{"type":"Team","opponent":{{"id":5,"name":"Spirit","image_url":"https://cdn.pandascore.co/a.png"}}}},{{"type":"Team","opponent":{{"id":6,"name":"Falcons","image_url":null}}}}]}},{{"id":10,"status":"not_started","begin_at":null,"opponents":[]}}]"#
            )
        };
        let g = crate::matches::games(&m("running"), &urls(Whom::Esports("5"), 0)[0], &[]);
        assert_eq!((g.len(), g[0].line().as_str(), g[0].league.as_str()), (1, "Spirit 2 : 1 Falcons", "Dota 2 · DreamLeague"));
        assert!(g[0].has("l:esports:77") && !g[0].has("l:esports:7"));
        assert!(g[0].has("e:5") && board_url(&g[0]).unwrap().ends_with("matches?filter[id]=9"));
        assert_eq!(esports(&m("not_started"))[0].line(), "Spirit – Falcons");
        assert!(looks_like_a_key("aB3-_kdjfhgkdjfhgkdjfhg") && !looks_like_a_key("short") && !looks_like_a_key("aaaaaaaaaaaaaaaaaaaaaaaaa&x=1"));
    }
}
