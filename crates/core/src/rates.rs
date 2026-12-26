//! What money is worth: every currency once a day, the well-known coins as they trade.
//!
//! The daily table is the public domain `currency-api`; the coins come from the open market data of Kraken.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// What we call a coin and what the exchange does, where that differs.
const COINS: &[(&str, &str)] = &[
    ("BTC", "XBT"),
    ("ETH", "ETH"),
    ("SOL", "SOL"),
    ("TON", "TON"),
    ("BNB", "BNB"),
    ("XRP", "XRP"),
    ("USDT", "USDT"),
    ("USDC", "USDC"),
    ("DOGE", "XDG"),
    ("TRX", "TRX"),
    ("ADA", "ADA"),
    ("LTC", "LTC"),
    ("BCH", "BCH"),
    ("DOT", "DOT"),
    ("AVAX", "AVAX"),
    ("LINK", "LINK"),
    ("SHIB", "SHIB"),
    ("NOT", "NOT"),
];
pub fn coin(code: &str) -> bool {
    COINS.iter().any(|c| c.0 == code)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Live {
    /// In dollars, now and when the day began.
    pub price: f64,
    pub open: f64,
}

/// What is kept from one run to the next.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    /// The day of the table, `2026-12-26`.
    pub day: String,
    /// How much of each there is for one dollar, by code in capitals, and the same a day earlier.
    pub table: BTreeMap<String, f64>,
    pub before: BTreeMap<String, f64>,
    pub live: BTreeMap<String, Live>,
}

/// One thing with a price.
#[derive(Clone, Debug, PartialEq)]
pub struct Rate {
    pub code: String,
    /// So many of it cost `value` of `quote`.
    pub units: u32,
    pub value: f64,
    pub quote: String,
    /// In percent, since yesterday.
    pub change: Option<f64>,
}

/// `@latest`, or a day.
pub fn table_url(day: &str) -> String {
    format!("https://cdn.jsdelivr.net/npm/@fawazahmed0/currency-api@{day}/v1/currencies/usd.min.json")
}
pub fn live_url(codes: &[String]) -> Option<String> {
    let pairs: Vec<_> = COINS.iter().filter(|c| codes.iter().any(|x| x == c.0)).map(|c| format!("{}USD", c.1)).collect();
    (!pairs.is_empty()).then(|| format!("https://api.kraken.com/0/public/Ticker?pair={}", pairs.join(",")))
}

pub fn table(json: &str) -> Option<(String, BTreeMap<String, f64>)> {
    let v: Value = serde_json::from_str(json).ok()?;
    let day = crate::date::Date::parse(v["date"].as_str()?)?.key();
    let all: BTreeMap<_, _> = v["usd"].as_object()?.iter().filter_map(|(k, v)| Some((k.to_uppercase(), v.as_f64().filter(|n| n.is_finite() && *n > 0.0)?))).collect();
    (!all.is_empty()).then_some((day, all))
}

pub fn live(json: &str) -> BTreeMap<String, Live> {
    let Ok(v) = serde_json::from_str::<Value>(json) else { return BTreeMap::new() };
    let num = |v: &Value| v.as_str().and_then(|s| s.parse::<f64>().ok()).filter(|n| n.is_finite() && *n > 0.0);
    let one = |(pair, t): (&String, &Value)| {
        // Old pairs have a letter in front of either side: `XXBTZUSD`, `USDTZUSD`.
        let name = pair.strip_suffix("USD")?;
        let name = name.strip_suffix('Z').unwrap_or(name);
        let (code, _) = COINS.iter().find(|c| c.1 == name || name.strip_prefix('X') == Some(c.1))?;
        Some((code.to_string(), Live { price: num(&t["c"][0])?, open: num(&t["o"]).unwrap_or(0.0) }))
    };
    v["result"].as_object().map(|o| o.iter().filter_map(one).collect()).unwrap_or_default()
}

/// The money people count in where this language is spoken.
pub fn home(language: &str) -> &'static str {
    match language {
        "en" => "USD",
        "ru" => "RUB",
        "pl" => "PLN",
        "cs" => "CZK",
        "hu" => "HUF",
        "tr" => "TRY",
        "vi" => "VND",
        "ja" => "JPY",
        "ko" => "KRW",
        "zh-cn" => "CNY",
        "zh-tw" => "TWD",
        _ => "EUR",
    }
}

impl Kept {
    pub fn known(&self, code: &str) -> bool {
        self.table.contains_key(code) || self.live.contains_key(code) || coin(code)
    }
    /// What one of these costs in the money `base`. Coins are counted in dollars, as everywhere.
    pub fn rate(&self, code: &str, base: &str) -> Option<Rate> {
        if let Some(l) = self.live.get(code).filter(|_| coin(code)) {
            let change = (l.open > 0.0).then(|| (l.price / l.open - 1.0) * 100.0);
            return Some(Rate { code: code.into(), units: 1, value: l.price, quote: "USD".into(), change });
        }
        let quote = if coin(code) { "USD" } else { base };
        if code == quote {
            return None;
        }
        let of = |t: &BTreeMap<String, f64>| Some(if quote == "USD" { 1.0 } else { *t.get(quote)? } / t.get(code)?);
        let one = of(&self.table)?;
        let change = of(&self.before).map(|b| (one / b - 1.0) * 100.0);
        // A tenge is worth little: say what a hundred cost.
        let units = if coin(code) { 1 } else { [1, 10, 100, 1000].into_iter().find(|n| one * *n as f64 >= 0.9).unwrap_or(1000) };
        Some(Rate { code: code.into(), units, value: one * units as f64, quote: quote.into(), change })
    }
}

/// `82,05`, `49 400`, `0,0000318`: as many digits as say something.
pub fn number(v: f64) -> String {
    let s = match v {
        _ if v >= 10_000.0 => format!("{v:.0}"),
        _ if v >= 1.0 => format!("{v:.2}"),
        _ if v > 0.0 => {
            let digits = (3 - v.log10().floor() as i32).clamp(2, 12) as usize;
            format!("{v:.digits$}").trim_end_matches('0').trim_end_matches('.').to_string()
        }
        _ => "0".into(),
    };
    let (whole, rest) = s.split_at(s.find('.').unwrap_or(s.len()));
    let mut out = String::new();
    for (i, c) in whole.chars().enumerate() {
        // A narrow space that does not break the line.
        if i > 0 && (whole.len() - i) % 3 == 0 && whole.len() > 4 {
            out.push('\u{202f}');
        }
        out.push(c);
    }
    out + &crate::i18n::decimal(rest.to_string())
}

pub fn symbol(code: &str) -> Option<&'static str> {
    Some(match code {
        "USD" => "$",
        "EUR" => "€",
        "RUB" => "₽",
        "GBP" => "£",
        "CNY" | "JPY" => "¥",
        "TRY" => "₺",
        "KZT" => "₸",
        "GEL" => "₾",
        "AMD" => "֏",
        "KRW" => "₩",
        "INR" => "₹",
        "UAH" => "₴",
        "ILS" => "₪",
        "PLN" => "zł",
        "BTC" => "₿",
        _ => return None,
    })
}
/// With its sign, on the side where it belongs.
pub fn money(v: f64, quote: &str) -> String {
    match symbol(quote) {
        Some(s @ ("$" | "£" | "¥")) => format!("{s}{}", number(v)),
        Some(s) => format!("{} {s}", number(v)),
        None => format!("{} {quote}", number(v)),
    }
}

/// `usd`, ` Btc `: a code somebody typed.
pub fn code(typed: &str) -> Option<String> {
    let c = typed.trim().to_uppercase();
    ((2..=10).contains(&c.len()) && c.chars().all(|x| x.is_ascii_alphanumeric())).then_some(c)
}

#[cfg(test)]
mod tests {
    use super::*;
    const TABLE: &str = r#"{"date":"2026-12-26","usd":{"rub":82,"eur":0.5,"kzt":410,"btc":0.00002,"bad":0,"odd":"x","usd":1}}"#;
    const LIVE: &str = r#"{"result":{"SOLUSD":{"c":["60.24000","1"],"o":"61.33000"},"XETHZUSD":{"c":["1579.27","0"],"o":"1587.97"},"XXBTZUSD":{"c":["49400.3","0"],"o":"49400.3"},"USDTZUSD":{"c":["0.999","1"],"o":"1.0"},"XDGUSD":{"c":["0.0491822","1"],"o":"0.05"},"XXRPZUSD":{"c":["0.8","1"],"o":"0.8"},"ZZZUSD":{"c":["1","1"],"o":"1"},"TONUSD":{"c":["no"]}},"error":[]}"#;

    #[test]
    fn a_table_says_what_things_cost() {
        let (day, t) = table(TABLE).unwrap();
        assert_eq!((day.as_str(), t.len()), ("2026-12-26", 5));
        let k = Kept { before: [("RUB".to_string(), 80.0), ("USD".to_string(), 1.0)].into(), table: t, day, ..Default::default() };
        let r = k.rate("USD", "RUB").unwrap();
        assert_eq!((r.units, r.value, r.quote.as_str()), (1, 82.0, "RUB"));
        assert!((r.change.unwrap() - 2.5).abs() < 1e-9);
        assert_eq!(k.rate("EUR", "RUB").unwrap().value, 164.0);
        assert_eq!(k.rate("EUR", "RUB").unwrap().change, None);
        let r = k.rate("KZT", "RUB").unwrap();
        assert_eq!((r.units, r.value.round()), (10, 2.0));
        // Without the exchange a coin still has its price of the day.
        assert_eq!(k.rate("BTC", "RUB").map(|r| (r.value.round(), r.quote)), Some((50000.0, "USD".into())));
        assert!(k.rate("RUB", "RUB").is_none() && k.rate("XYZ", "RUB").is_none() && k.rate("USD", "XYZ").is_none());
        assert!(table("{}").is_none() && table("no").is_none());
    }
    #[test]
    fn coins_trade_all_day() {
        let l = live(LIVE);
        assert_eq!(l.keys().map(String::as_str).collect::<Vec<_>>(), ["BTC", "DOGE", "ETH", "SOL", "USDT", "XRP"]);
        let k = Kept { live: l, ..Default::default() };
        assert_eq!(k.rate("BTC", "RUB").unwrap().change, Some(0.0));
        assert!(k.rate("ETH", "RUB").unwrap().change.unwrap() < 0.0);
        assert_eq!(live_url(&["USD".into()]), None);
        assert!(live_url(&["DOGE".into(), "BTC".into()]).unwrap().ends_with("pair=XBTUSD,XDGUSD"));
        assert!(live("").is_empty() && live("[]").is_empty());
    }
    #[test]
    fn numbers_are_short() {
        assert_eq!([82.051, 49400.3, 1234.5, 0.729, 0.00003184, 0.0, 1234567.0].map(number), ["82.05", "49\u{202f}400", "1234.50", "0.729", "0.00003184", "0", "1\u{202f}234\u{202f}567"]);
        assert_eq!((money(5.0, "USD"), money(5.0, "RUB"), money(5.0, "CHF")), ("$5.00".into(), "5.00 ₽".into(), "5.00 CHF".into()));
        assert_eq!((code(" btc "), code("€"), code("a b")), (Some("BTC".into()), None, None));
    }
}
