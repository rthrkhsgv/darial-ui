//! New versions: what GitHub says about the newest one, and what is remembered from one run to the next.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fmt;

/// Where releases come from. The workflow that builds a release says which page it is for, so whoever publishes a changed
/// version gets their own updates and not somebody else's.
const PAGE: Option<&str> = option_env!("DARIAL_REPO");
pub const REPO: &str = match PAGE {
    Some(p) => p,
    None => "nobody/nothing",
};
/// Whether this copy comes from such a page. One that was built by hand asks nobody.
pub const OURS: bool = PAGE.is_some();
/// The file of a release that is the program.
const FILE: &str = "Darial.UI.exe";
/// Nothing this program has a reason to be bigger than.
pub const LARGEST: u64 = 64 << 20;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(pub u32, pub u32, pub u32, pub Stage);
/// Betas come before the version they lead to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stage {
    Beta(u32),
    Whole,
}
impl Default for Stage {
    fn default() -> Self {
        Stage::Whole
    }
}
impl Version {
    /// `0.2.0`, also with a `v` in front; `1.0.0-beta` and `1.0.0-beta.2`. Anything else is none.
    pub fn parse(s: &str) -> Option<Version> {
        let number = |p: &str| p.parse::<u32>().ok().filter(|_| p.bytes().all(|b| b.is_ascii_digit()));
        let s = s.trim().trim_start_matches('v');
        let (s, stage) = match s.split_once("-beta") {
            Some((s, "")) => (s, Stage::Beta(1)),
            Some((s, n)) => (s, Stage::Beta(number(n.strip_prefix('.')?).filter(|n| *n > 1)?)),
            None => (s, Stage::Whole),
        };
        let mut n = s.split('.').map(number);
        let v = Version(n.next()??, n.next()??, n.next()??, stage);
        n.next().is_none().then_some(v)
    }
    /// The way people say it: `1.0 beta`.
    pub fn name(&self) -> String {
        let patch = if self.2 == 0 { String::new() } else { format!(".{}", self.2) };
        match self.3 {
            Stage::Whole => self.to_string(),
            Stage::Beta(1) => format!("{}.{}{patch} beta", self.0, self.1),
            Stage::Beta(n) => format!("{}.{}{patch} beta {n}", self.0, self.1),
        }
    }
    /// Whether somebody who has `own` is told about this one. Betas are only for those who have one already.
    pub fn suits(&self, own: Version) -> bool {
        *self > own && (self.3 == Stage::Whole || own.3 != Stage::Whole)
    }
    /// The one that is running.
    pub fn own() -> Version {
        Version::parse(env!("CARGO_PKG_VERSION")).unwrap_or_default()
    }
}
impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)?;
        match self.3 {
            Stage::Whole => Ok(()),
            Stage::Beta(1) => write!(f, "-beta"),
            Stage::Beta(n) => write!(f, "-beta.{n}"),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Note {
    Head(String),
    Item(String),
    Text(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: Version,
    pub notes: Vec<Note>,
    /// All that was written about it, in every language.
    pub body: String,
    /// Where the program can be fetched, and the same for somebody who has signed in.
    pub url: String,
    pub api: String,
    pub size: u64,
    /// SHA-256 in small hexadecimal letters.
    pub sum: String,
    pub page: String,
}

/// The answer of `/repos/…/releases/latest`. A release that lacks anything needed to check the file is none.
pub fn read(json: &str) -> Option<Release> {
    let v: Value = serde_json::from_str(json).ok()?;
    let text = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    if ["draft", "prerelease"].iter().any(|k| v.get(k).and_then(Value::as_bool).unwrap_or(false)) {
        return None;
    }
    let file = v.get("assets")?.as_array()?.iter().find(|a| text(a, "name") == FILE)?;
    let digest = text(file, "digest").to_lowercase();
    let mut r = Release {
        version: Version::parse(&text(&v, "tag_name"))?,
        notes: vec![],
        body: text(&v, "body"),
        url: text(file, "browser_download_url"),
        api: text(file, "url"),
        size: file.get("size")?.as_u64()?,
        sum: digest.strip_prefix("sha256:")?.into(),
        page: text(&v, "html_url"),
    };
    r.speak(crate::i18n::language_code());
    let ours = r.url.starts_with(&format!("https://github.com/{REPO}/releases/download/"))
        && r.api.starts_with(&format!("https://api.github.com/repos/{REPO}/releases/assets/"))
        && r.page.starts_with(&format!("https://github.com/{REPO}/releases/"));
    let whole = r.sum.len() == 64 && r.sum.bytes().all(|b| b.is_ascii_hexdigit()) && (1..=LARGEST).contains(&r.size);
    (ours && whole).then_some(r)
}

impl Release {
    /// The notes in this language, or in English if they were not written in it.
    pub fn speak(&mut self, language: &str) {
        self.notes = notes(&translated(&self.body, language).unwrap_or_else(|| self.body.clone()));
    }
}
/// The other languages stand in comments, a line in each: `<!--ru - Новое-->`. The page of the release does not show them, and
/// programs that do not know of them pass them over.
fn translated(md: &str, language: &str) -> Option<String> {
    let own = |l: &str| Some(l.trim().strip_prefix("<!--")?.strip_prefix(language)?.strip_prefix(' ')?.strip_suffix("-->")?.to_string());
    let all: Vec<_> = md.lines().filter_map(own).collect();
    (!all.is_empty()).then(|| all.join("\n"))
}

/// The Markdown of a release as plain lines.
fn notes(md: &str) -> Vec<Note> {
    let mut v: Vec<Note> = vec![];
    // Whether the next line still belongs to the last one.
    let mut on = false;
    for l in md.lines().map(str::trim) {
        if l.is_empty() || l.starts_with("<!--") {
            on = false;
        } else if l.starts_with('#') {
            v.push(Note::Head(plain(l.trim_start_matches('#'))));
            on = false;
        } else if let Some(t) = l.strip_prefix("- ").or(l.strip_prefix("* ")) {
            v.push(Note::Item(plain(t)));
            on = true;
        } else if let (true, Some(Note::Item(t) | Note::Text(t))) = (on, v.last_mut()) {
            *t = format!("{t} {}", plain(l));
        } else {
            v.push(Note::Text(plain(l)));
            on = true;
        }
    }
    v.retain(|n| !matches!(n, Note::Head(t) | Note::Item(t) | Note::Text(t) if t.is_empty()));
    v.truncate(60);
    v
}
/// Without the signs that make words bold, and with links reduced to their words.
fn plain(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(a) = rest.find('[') {
        let Some((b, c)) = rest[a..].find("](").and_then(|b| Some((a + b, a + b + rest[a + b..].find(')')?))) else { break };
        out += &rest[..a];
        out += &rest[a + 1..b];
        rest = &rest[c + 1..];
    }
    out += rest;
    out.replace("**", "").replace('`', "").trim().chars().take(400).collect()
}

/// Kept in `update.json`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Memory {
    /// The version that ran last.
    pub ran: String,
    /// The newest one the user was told about.
    pub told: String,
    /// One that did not start and was taken back.
    pub failed: String,
}
#[derive(Clone, Debug, PartialEq)]
pub enum News {
    Updated,
    Failed(String),
}
impl Memory {
    /// Called once at every start: is there something to say about the version now running?
    pub fn begin(&mut self, own: Version) -> Option<News> {
        let was = Version::parse(&std::mem::replace(&mut self.ran, own.to_string()));
        match std::mem::take(&mut self.failed) {
            f if !f.is_empty() => Some(News::Failed(f)),
            _ => was.filter(|w| *w < own).map(|_| News::Updated),
        }
    }
    /// Whether this version is still news. It is only once.
    pub fn tell(&mut self, v: Version) -> bool {
        let new = Version::parse(&self.told).is_none_or(|t| t < v);
        if new {
            self.told = v.to_string();
        }
        new
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn v(a: u32, b: u32, c: u32) -> Version {
        Version(a, b, c, Stage::Whole)
    }

    fn answer(change: impl Fn(&mut Value)) -> Option<Release> {
        let mut v = serde_json::json!({
            "tag_name": "v0.3.0", "draft": false, "prerelease": false, "html_url": format!("https://github.com/{REPO}/releases/tag/v0.3.0"),
            "body": "## New\r\n\r\n- **Updates** from the [program](https://x.y/z) itself,\r\n  with `notes`\r\n* Second\r\n\r\nThanks!\r\n",
            "assets": [{
                "name": FILE, "size": 3000000, "digest": "sha256:BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD",
                "url": format!("https://api.github.com/repos/{REPO}/releases/assets/1"),
                "browser_download_url": format!("https://github.com/{REPO}/releases/download/v0.3.0/{FILE}"),
            }],
        });
        change(&mut v);
        read(&v.to_string())
    }

    #[test]
    fn versions() {
        let read = |s| Version::parse(s);
        assert_eq!(read("v0.2.10"), Some(v(0, 2, 10)));
        assert!(read("0.2.10") > read("0.2.9") && read("1.0.0") > read("0.99.99"));
        for bad in ["", "v", "1.2", "1.2.3.4", "1.+2.3", "1.2.99999999999", "0.3.0-alpha", "0.3.0-beta1", "0.3.0-beta.1", "0.3.0-beta.x", "1.0-beta"] {
            assert_eq!(read(bad), None, "{bad}");
        }
        assert_eq!(Version::own().to_string(), env!("CARGO_PKG_VERSION"));
    }
    #[test]
    fn betas_lead_to_the_version_itself() {
        let all = ["0.9.9", "1.0.0-beta", "1.0.0-beta.2", "1.0.0-beta.10", "1.0.0", "1.0.1-beta"].map(|s| Version::parse(s).unwrap());
        assert!(all.windows(2).all(|w| w[0] < w[1]));
        assert_eq!(all.map(|v| v.name()), ["0.9.9", "1.0 beta", "1.0 beta 2", "1.0 beta 10", "1.0.0", "1.0.1 beta"]);
        assert!(all.iter().all(|v| Version::parse(&v.to_string()) == Some(*v)));
        let [old, beta, second, _, whole, next] = all;
        assert!(second.suits(beta) && whole.suits(beta) && !beta.suits(whole) && !beta.suits(second));
        // The one after 1.0 beta 3 is called 1.0.4 beta.
        let (third, fourth) = (Version::parse("1.0.0-beta.3").unwrap(), Version::parse("1.0.4-beta").unwrap());
        assert!(fourth.suits(third) && !third.suits(fourth) && fourth.name() == "1.0.4 beta");
        assert!(!next.suits(whole) && !beta.suits(old) && whole.suits(old));
    }
    #[test]
    fn a_release() {
        let r = answer(|_| {}).unwrap();
        assert_eq!((r.version, r.size), (v(0, 3, 0), 3_000_000));
        assert!(r.sum.starts_with("ba7816bf"));
        assert_eq!(r.notes, [Note::Head("New".into()), Note::Item("Updates from the program itself, with notes".into()), Note::Item("Second".into()), Note::Text("Thanks!".into())]);
    }
    #[test]
    fn notes_come_in_the_language_of_the_program() {
        let mut r = answer(|v| v["body"] = "### Fixed\n\n- One\n  and more\n\n<!--ru ### Исправлено-->\r\n<!--ru - Раз-->\n<!--zh-cn - 一-->\n<!--zh-tw - 壹-->\n".into()).unwrap();
        let (head, item) = (|t: &str| Note::Head(t.into()), |t: &str| Note::Item(t.into()));
        for (language, notes) in
            [("ru", vec![head("Исправлено"), item("Раз")]), ("zh-tw", vec![item("壹")]), ("zh", vec![head("Fixed"), item("One and more")]), ("en", vec![head("Fixed"), item("One and more")])]
        {
            r.speak(language);
            assert_eq!(r.notes, notes, "{language}");
        }
    }
    /// Whatever cannot be checked, or comes from somewhere else, is not offered.
    #[test]
    fn not_a_release() {
        assert_eq!(answer(|v| v["prerelease"] = true.into()), None);
        assert_eq!(answer(|v| v["assets"][0]["name"] = "smooth-arm64.exe".into()), None);
        assert_eq!(answer(|v| v["assets"][0]["digest"] = Value::Null), None);
        assert_eq!(answer(|v| v["assets"][0]["digest"] = "sha256:12".into()), None);
        assert_eq!(answer(|v| v["assets"][0]["size"] = (1u64 << 40).into()), None);
        assert_eq!(answer(|v| v["assets"][0]["browser_download_url"] = format!("https://github.com/{REPO}-shell/releases/download/v0.3.0/{FILE}").into()), None);
        assert_eq!(answer(|v| v["assets"][0]["browser_download_url"] = format!("http://github.com/{REPO}/releases/download/v0.3.0/{FILE}").into()), None);
        assert_eq!(read(r#"{"message": "Not Found"}"#), None);
    }
    #[test]
    fn told_once() {
        let mut m = Memory::default();
        assert!(m.tell(v(0, 3, 0)) && !m.tell(v(0, 3, 0)) && !m.tell(v(0, 2, 9)) && m.tell(v(0, 3, 1)));
    }
    #[test]
    fn after_an_update() {
        let mut m = Memory::default();
        // The very first start is no update.
        assert_eq!(m.begin(v(0, 2, 0)), None);
        assert_eq!(m.begin(v(0, 3, 0)), Some(News::Updated));
        assert_eq!(m.begin(v(0, 3, 0)), None);
        // Back to an old one by hand.
        assert_eq!(m.begin(v(0, 2, 0)), None);
        m.failed = "0.3.1".into();
        assert_eq!(m.begin(v(0, 2, 0)), Some(News::Failed("0.3.1".into())));
        assert_eq!(m.begin(v(0, 2, 0)), None);
    }
}
