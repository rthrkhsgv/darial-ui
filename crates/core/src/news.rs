//! Posts of public Telegram channels, read from the pages anybody can open: `t.me/s/name`.
use crate::date::DAY;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Post {
    pub channel: String,
    pub id: u64,
    /// What the channel calls itself.
    pub name: String,
    pub text: String,
    /// Seconds since 1970, UTC.
    pub at: i64,
    pub picture: Option<String>,
    pub video: bool,
}
impl Post {
    /// Opens it in Telegram itself.
    pub fn link(&self) -> String {
        format!("tg://resolve?domain={}&post={}", self.channel, self.id)
    }
    pub fn page(&self) -> String {
        format!("https://t.me/{}/{}", self.channel, self.id)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Channel {
    pub name: String,
    pub topic: String,
}

/// What is kept from one run to the next.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    /// When the list was last open.
    pub seen: i64,
    pub posts: Vec<Post>,
}

/// `@name topic`, `t.me/name`, `https://t.me/s/name/123 topic`. `other` is the topic when none is given.
pub fn channel(typed: &str, other: &str) -> Option<Channel> {
    let typed = typed.trim();
    let (name, topic) = typed.split_once(char::is_whitespace).unwrap_or((typed, ""));
    let name = name.trim_start_matches("https://").trim_start_matches("http://");
    let name = name.strip_prefix("t.me/").or(name.strip_prefix("telegram.me/")).unwrap_or(name);
    let name = name.strip_prefix("s/").unwrap_or(name).trim_start_matches('@');
    let name = name.split(['/', '?']).next()?;
    let fine = (4..=32).contains(&name.len()) && name.starts_with(|c: char| c.is_ascii_alphabetic()) && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    let topic = topic.trim();
    fine.then(|| Channel { name: name.into(), topic: if topic.is_empty() { other } else { topic }.chars().take(16).collect() })
}

const WRAP: &str = "tgme_widget_message_wrap";

/// Every post on the page of a channel.
pub fn page(html: &str, channel: &str) -> Vec<Post> {
    let name = after(html, "tgme_channel_info_header_title").map(|s| words(inside(s, "div"))).filter(|n| !n.is_empty()).unwrap_or_else(|| channel.into());
    html.split(WRAP).skip(1).filter_map(|p| post(p, channel, &name)).collect()
}

fn post(p: &str, channel: &str, name: &str) -> Option<Post> {
    let id = quoted(&p[p.find("data-post=\"")? + 11..])?.rsplit('/').next()?.parse().ok()?;
    // The time of the post is in its last line; a video has a time of its own, without a date.
    let at = crate::usage::moment(&quoted(&p[p.rfind("datetime=\"")? + 10..])?.into())?;
    // The words of a quoted message have another name.
    let text = after(p, "js-message_text").map(|s| words(inside(s, "div"))).unwrap_or_default();
    let picture = ["tgme_widget_message_photo_wrap", "tgme_widget_message_video_thumb", "link_preview_image", "link_preview_right_image"];
    let picture = picture.iter().find_map(|c| style_url(&p[p.find(c)?..])).filter(|u| trusted(u));
    let video = p.contains("tgme_widget_message_video_player") || p.contains("tgme_widget_message_roundvideo_player");
    (!text.is_empty() || picture.is_some()).then(|| Post { channel: channel.into(), id, name: name.into(), text, at, picture, video })
}
/// The page decides what is fetched next, so only from where Telegram keeps its pictures.
fn trusted(url: &str) -> bool {
    let host = url.strip_prefix("https://").and_then(|r| r.split('/').next()).unwrap_or("");
    [".telesco.pe", ".telegram-cdn.org", ".cdn-telegram.org"].iter().any(|h| host.ends_with(h)) && !host.contains(['@', ':', '\\'])
}
fn quoted(s: &str) -> Option<&str> {
    Some(&s[..s.find('"')?])
}
fn style_url(s: &str) -> Option<String> {
    // Within the same tag.
    let tag = &s[..end_of_tag(s)?];
    let u = &tag[tag.find("url(")? + 4..];
    let u = u[..u.find(')')?].trim_matches(['\'', '"']).trim_start_matches("&#39;").trim_end_matches("&#39;");
    Some(if let Some(r) = u.strip_prefix("//") { format!("https://{r}") } else { u.replace("&amp;", "&") })
}
/// What follows the opening tag with this class.
fn after<'a>(s: &'a str, class: &str) -> Option<&'a str> {
    let r = &s[s.find(class)?..];
    Some(&r[end_of_tag(r)? + 1..])
}
/// Everything up to the end tag that belongs to the opening one just before `s`.
fn inside<'a>(s: &'a str, tag: &str) -> &'a str {
    let (open, close) = (format!("<{tag}"), format!("</{tag}"));
    let (mut depth, mut at) = (1, 0);
    while let Some(i) = s[at..].find('<').map(|i| i + at) {
        if s[i..].starts_with(&close) {
            depth -= 1;
            if depth == 0 {
                return &s[..i];
            }
        } else if s[i..].starts_with(&open) {
            depth += 1;
        }
        at = i + 1;
    }
    s
}
/// A `>` inside of quotes does not end a tag. `s` may begin in the middle of an attribute.
fn end_of_tag(s: &str) -> Option<usize> {
    // The class is always inside of double quotes, so begin after them.
    let from = s.find('"')? + 1;
    let mut quote = false;
    s[from..].char_indices().find_map(|(i, c)| {
        match c {
            '"' => quote = !quote,
            '>' if !quote => return Some(from + i),
            _ => {}
        }
        None
    })
}
/// The words without the markup, with the line breaks people made.
fn words(html: &str) -> String {
    let mut out = String::new();
    let mut rest = html;
    while let Some(i) = rest.find('<') {
        out += &rest[..i];
        rest = &rest[i + 1..];
        if ["br", "/p", "/blockquote", "/pre"].iter().any(|t| rest.starts_with(t)) {
            out.push('\n');
        }
        let mut quote = false;
        let end = rest.char_indices().find_map(|(i, c)| {
            if c == '"' {
                quote = !quote;
            }
            (c == '>' && !quote).then_some(i)
        });
        rest = end.map_or("", |e| &rest[e + 1..]);
    }
    out += rest;
    let out = plain(&out);
    let lines: Vec<String> = out.lines().map(|l| l.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|l| !l.is_empty()).collect();
    lines.join("\n")
}
fn plain(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out += &rest[..i];
        rest = &rest[i..];
        let end = rest.char_indices().take(10).find(|c| c.1 == ';').map(|c| c.0);
        let c = end.and_then(|e| match &rest[1..e] {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            n => {
                let n = n.strip_prefix('#')?;
                char::from_u32(match n.strip_prefix(['x', 'X']) {
                    Some(h) => u32::from_str_radix(h, 16).ok()?,
                    None => n.parse().ok()?,
                })
            }
        });
        match (c, end) {
            (Some(c), Some(e)) => {
                out.push(c);
                rest = &rest[e + 1..];
            }
            _ => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out + rest
}

/// Paid posts carry a mark that the law asks for; bookmakers give themselves away.
pub fn is_ad(text: &str) -> bool {
    let t = text.to_lowercase();
    ["erid:", "erid=", "erid ", "#реклама", "#ad ", "реклама. ооо", "реклама. ип", "реклама ооо", "реклама. ао", "фрибет", "промокод"].iter().any(|m| t.contains(m))
}

const PER_CHANNEL: usize = 30;
const DAYS: i64 = 7;

/// What there is now, newest first. `fresh` replaces what was known about the same posts.
pub fn merge(old: &[Post], fresh: Vec<Post>, channels: &[Channel], now: i64) -> Vec<Post> {
    let known: std::collections::HashSet<(String, u64)> = fresh.iter().map(|p| (p.channel.clone(), p.id)).collect();
    let mut all = fresh;
    all.extend(old.iter().filter(|p| !known.contains(&(p.channel.clone(), p.id))).cloned());
    all.retain(|p| p.at > now - DAYS * DAY && channels.iter().any(|c| c.name.eq_ignore_ascii_case(&p.channel)));
    all.sort_by(|a, b| b.at.cmp(&a.at).then(b.id.cmp(&a.id)));
    let mut count = std::collections::HashMap::new();
    let mut said = std::collections::HashSet::new();
    all.retain(|p| {
        let n: &mut usize = count.entry(p.channel.clone()).or_default();
        *n += 1;
        // Channels pass on the posts of each other word for word.
        let start: String = p.text.chars().filter(|c| c.is_alphanumeric()).take(60).collect::<String>().to_lowercase();
        *n <= PER_CHANNEL && (start.chars().count() < 30 || said.insert(start))
    });
    all
}

/// Topics in the order the channels are in.
pub fn topics(channels: &[Channel]) -> Vec<String> {
    let mut v: Vec<String> = vec![];
    for c in channels {
        if !v.contains(&c.topic) {
            v.push(c.topic.clone());
        }
    }
    v
}

/// The posts to show: all, or those of one topic.
pub fn shown<'a>(posts: &'a [Post], channels: &'a [Channel], hide_ads: bool, topic: Option<&'a str>) -> impl Iterator<Item = &'a Post> {
    posts.iter().filter(move |p| {
        let of = channels.iter().find(|c| c.name.eq_ignore_ascii_case(&p.channel));
        of.is_some_and(|c| topic.is_none_or(|t| c.topic == t)) && !(hide_ads && is_ad(&p.text))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    const PAGE: &str = r#"<div class="tgme_channel_info_header_title"><span dir="auto">АПЛ &bull; Футбол &amp; Англия</span></div>
<div class="tgme_widget_message_wrap js-widget_message_wrap"><div class="tgme_widget_message js-widget_message" data-post="tg_epl/44363" data-view="x">
<a class="tgme_widget_message_video_player ready" href="https://t.me/tg_epl/44363"><i class="tgme_widget_message_video_thumb" style="background-image:url('https://cdn4.telesco.pe/file/OJcx')"></i>
<time class="message_video_duration">0:20</time></a>
<div class="tgme_widget_message_text js-message_text" dir="auto"><b><tg-emoji emoji-id="5"><source srcset="data:image/svg+xml,a>b"><i class="emoji" style="background-image:url('//telegram.org/img/emoji/40/E29D84.png')"><b>❄️</b></i></tg-emoji></b> <b>РАЗДАЕМ ФРИБЕТЫ! </b><br/><br/>Без подарка не останется никто.</div>
<a class="tgme_widget_message_date" href="https://t.me/tg_epl/44363"><time datetime="2026-12-26T09:00:00+00:00" class="time">09:00</time></a></div></div>
<div class="tgme_widget_message_wrap js-widget_message_wrap"><div class="tgme_widget_message" data-post="tg_epl/44381">
<a class="tgme_widget_message_reply"><div class="tgme_widget_message_text js-message_reply_text" dir="auto">Старое</div></a>
<a class="tgme_widget_message_photo_wrap 52 12" href="https://t.me/tg_epl/44381" style="width:640px;background-image:url('https://cdn4.telesco.pe/file/Uxh.jpg')"></a>
<div class="tgme_widget_message_text js-message_text" dir="auto">«Астон Вилла» начинает с&nbsp;трех очков <div class="q">13 &lt; 14</div> конец &#33;</div>
<span class="tgme_widget_message_meta"><time datetime="2026-12-26T14:27:24+00:00" class="time">14:27</time></span></div></div>
<div class="tgme_widget_message_wrap js-widget_message_wrap"><div data-post="tg_epl/44382"><time datetime="2026-12-26T14:28:00+00:00"></time></div></div>"#;
    #[test]
    fn reads_a_page() {
        let v = page(PAGE, "tg_epl");
        assert_eq!(v.len(), 2, "one without words or pictures is left out");
        assert_eq!((v[0].id, v[0].video, v[0].text.as_str()), (44363, true, "❄️ РАЗДАЕМ ФРИБЕТЫ!\nБез подарка не останется никто."));
        assert_eq!(v[0].picture.as_deref(), Some("https://cdn4.telesco.pe/file/OJcx"));
        assert_eq!((v[1].id, v[1].video, v[1].text.as_str()), (44381, false, "«Астон Вилла» начинает с трех очков 13 < 14 конец !"));
        assert_eq!(v[1].picture.as_deref(), Some("https://cdn4.telesco.pe/file/Uxh.jpg"));
        assert_eq!(v[1].at - v[0].at, 5 * 3600 + 27 * 60 + 24);
        assert_eq!(v[1].link(), "tg://resolve?domain=tg_epl&post=44381");
        assert!(v[0].name.ends_with("Футбол & Англия"));
        assert!(page("<html>nothing", "x").is_empty() && page("", "x").is_empty());
    }
    #[test]
    fn broken_pages_do_no_harm() {
        for i in (0..PAGE.len()).filter(|i| PAGE.is_char_boundary(*i)) {
            let _ = (page(&PAGE[..i], "x"), page(&PAGE[i..], "x"));
        }
    }
    #[test]
    fn pictures_come_from_telegram_alone() {
        assert!(trusted("https://cdn4.telesco.pe/file/a.jpg"));
        for u in ["http://cdn4.telesco.pe/a", "https://evil.com/.telesco.pe", "https://telesco.pe.evil.com/a", "https://x@evil.com:1.telesco.pe/a", "file:///c:/a"] {
            assert!(!trusted(u), "{u}");
        }
    }
    #[test]
    fn understands_what_people_type() {
        let c = |s| channel(s, "Разное").map(|c| (c.name, c.topic));
        let is = |n: &str, t: &str| Some((n.to_string(), t.to_string()));
        assert_eq!(c("@tg_epl АПЛ"), is("tg_epl", "АПЛ"));
        assert_eq!(c("https://t.me/s/durov"), is("durov", "Разное"));
        assert_eq!(c(" t.me/durov/552  Мои каналы "), is("durov", "Мои каналы"));
        for bad in ["", "@", "a b", "https://evil.com/x", "t.me/+mHyqgh5v", "имя", "../../x"] {
            assert_eq!(c(bad), None, "{bad}");
        }
    }
    #[test]
    fn advertising_is_recognised() {
        assert!(is_ad("Курс. Реклама. ООО «Школа», erid: 2W5zF") && is_ad("ФРИБЕТЫ всем"));
        assert!(!is_ad("Ходовой тест на меридиане: Meridian 5") && !is_ad("«Челси» выиграл"));
    }
    #[test]
    fn puts_channels_together() {
        let p = |c: &str, id, at, t: &str| Post { channel: c.into(), id, at, text: t.into(), ..Default::default() };
        let ch = |n: &str, t: &str| Channel { name: n.into(), topic: t.into() };
        let channels = [ch("epl", "Футбол"), ch("news", "Осетия"), ch("city", "Осетия")];
        let now = 100 * DAY;
        let long = "На улице Коцоева подсветили памятник Иссе Плиеву, сообщает администрация";
        let old = [p("epl", 1, now - 50, "старый текст"), p("gone", 1, now, "?"), p("epl", 0, now - 8 * DAY, "давно")];
        let v = merge(&old, vec![p("epl", 1, now - 50, "исправленный"), p("news", 5, now - 10, long), p("city", 9, now - 20, &format!("🏛 {long}"))], &channels, now);
        assert_eq!(v.iter().map(|p| (p.channel.as_str(), p.id)).collect::<Vec<_>>(), [("news", 5), ("epl", 1)], "a copy of the same news is told once");
        assert_eq!(v[1].text, "исправленный");
        assert_eq!(topics(&channels), ["Футбол", "Осетия"]);
        assert_eq!(shown(&v, &channels, true, Some("Осетия")).count(), 1);
        assert_eq!(shown(&v, &channels, true, None).count(), 2);
    }
}
