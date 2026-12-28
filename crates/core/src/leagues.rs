//! Whole tournaments that can be followed, by the names people call them. The source tells them apart by `uefa.champions`.
use crate::matches::{Found, Team};

/// Sport, what the source calls it, its name, the same in Russian, and other names it goes by.
type League = (&'static str, &'static str, &'static str, &'static str, &'static str);
const ALL: [League; 38] = [
    ("soccer", "uefa.champions", "UEFA Champions League", "Лига чемпионов УЕФА", "ucl лч"),
    ("soccer", "uefa.europa", "UEFA Europa League", "Лига Европы УЕФА", "ле"),
    ("soccer", "uefa.europa.conf", "UEFA Conference League", "Лига конференций УЕФА", "лк"),
    ("soccer", "uefa.nations", "UEFA Nations League", "Лига наций УЕФА", ""),
    ("soccer", "uefa.euro", "UEFA European Championship", "Чемпионат Европы по футболу", "euro евро"),
    ("soccer", "fifa.world", "FIFA World Cup", "Чемпионат мира по футболу", "чм мундиаль"),
    ("soccer", "fifa.worldq.uefa", "World Cup qualifying, Europe", "Отбор на чемпионат мира, Европа", ""),
    ("soccer", "fifa.cwc", "FIFA Club World Cup", "Клубный чемпионат мира", ""),
    ("soccer", "eng.1", "Premier League", "Английская Премьер-лига", "epl апл англия england"),
    ("soccer", "eng.fa", "FA Cup", "Кубок Англии", "england"),
    ("soccer", "eng.league_cup", "Carabao Cup", "Кубок английской лиги", "england"),
    ("soccer", "eng.2", "Championship", "Чемпионшип, Англия", "england"),
    ("soccer", "esp.1", "La Liga", "Ла Лига, Испания", "laliga spain примера"),
    ("soccer", "esp.copa_del_rey", "Copa del Rey", "Кубок Испании", "кубок короля spain"),
    ("soccer", "esp.super_cup", "Supercopa de España", "Суперкубок Испании", "spain"),
    ("soccer", "ita.1", "Serie A", "Серия А, Италия", "italy"),
    ("soccer", "ita.coppa_italia", "Coppa Italia", "Кубок Италии", "italy"),
    ("soccer", "ger.1", "Bundesliga", "Бундеслига, Германия", "germany"),
    ("soccer", "ger.dfb_pokal", "DFB-Pokal", "Кубок Германии", "germany"),
    ("soccer", "fra.1", "Ligue 1", "Лига 1, Франция", "france"),
    ("soccer", "rus.1", "Russian Premier League", "Российская Премьер-лига", "rpl рпл россия russia"),
    ("soccer", "tur.1", "Süper Lig", "Суперлига, Турция", "super lig turkey"),
    ("soccer", "ned.1", "Eredivisie", "Эредивизи, Нидерланды", "netherlands голландия"),
    ("soccer", "por.1", "Primeira Liga", "Примейра, Португалия", "portugal"),
    ("soccer", "usa.1", "MLS", "МЛС, США", "major league soccer"),
    ("soccer", "ksa.1", "Saudi Pro League", "Чемпионат Саудовской Аравии", "саудовская"),
    ("soccer", "conmebol.libertadores", "Copa Libertadores", "Кубок Либертадорес", ""),
    ("basketball", "nba", "NBA", "НБА", "баскетбол basketball"),
    ("basketball", "wnba", "WNBA", "Женская НБА", "внба"),
    ("hockey", "nhl", "NHL", "НХЛ", "хоккей hockey"),
    ("football", "nfl", "NFL", "НФЛ", "american football американский футбол"),
    ("baseball", "mlb", "MLB", "Главная лига бейсбола", "млб baseball бейсбол"),
    ("mma", "ufc", "UFC", "UFC, главные бои", "юфс mma мма"),
    ("racing", "f1", "Formula 1", "Формула-1", "f1 formula one ф1 формула 1"),
    ("racing", "irl", "IndyCar", "Индикар", ""),
    ("racing", "nascar-premier", "NASCAR Cup", "Кубок НАСКАР", ""),
    ("golf", "pga", "PGA Tour", "PGA Тур, гольф", "golf"),
    ("golf", "lpga", "LPGA Tour", "LPGA Тур, гольф", "golf"),
];

fn simple(s: &str) -> String {
    let s: String = s.to_lowercase().replace('ё', "е").chars().map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect();
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}
/// Tournaments called something like this, in the letters in which it was typed. Every word has to begin one of theirs.
pub fn found(q: &str) -> Vec<Found> {
    let q = simple(q);
    let typed: Vec<_> = q.split(' ').filter(|w| !w.is_empty()).collect();
    if q.chars().count() < 2 {
        return vec![];
    }
    let russian = q.chars().any(|c| ('а'..='я').contains(&c));
    let like = |l: &&League| {
        let names = [l.2, l.3, l.4].map(simple).join(" ");
        let words: Vec<_> = names.split(' ').collect();
        typed.iter().all(|t| words.iter().any(|w| w.starts_with(t) || t.chars().count() > 3 && w.starts_with(&t.chars().take(t.chars().count() - 1).collect::<String>())))
    };
    let one = |l: &League| {
        let name = if russian { l.3 } else { l.2 };
        Found { team: Team { id: format!("l:{}:{}", l.0, l.1), name: name.into(), at: String::new() }, league: String::new(), sport: l.0.into(), slug: l.1.into(), look: None }
    };
    ALL.iter().filter(like).take(6).map(one).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn by_any_of_their_names() {
        let first = |q: &str| found(q).first().map(|f| (f.team.id.clone(), f.team.name.clone()));
        for (q, id, name) in [
            ("лига чемпионов", "l:soccer:uefa.champions", "Лига чемпионов УЕФА"),
            ("лигу чемпионов", "l:soccer:uefa.champions", "Лига чемпионов УЕФА"),
            ("Champions League", "l:soccer:uefa.champions", "UEFA Champions League"),
            ("АПЛ", "l:soccer:eng.1", "Английская Премьер-лига"),
            ("нба", "l:basketball:nba", "НБА"),
            ("Формула 1", "l:racing:f1", "Формула-1"),
            ("ufc", "l:mma:ufc", "UFC"),
            ("рпл", "l:soccer:rus.1", "Российская Премьер-лига"),
        ] {
            assert_eq!(first(q), Some((id.into(), name.into())), "{q}");
        }
        assert!(["", "x", "Lakers", "Спирит"].iter().all(|q| found(q).is_empty()));
        assert!(ALL.iter().all(|l| crate::sports::whom(&format!("l:{}:{}", l.0, l.1)).is_some()));
    }
}
