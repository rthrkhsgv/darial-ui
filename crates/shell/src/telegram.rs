//! Reminders in Telegram, through a bot the user has made for that. Its key stays on this computer, encrypted by Windows for
//! this user, and is sent nowhere but to Telegram.
use crate::jobs::{Link, Msg};
use serde_json::{json, Value};
use smooth_core::i18n::tr;
use smooth_platform::util::{data_dir, thread};
use smooth_platform::web;
use std::path::PathBuf;
use windows::Win32::Foundation::{LocalFree, HLOCAL};
use windows::Win32::Security::Cryptography::{CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB};

/// How far the connection has come.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    /// The name of the bot, without `@`; empty if there is none.
    pub bot: String,
    /// Who the reminders go to; empty until the user has written to the bot.
    pub to: String,
}
#[derive(Clone, Debug, Default, PartialEq)]
struct Kept {
    key: String,
    chat: i64,
    state: State,
}

fn file() -> PathBuf {
    data_dir().join("telegram.key")
}
pub fn crypt(data: &[u8], lock: bool) -> Option<Vec<u8>> {
    let from = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 };
    let mut out = CRYPT_INTEGER_BLOB::default();
    unsafe {
        let done = if lock {
            CryptProtectData(&from, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out)
        } else {
            CryptUnprotectData(&from, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out)
        };
        done.ok()?;
        let v = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(Some(HLOCAL(out.pbData as _)));
        Some(v)
    }
}
impl Kept {
    fn load() -> Option<Kept> {
        let v: Value = serde_json::from_slice(&crypt(&std::fs::read(file()).ok()?, false)?).ok()?;
        let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
        Some(Kept { key: s("key"), chat: v["chat"].as_i64().unwrap_or(0), state: State { bot: s("bot"), to: s("to") } }).filter(|k| looks_right(&k.key))
    }
    fn save(&self) -> Option<()> {
        let v = json!({ "key": self.key, "chat": self.chat, "bot": self.state.bot, "to": self.state.to }).to_string();
        std::fs::write(file(), crypt(v.as_bytes(), true)?).ok()
    }
    fn ask(&self, method: &str) -> windows::core::Result<Value> {
        web::get(&format!("https://api.telegram.org/bot{}/{method}", self.key)).map(|t| serde_json::from_str::<Value>(&t).unwrap_or_default())
    }
    fn send(&self, text: &str) -> bool {
        self.chat != 0 && self.ask(&format!("sendMessage?chat_id={}&text={}", self.chat, quote(text))).is_ok_and(|v| v["ok"] == true)
    }
}
/// `123456789:AAF…`: only this may become a part of an address.
fn looks_right(key: &str) -> bool {
    key.split_once(':').is_some_and(|(id, rest)| {
        (5..=20).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_digit()) && (30..=80).contains(&rest.len()) && rest.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
    })
}
fn quote(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}
/// Whoever wrote to the bot last, in a chat of two.
fn writer(updates: &Value) -> Option<(i64, String)> {
    updates["result"].as_array()?.iter().rev().find_map(|u| {
        let c = &u["message"]["chat"];
        let name = [c["first_name"].as_str(), c["last_name"].as_str()].into_iter().flatten().collect::<Vec<_>>().join(" ");
        (c["type"] == "private").then_some((c["id"].as_i64()?, if name.is_empty() { c["username"].as_str().unwrap_or("?").into() } else { name }))
    })
}

pub fn state() -> State {
    Kept::load().map(|k| k.state).unwrap_or_default()
}
pub fn disconnect() {
    let _ = std::fs::remove_file(file());
}
/// With a new key, or an empty one to look whether the user has written to the bot by now.
pub fn connect(link: &Link, key: &str) {
    let (link, key) = (link.clone(), key.trim().to_string());
    thread("telegram", move || link.send(Msg::Telegram(try_connect(&key))));
}
fn try_connect(key: &str) -> Result<State, String> {
    let mut k = if key.is_empty() { Kept::load().ok_or("")? } else { Kept { key: key.into(), ..Default::default() } };
    if !looks_right(&k.key) {
        return Err(tr("This does not look like the key of a bot").into());
    }
    let say = |e: windows::core::Error| if e.message().starts_with("HTTP 401") || web::missing(&e) { tr("Telegram does not know this key") } else { tr("Telegram does not answer") }.to_string();
    k.state.bot = k.ask("getMe").map_err(say)?["result"]["username"].as_str().ok_or(tr("Telegram does not answer"))?.to_string();
    if let Some((id, name)) = writer(&k.ask("getUpdates?timeout=0").map_err(say)?) {
        (k.chat, k.state.to) = (id, name);
    }
    k.save().ok_or(tr("The key could not be kept"))?;
    if k.chat != 0 {
        k.send(tr("Darial UI is connected. Reminders will come here."));
    }
    Ok(k.state)
}
/// Blocks for as long as it takes: a laptop that has just woken up has no network yet.
pub fn send(text: &str) -> bool {
    let Some(k) = Kept::load().filter(|k| k.chat != 0) else { return false };
    (0..5).any(|n| {
        std::thread::sleep(std::time::Duration::from_secs(n * 8));
        k.send(text)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_key_becomes_an_address() {
        let good = format!("123456789:{}", "Aa0-_".repeat(7));
        assert!(looks_right(&good));
        for bad in ["", ":", "123456789:short", "12a456789:Aa0-_Aa0-_Aa0-_Aa0-_Aa0-_Aa0-_Aa0-_", &format!("{good}/../x"), &format!("{good}?a"), &good.replace(':', "")] {
            assert!(!looks_right(bad), "{bad}");
        }
    }
    #[test]
    fn the_last_private_chat_counts() {
        let v: Value = serde_json::from_str(r#"{"ok":true,"result":[{"message":{"chat":{"id":5,"type":"private","first_name":"A"}}},{"message":{"chat":{"id":7,"type":"private","first_name":"Alan","last_name":"K"}}},{"message":{"chat":{"id":-9,"type":"group","title":"x"}}},{"edited":1}]}"#).unwrap();
        assert_eq!(writer(&v), Some((7, "Alan K".into())));
        assert_eq!(writer(&json!({"ok": true, "result": []})), None);
        assert_eq!(quote("Ужин в 9&x"), "%D0%A3%D0%B6%D0%B8%D0%BD%20%D0%B2%209%26x");
    }
    #[test]
    fn windows_locks_and_unlocks() {
        let c = crypt(b"secret", true).unwrap();
        assert!(!c.windows(6).any(|w| w == b"secret"));
        assert_eq!(crypt(&c, false).unwrap(), b"secret");
    }
}
