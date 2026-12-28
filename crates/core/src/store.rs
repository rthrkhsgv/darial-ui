//! Things the user keeps: to-dos, own events, screen time. Plain JSON files, written atomically.
use crate::date::Date;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Files that were there but could be neither read nor moved out of the way.
static UNREAD: Mutex<Vec<PathBuf>> = Mutex::new(vec![]);

/// The text of a file, or `None` if there is no such file. What the program cannot read it would
/// replace with the next save, so a file that is busy is tried again, and one that is not proper
/// text is copied to `.bad` first.
pub fn read(path: &Path) -> Option<String> {
    for wait in [0, 50, 150, 400, 900] {
        std::thread::sleep(std::time::Duration::from_millis(wait));
        match std::fs::read(path) {
            Ok(b) => {
                if let Some(b) = b.strip_prefix(&[0xff, 0xfe]) {
                    // What Notepad calls Unicode. Keep the original before any lossy recovery, as for UTF-8.
                    let (pairs, tail) = b.as_chunks::<2>();
                    let units: Vec<_> = pairs.iter().map(|c| u16::from_le_bytes(*c)).collect();
                    let text = String::from_utf16(&units);
                    if !tail.is_empty() || text.is_err() {
                        let _ = std::fs::copy(path, path.with_extension("bad"));
                    }
                    return Some(text.unwrap_or_else(|_| String::from_utf16_lossy(&units)));
                }
                let b = b.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&b);
                if std::str::from_utf8(b).is_err() {
                    let _ = keep_bad(path, true);
                }
                return Some(String::from_utf8_lossy(b).into_owned());
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
            Err(_) => {}
        }
    }
    // Whoever holds it from being read mostly holds it from being moved as well. Then that is left for the next save.
    if keep_bad(path, false).is_err() {
        UNREAD.lock().unwrap().push(path.into());
    }
    None
}
/// Puts a file aside as `.bad`, with the time of now: a file keeps its old one when it is copied or renamed,
/// and how long ago this happened matters.
fn keep_bad(path: &Path, copy: bool) -> std::io::Result<()> {
    let bad = path.with_extension("bad");
    if copy {
        std::fs::copy(path, &bad)?;
    } else {
        std::fs::rename(path, &bad)?;
    }
    let _ = std::fs::File::options().write(true).open(&bad).and_then(|f| f.set_modified(std::time::SystemTime::now()));
    Ok(())
}

/// Reads a file, or gives the default. A file that makes no sense is kept as `.bad`, also when most of it does:
/// of a list only the entries are left out that nobody can read.
pub fn load<T: DeserializeOwned + Default>(path: &Path) -> T {
    let Some(text) = read(path) else { return T::default() };
    if let Ok(all) = serde_json::from_str(&text) {
        return all;
    }
    let rest = serde_json::from_str(&text).ok().and_then(sound);
    let _ = keep_bad(path, rest.is_some());
    rest.unwrap_or_default()
}
/// What there is without the entries that do not fit, in the list itself or in the lists of an object.
fn sound<T: DeserializeOwned>(mut all: Value) -> Option<T> {
    let fits = |v: Value| serde_json::from_value::<T>(v).is_ok();
    match &mut all {
        Value::Array(list) => list.retain(|x| fits(Value::Array(vec![x.clone()]))),
        Value::Object(o) => {
            // Each entry is tried alone, next to what is no list.
            let mut rest = o.clone();
            rest.values_mut().filter_map(Value::as_array_mut).for_each(Vec::clear);
            for (key, list) in o.iter_mut().filter_map(|(k, v)| Some((k, v.as_array_mut()?))) {
                list.retain(|x| {
                    let mut one = rest.clone();
                    one.insert(key.clone(), Value::Array(vec![x.clone()]));
                    fits(Value::Object(one))
                });
            }
        }
        _ => {}
    }
    serde_json::from_value(all).ok()
}

pub fn save<T: Serialize>(path: &Path, value: &T) -> std::io::Result<()> {
    write_atomic(path, serde_json::to_string_pretty(value)?.as_bytes())
}

pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);
    let name = path.file_name().ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "missing file name"))?;
    // Separate status-line processes can save the same file at the same time.
    // Never truncate or rename a temp file that belongs to another writer.
    let (tmp, mut f) = loop {
        let mut temp_name = name.to_os_string();
        temp_name.push(format!(".{}.{}.tmp", std::process::id(), NEXT_TEMP.fetch_add(1, Ordering::Relaxed)));
        let tmp = path.with_file_name(temp_name);
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&tmp) {
            Ok(f) => break (tmp, f),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    };
    // Or a power cut could leave the new name with nothing behind it.
    let written = f.write_all(bytes).and_then(|_| f.sync_all());
    drop(f);
    let result = written.and_then(|_| {
        let mut unread = UNREAD.lock().unwrap();
        if unread.iter().any(|p| p == path) {
            match keep_bad(path, false) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
                _ => unread.retain(|p| p != path),
            }
        }
        std::fs::rename(&tmp, path)
    });
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

/// A timer that outlives a restart of the program.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct KeptTimer {
    pub total: i64,
    /// Milliseconds that were left when it was written down.
    pub left: i64,
    /// That moment, in seconds since 1970.
    pub at: i64,
    pub paused: bool,
    pub focus: bool,
}
impl KeptTimer {
    /// Milliseconds left now, if it still runs.
    pub fn now(&self, utc: i64) -> Option<i64> {
        let gone = if self.paused { 0 } else { (utc - self.at).max(0) * 1000 };
        Some(self.left - gone).filter(|l| self.total > 0 && *l > 0)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Todo {
    pub text: String,
    #[serde(default)]
    pub done: bool,
    pub day: Date,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OwnEvent {
    pub title: String,
    pub start: i64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ScreenTime {
    /// Day → app → seconds.
    pub days: BTreeMap<String, BTreeMap<String, i64>>,
}

impl ScreenTime {
    pub fn add(&mut self, day: Date, app: &str, secs: i64) {
        *self.days.entry(day.key()).or_default().entry(app.to_string()).or_default() += secs;
        let oldest = day.add(-60).key();
        self.days.retain(|k, _| *k >= oldest);
    }
    pub fn total(&self, day: Date) -> i64 {
        self.days.get(&day.key()).map_or(0, |d| d.values().sum())
    }
    pub fn top(&self, day: Date, n: usize) -> Vec<(String, i64)> {
        let mut v: Vec<_> = self.days.get(&day.key()).into_iter().flatten().map(|(a, s)| (a.clone(), *s)).collect();
        v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        v.truncate(n);
        v
    }
}

/// Smooth is removed and the settings stay: what nobody would miss goes, copies of what is elsewhere and notes of the program to itself.
pub fn forget(dir: &Path) {
    for f in ["claude.json", "crash.txt", "update.json", "timer.json"] {
        let _ = std::fs::remove_file(dir.join(f));
    }
    let _ = std::fs::remove_dir_all(dir.join("calendars"));
    // Only goes if nothing is left in it.
    let _ = std::fs::remove_dir(dir);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_timer_goes_on() {
        let t = KeptTimer { total: 600, left: 90_000, at: 1000, paused: false, focus: true };
        assert_eq!((t.now(1002), t.now(990), t.now(1090)), (Some(88_000), Some(90_000), None));
        assert_eq!(KeptTimer { paused: true, ..t }.now(5000), Some(90_000));
        assert_eq!(KeptTimer::default().now(0), None);
    }
    #[test]
    fn forgets_only_what_is_not_the_users() {
        let dir = std::env::temp_dir().join(format!("smooth-forget-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("calendars")).unwrap();
        for f in ["claude.json", "crash.txt", "update.json", "calendars/a.ics", "config.toml", "todos.json"] {
            std::fs::write(dir.join(f), "x").unwrap();
        }
        forget(&dir);
        let mut left: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name().into_string().unwrap()).collect();
        left.sort();
        assert_eq!(left, ["config.toml", "todos.json"]);
        left.iter().for_each(|f| std::fs::remove_file(dir.join(f)).unwrap());
        forget(&dir);
        assert!(!dir.exists(), "an empty folder is of no use to anyone");
    }
    #[test]
    fn broken_file_is_kept() {
        let p = std::env::temp_dir().join(format!("smooth-test-{}.json", std::process::id()));
        std::fs::write(&p, "{oops").unwrap();
        let v: Vec<Todo> = load(&p);
        assert!(v.is_empty() && p.with_extension("bad").exists());
        save(&p, &vec![Todo { text: "x".into(), done: true, day: Date::new(2026, 1, 2) }]).unwrap();
        assert_eq!(load::<Vec<Todo>>(&p).len(), 1);
        let _ = std::fs::remove_file(&p);
        let _ = std::fs::remove_file(p.with_extension("bad"));
    }
    #[cfg(windows)]
    #[test]
    fn a_busy_file_is_not_replaced() {
        use std::os::windows::fs::OpenOptionsExt;
        let p = std::env::temp_dir().join(format!("smooth-busy-{}.json", std::process::id()));
        let bad = p.with_extension("bad");
        std::fs::write(&p, "[1,2,3]").unwrap();
        // As a backup or a virus scanner may hold it: nobody else can read it or move it.
        let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(&p).unwrap();
        assert!(load::<Vec<i32>>(&p).is_empty());
        assert!(save(&p, &vec![4]).is_err() && !bad.exists());
        drop(held);
        save(&p, &vec![4]).unwrap();
        assert_eq!((std::fs::read_to_string(&bad).unwrap().as_str(), load::<Vec<i32>>(&p)), ("[1,2,3]", vec![4]));
        // Only once: from here on it is our own.
        save(&p, &vec![5]).unwrap();
        assert_eq!(std::fs::read_to_string(&bad).unwrap(), "[1,2,3]");
        let _ = (std::fs::remove_file(&p), std::fs::remove_file(&bad), std::fs::remove_file(p.with_extension("tmp")));
    }
    #[test]
    fn one_bad_entry_does_not_cost_the_list() {
        let p = std::env::temp_dir().join(format!("smooth-entry-{}.json", std::process::id()));
        let bad = p.with_extension("bad");
        let day = r#"{"y":2026,"m":12,"d":24}"#;
        std::fs::write(&p, format!(r#"[{{"text":"a","done":true,"day":{day}}},{{"text":"no day"}},{{"text":"b","day":{day}}},7]"#)).unwrap();
        let long_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(90 * 86400);
        std::fs::File::options().write(true).open(&p).unwrap().set_modified(long_ago).unwrap();
        let v: Vec<Todo> = load(&p);
        assert_eq!(v.iter().map(|t| (t.text.as_str(), t.done)).collect::<Vec<_>>(), [("a", true), ("b", false)]);
        assert!(p.exists() && bad.exists(), "what was left out is still somewhere");
        assert!(bad.metadata().unwrap().modified().unwrap() > long_ago + std::time::Duration::from_secs(86400), "it was put there now");
        std::fs::write(&p, r##"{"items":[{"id":1,"at":5,"pinned":true,"kind":{"Text":"a"}},{"id":2,"at":6,"pinned":false},{"id":3,"kind":{"Text":"c"}}]}"##).unwrap();
        let s: crate::stash::Stash = load(&p);
        assert_eq!(s.items.iter().map(|i| (i.id, i.pinned)).collect::<Vec<_>>(), [(1, true), (3, false)]);
        let _ = std::fs::remove_file(&p);
        let _ = std::fs::remove_file(&bad);
    }
    #[test]
    fn reads_what_editors_write() {
        let p = std::env::temp_dir().join(format!("smooth-read-{}.txt", std::process::id()));
        let bad = p.with_extension("bad");
        assert_eq!(read(&p), None);
        for (bytes, text, kept) in [(&b"\xef\xbb\xbf\xc5\xbb"[..], "Ż", false), (b"\xff\xfe\x7b\x01a\0", "Ża", false), (b"a = \xaf", "a = \u{fffd}", true)] {
            std::fs::write(&p, bytes).unwrap();
            assert_eq!((read(&p).as_deref(), bad.exists()), (Some(text), kept));
        }
        let _ = std::fs::remove_file(&p);
        let _ = std::fs::remove_file(&bad);
    }
    fn atomic_test_dir(name: &str) -> std::path::PathBuf {
        let time = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("smooth-atomic-{name}-{}-{time}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        dir
    }
    #[test]
    fn atomic_write_does_not_take_another_temp_file() {
        let dir = atomic_test_dir("occupied");
        let dest = dir.join("claude.json");
        let occupied = dest.with_extension("tmp");
        std::fs::write(&occupied, b"another writer").unwrap();
        let written = write_atomic(&dest, b"new data");
        let contents = std::fs::read(&dest);
        let other = std::fs::read(&occupied);
        std::fs::remove_dir_all(&dir).unwrap();
        written.unwrap();
        assert_eq!(contents.unwrap(), b"new data");
        assert_eq!(other.unwrap(), b"another writer");
    }
    #[test]
    fn concurrent_atomic_writes_do_not_share_a_temp_file() {
        let dir = atomic_test_dir("concurrent");
        let dest = dir.join("claude.json");
        let payloads: Vec<Vec<u8>> = (0..8).map(|i| vec![b'a' + i; 1024 * 1024]).collect();
        let barrier = std::sync::Barrier::new(payloads.len());
        let results = std::thread::scope(|scope| {
            let threads: Vec<_> = payloads
                .iter()
                .map(|bytes| {
                    let (dest, barrier) = (&dest, &barrier);
                    scope.spawn(move || {
                        barrier.wait();
                        write_atomic(dest, bytes)
                    })
                })
                .collect();
            threads.into_iter().map(|thread| thread.join().unwrap()).collect::<Vec<_>>()
        });
        let data = std::fs::read(&dest).unwrap();
        let files = std::fs::read_dir(&dir).unwrap().count();
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(results.iter().all(Result::is_ok), "{results:?}");
        assert!(payloads.contains(&data));
        assert_eq!(files, 1);
    }
    #[test]
    fn failed_atomic_rename_cleans_its_temp_file() {
        let dir = atomic_test_dir("rename");
        let dest = dir.join("existing");
        std::fs::create_dir(&dest).unwrap();
        let result = write_atomic(&dest, b"new data");
        let files = std::fs::read_dir(&dir).unwrap().count();
        assert!(dest.is_dir());
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(result.is_err());
        assert_eq!(files, 1);
    }
    fn utf16(units: &[u16]) -> Vec<u8> {
        let mut bytes = vec![0xff, 0xfe];
        bytes.extend(units.iter().flat_map(|u| u.to_le_bytes()));
        bytes
    }
    #[test]
    fn odd_utf16_byte_is_kept_before_the_next_save() {
        let p = std::env::temp_dir().join(format!("smooth-odd-utf16-{}.json", std::process::id()));
        let bad = p.with_extension("bad");
        let mut bytes = utf16(&"[1,2]".encode_utf16().collect::<Vec<_>>());
        bytes.push(0xff);
        std::fs::write(&p, &bytes).unwrap();
        assert_eq!(load::<Vec<i32>>(&p), [1, 2]);
        save(&p, &vec![3]).unwrap();
        assert_eq!(std::fs::read(&bad).unwrap(), bytes);
        std::fs::remove_file(p).unwrap();
        std::fs::remove_file(bad).unwrap();
    }
    #[test]
    fn unpaired_utf16_surrogate_is_kept_before_the_next_save() {
        let p = std::env::temp_dir().join(format!("smooth-surrogate-utf16-{}.json", std::process::id()));
        let bad = p.with_extension("bad");
        let bytes = utf16(&[b'[' as u16, b'"' as u16, 0xd800, b'"' as u16, b']' as u16]);
        std::fs::write(&p, &bytes).unwrap();
        assert_eq!(load::<Vec<String>>(&p), ["\u{fffd}"]);
        save(&p, &vec!["kept"]).unwrap();
        assert_eq!(std::fs::read(&bad).unwrap(), bytes);
        std::fs::remove_file(p).unwrap();
        std::fs::remove_file(bad).unwrap();
    }
    #[test]
    fn screen_time() {
        let mut s = ScreenTime::default();
        let d = Date::new(2026, 12, 24);
        s.add(d.add(-100), "Old", 5);
        s.add(d, "Edge", 60);
        s.add(d, "Notepad", 90);
        s.add(d, "Edge", 60);
        assert_eq!((s.total(d), s.top(d, 1)), (210, vec![("Edge".into(), 120)]));
        assert_eq!(s.days.len(), 1);
    }
}
