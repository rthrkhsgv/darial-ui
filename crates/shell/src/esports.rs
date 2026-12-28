//! The key of PandaScore, which knows the matches of Dota 2, Counter-Strike, League of Legends and others. It is the user's own.
use crate::jobs::{Link, Msg};
use crate::telegram::crypt;
use smooth_core::i18n::tr;
use smooth_core::sports::{looks_like_a_key, PANDA};
use smooth_platform::util::{data_dir, thread};
use smooth_platform::web;
use std::path::PathBuf;

fn file() -> PathBuf {
    data_dir().join("pandascore.key")
}
fn key() -> Option<String> {
    String::from_utf8(crypt(&std::fs::read(file()).ok()?, false)?).ok().filter(|k| looks_like_a_key(k))
}
pub fn known() -> bool {
    key().is_some()
}
pub fn forget() {
    let _ = std::fs::remove_file(file());
}
fn with(url: &str, key: &str) -> String {
    format!("{url}{}token={key}", if url.contains('?') { '&' } else { '?' })
}
/// Fetches a page about matches. Those of PandaScore need the key; without one they are left out.
pub fn get(url: &str) -> Option<String> {
    let url = if url.starts_with(PANDA) { with(url, &key()?) } else { url.to_string() };
    // A tournament of tennis comes as a whole.
    web::fetch(&url, 24 << 20, |_| {}).ok().map(|b| String::from_utf8_lossy(&b).into_owned())
}
/// Tries a new key, and keeps it if it works.
pub fn connect(link: &Link, key: &str) {
    let (link, key) = (link.clone(), key.trim().to_string());
    thread("esports", move || {
        let ask = || {
            if !looks_like_a_key(&key) {
                return Err(tr("This does not look like a key of PandaScore"));
            }
            web::get(&with(&format!("{PANDA}/matches/upcoming?per_page=1"), &key)).map_err(|e| match web::code(&e) {
                Some(401 | 403) => tr("PandaScore does not accept this key"),
                _ => tr("PandaScore does not answer"),
            })?;
            let kept = crypt(key.as_bytes(), true).is_some_and(|b| std::fs::write(file(), b).is_ok());
            kept.then_some(()).ok_or(tr("The key could not be kept"))
        };
        link.send(Msg::Panda(ask()));
    });
}
