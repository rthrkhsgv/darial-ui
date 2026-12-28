//! Settings, notes and the calendar in one file, and back. The key of the bot and what was copied stay out of it.
use serde_json::{json, Map, Value};
use smooth_core::i18n::tr;
use smooth_platform::util::data_dir;
use std::path::{Path, PathBuf};
use windows::core::*;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const KIND: &str = "darial-ui-backup";
const FILES: [&str; 11] = ["config.toml", "todos.json", "events.json", "calendar.json", "calendar.txt", "world.json", "world.txt", "clock.txt", "tiles.txt", "layers.json", "screen.json"];
/// Nothing of a sensible size is refused, but a file that is no backup should not fill the memory.
const LARGEST: u64 = 512 << 20;

const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
fn encode(b: &[u8]) -> String {
    let mut s = String::with_capacity(b.len().div_ceil(3) * 4);
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            s.push(if i <= c.len() { ABC[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    s
}
fn decode(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(s.len() / 4 * 3);
    let (mut n, mut bits) = (0u32, 0);
    for c in s.bytes().filter(|c| *c != b'=') {
        n = n << 6 | ABC.iter().position(|a| *a == c)? as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((n >> bits) as u8);
            n &= (1 << bits) - 1;
        }
    }
    Some(out)
}
/// A name from a backup may only lead to where one of ours belongs: a file of the list, or `notes/<note>/<file>`.
fn allowed(name: &str) -> bool {
    let plain = |s: &str| !s.is_empty() && s.len() < 100 && !s.starts_with('.') && !s.ends_with(['.', ' ']) && s.chars().all(|c| c.is_alphanumeric() || " ._-()".contains(c));
    match name.split('/').collect::<Vec<_>>()[..] {
        [f] => FILES.contains(&f),
        ["notes", note, f] => plain(note) && plain(f) && ["txt", "png", "jpg", "jpeg", "bmp", "webp", "gif"].iter().any(|e| f.to_lowercase().ends_with(&format!(".{e}"))),
        _ => false,
    }
}

fn collect(dir: &Path) -> Value {
    let mut m = Map::new();
    let mut add = |name: String, f: &Path| {
        if let Some(b) = allowed(&name).then(|| std::fs::read(f).ok()).flatten() {
            m.insert(name, encode(&b).into());
        }
    };
    for f in FILES {
        add(f.into(), &dir.join(f));
    }
    let inside = |d: &Path| std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| (e.file_name().to_string_lossy().into_owned(), e.path())).collect::<Vec<_>>();
    for (note, d) in inside(&dir.join("notes")) {
        for (f, p) in inside(&d) {
            add(format!("notes/{note}/{f}"), &p);
        }
    }
    json!({ "kind": KIND, "version": 1, "program": env!("CARGO_PKG_VERSION"), "files": m })
}
/// Everything is read and checked before the first file is touched.
fn open(text: &str) -> Option<Vec<(String, Vec<u8>)>> {
    let v: Value = serde_json::from_str(text).ok()?;
    if v["kind"] != KIND || v["version"].as_u64()? > 1 {
        return None;
    }
    v["files"].as_object()?.iter().map(|(n, b)| Some((allowed(n).then(|| n.clone())?, decode(b.as_str()?)?))).collect()
}
fn put(dir: &Path, all: &[(String, Vec<u8>)]) -> std::io::Result<()> {
    // The notes of the backup replace those of now, which are kept beside them once.
    if all.iter().any(|f| f.0.starts_with("notes/")) && dir.join("notes").exists() {
        let aside = dir.join("notes before the backup");
        let _ = std::fs::remove_dir_all(&aside);
        std::fs::rename(dir.join("notes"), aside)?;
    }
    for (name, b) in all {
        let f = dir.join(name);
        std::fs::create_dir_all(f.parent().unwrap_or(dir))?;
        std::fs::write(f, b)?;
    }
    Ok(())
}

/// Ask where to and write it there. `None`: the user thought better of it.
pub fn save(day: &str) -> Option<std::result::Result<PathBuf, String>> {
    let f = dialog(true, &format!("Darial UI {day}.darial"))?;
    Some(std::fs::write(&f, collect(&data_dir()).to_string()).map(|_| f).map_err(|e| e.to_string()))
}
/// Ask for a file and look whether it is one of ours.
pub fn choose() -> Option<std::result::Result<PathBuf, String>> {
    let f = dialog(false, "")?;
    let small = std::fs::metadata(&f).is_ok_and(|m| m.len() < LARGEST);
    let good = small && std::fs::read_to_string(&f).ok().and_then(|t| open(&t)).is_some();
    if !good {
        return Some(Err(tr("This is not a backup of Darial UI").into()));
    }
    let text = HSTRING::from(tr("Settings, notes and the calendar will be replaced with those of the backup. Go on?"));
    let yes = unsafe { MessageBoxW(None, &text, &HSTRING::from(smooth_core::APP), MB_YESNO | MB_ICONQUESTION | MB_SETFOREGROUND) } == IDYES;
    yes.then_some(Ok(f))
}
/// Happens in a new process, once the one that was running has saved and gone.
pub fn restore(f: &Path) -> std::result::Result<(), String> {
    let text = std::fs::read_to_string(f).map_err(|e| e.to_string())?;
    let all = open(&text).ok_or(tr("This is not a backup of Darial UI"))?;
    put(&data_dir(), &all).map_err(|e| e.to_string())?;
    // The cursors belong to Windows, so the settings alone do not change them.
    let set = smooth_core::config::Config::load(&data_dir().join("config.toml")).look.cursor;
    if !set.is_empty() {
        let _ = crate::cursors::apply(&set);
    }
    Ok(())
}

/// Blocks, so call it on its own thread.
fn dialog(save: bool, name: &str) -> Option<PathBuf> {
    unsafe {
        CoUninitialize();
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let d: IFileDialog = if save { CoCreateInstance(&FileSaveDialog, None, CLSCTX_ALL).ok()? } else { CoCreateInstance(&FileOpenDialog, None, CLSCTX_ALL).ok()? };
        let kind = HSTRING::from(tr("Backup of Darial UI"));
        d.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: PCWSTR(kind.as_ptr()), pszSpec: w!("*.darial") }]).ok()?;
        d.SetDefaultExtension(w!("darial")).ok()?;
        if save {
            d.SetFileName(&HSTRING::from(name)).ok()?;
        }
        d.Show(None).ok()?;
        d.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok().map(smooth_platform::util::take).map(PathBuf::from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bytes_survive() {
        for n in 0..70usize {
            let b: Vec<u8> = (0..n).map(|i| (i * 37 + n) as u8).collect();
            assert_eq!(decode(&encode(&b)).as_deref(), Some(&b[..]));
        }
        assert_eq!((encode(b"Darial"), decode("%%")), ("RGFyaWFs".into(), None));
    }
    #[test]
    fn nothing_leads_outside() {
        for good in ["config.toml", "notes/1/look.txt", "notes/2026-12-27 10.15/фото 1.png"] {
            assert!(allowed(good), "{good}");
        }
        for bad in [
            "",
            "telegram.key",
            "yandex.key",
            "../config.toml",
            "notes/../../x.txt",
            "notes/1/run.exe",
            "notes/1/a.txt:x",
            "C:/x.txt",
            "notes\\1\\a.txt",
            "notes/1/2/a.txt",
            "notes//a.txt",
            "notes/1/..txt",
        ] {
            assert!(!allowed(bad), "{bad}");
        }
        assert!(open(r#"{"kind":"darial-ui-backup","version":1,"files":{"config.toml":"QQ==","../x":"QQ=="}}"#).is_none());
        assert!(open("{}").is_none() && open("").is_none());
    }
    #[test]
    fn there_and_back() {
        let t = std::env::temp_dir().join(format!("darial-backup-{}", std::process::id()));
        let (a, b) = (t.join("a"), t.join("b"));
        std::fs::create_dir_all(a.join("notes/7")).unwrap();
        std::fs::create_dir_all(b.join("notes/old")).unwrap();
        for (f, s) in [("config.toml", "x=1"), ("notes/7/text.txt", "привет"), ("telegram.key", "secret"), ("stash.json", "copied")] {
            std::fs::write(a.join(f), s).unwrap();
        }
        let text = collect(&a).to_string();
        put(&b, &open(&text).unwrap()).unwrap();
        assert_eq!(std::fs::read_to_string(b.join("notes/7/text.txt")).unwrap(), "привет");
        assert!(!b.join("telegram.key").exists() && !b.join("stash.json").exists() && !b.join("notes/old").exists());
        assert!(b.join("notes before the backup/old").exists());
        std::fs::remove_dir_all(t).unwrap();
    }
}
