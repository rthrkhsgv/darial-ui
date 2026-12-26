//! Заметки на диске: папка на каждую, в ней текст, вид и фотографии обычными файлами.
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub at: Option<(i32, i32)>,
    pub size: Option<(i32, i32)>,
    pub color: usize,
    pub font: u32,
    /// Поверх всех окон.
    pub top: bool,
}
impl Default for Look {
    fn default() -> Self {
        Look { at: None, size: None, color: 0, font: 100, top: false }
    }
}
impl Look {
    pub fn parse(s: &str) -> Look {
        let mut out = Look::default();
        let pair = |v: &str| v.split_once(',').and_then(|(a, b)| Some((a.trim().parse().ok()?, b.trim().parse().ok()?)));
        for (k, v) in s.lines().filter_map(|l| l.split_once('=')) {
            match k {
                "at" => out.at = pair(v),
                "size" => out.size = pair(v).filter(|s: &(i32, i32)| (50..10_000).contains(&s.0) && (50..10_000).contains(&s.1)),
                "color" => out.color = v.parse().unwrap_or(0),
                "font" => out.font = v.parse().unwrap_or(100).clamp(60, 250),
                "top" => out.top = v == "1",
                _ => {}
            }
        }
        out
    }
    pub fn text(&self) -> String {
        let mut s = format!("color={}\nfont={}\ntop={}\n", self.color, self.font, self.top as u8);
        for (k, v) in [("at", self.at), ("size", self.size)] {
            if let Some((a, b)) = v {
                s += &format!("{k}={a},{b}\n");
            }
        }
        s
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    pub dir: PathBuf,
    pub look: Look,
    pub text: String,
    /// По времени появления.
    pub photos: Vec<PathBuf>,
}

pub fn root() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("DarialUI").join("notes"))
}
fn stamp() -> u128 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis())
}
/// Имя, которого здесь ещё нет.
fn fresh(dir: &Path, name: impl Fn(u128) -> String) -> PathBuf {
    let mut n = stamp();
    loop {
        let p = dir.join(name(n));
        if !p.exists() {
            return p;
        }
        n += 1;
    }
}
/// Сначала рядом, потом на место: выключение посреди записи ничего не испортит.
fn write(p: &Path, b: &[u8]) -> std::io::Result<()> {
    let new = p.with_extension("new");
    std::fs::write(&new, b)?;
    std::fs::rename(&new, p)
}
pub fn picture(p: &Path) -> bool {
    let e = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    ["png", "jpg", "jpeg", "bmp", "webp"].contains(&e.as_str())
}

pub fn list(root: &Path) -> Vec<Note> {
    let mut dirs: Vec<_> = std::fs::read_dir(root).into_iter().flatten().flatten().map(|d| d.path()).filter(|d| d.join("look.txt").exists() || d.join("text.txt").exists()).collect();
    dirs.sort();
    dirs.into_iter().map(Note::read).collect()
}
impl Note {
    pub fn new(root: &Path, look: Look) -> std::io::Result<Note> {
        let dir = fresh(root, |n| n.to_string());
        std::fs::create_dir_all(&dir)?;
        let n = Note { dir, look, text: String::new(), photos: vec![] };
        n.save_look()?;
        Ok(n)
    }
    fn read(dir: PathBuf) -> Note {
        let get = |f: &str| std::fs::read(dir.join(f)).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
        let mut photos: Vec<_> = std::fs::read_dir(&dir).into_iter().flatten().flatten().map(|f| f.path()).filter(|p| picture(p)).collect();
        photos.sort();
        Note { look: Look::parse(&get("look.txt")), text: get("text.txt"), photos, dir }
    }
    pub fn empty(&self) -> bool {
        self.text.trim().is_empty() && self.photos.is_empty()
    }
    pub fn save_look(&self) -> std::io::Result<()> {
        write(&self.dir.join("look.txt"), self.look.text().as_bytes())
    }
    pub fn save_text(&self) -> std::io::Result<()> {
        write(&self.dir.join("text.txt"), self.text.as_bytes())
    }
    /// Положить фотографию рядом с текстом.
    pub fn add(&mut self, bytes: &[u8], kind: &str) -> std::io::Result<()> {
        // Имя — это и порядок: две вставки подряд не должны поменяться местами.
        let last = self.photos.last().and_then(|p| p.file_stem()?.to_str()?.strip_prefix("photo-")?.parse::<u128>().ok()).unwrap_or(0);
        let p = fresh(&self.dir, |n| format!("photo-{}.{kind}", n.max(last + 1)));
        write(&p, bytes)?;
        self.photos.push(p);
        Ok(())
    }
}

/// Где лежат фотографии и сколько места снизу они занимают. Высота с отступом сверху.
pub fn layout(w: f32, h: f32, k: f32, sizes: &[(u32, u32)]) -> (f32, Vec<[f32; 4]>) {
    let (pad, gap) = (12.0 * k, 6.0 * k);
    let full = (w - 2.0 * pad).max(1.0);
    match sizes {
        [] => (0.0, vec![]),
        [(iw, ih)] => {
            let ph = (full * *ih as f32 / (*iw).max(1) as f32).min(h * 0.5).max(24.0 * k);
            (ph + pad, vec![[pad, h - pad - ph, full, ph]])
        }
        _ => {
            let cols = if sizes.len() == 2 { 2 } else { 3 };
            let shown = sizes.len().min(cols * 2);
            let rows = shown.div_ceil(cols);
            let cw = (full - gap * (cols - 1) as f32) / cols as f32;
            let ch = cw.min((h * 0.5 - gap * (rows - 1) as f32) / rows as f32).max(24.0 * k);
            let all = rows as f32 * ch + (rows - 1) as f32 * gap;
            let top = h - pad - all;
            (all + pad, (0..shown).map(|n| [pad + (n % cols) as f32 * (cw + gap), top + (n / cols) as f32 * (ch + gap), cw, ch]).collect())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_note_survives_a_restart() {
        let root = std::env::temp_dir().join(format!("darial-notes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        assert!(list(&root).is_empty());
        let mut a = Note::new(&root, Look { at: Some((-40, 7)), size: Some((300, 280)), color: 3, font: 125, top: true }).unwrap();
        let b = Note::new(&root, Look::default()).unwrap();
        a.text = "Купить молоко\r\nи хлеб — 2 шт. 🙂".into();
        a.save_text().unwrap();
        a.add(b"one", "png").unwrap();
        a.add(b"two", "jpg").unwrap();
        assert_eq!(list(&root), [a.clone(), b.clone()]);
        assert!(b.empty() && !a.empty());
        assert_eq!(Look::parse("size=1,1\ncolor=x\nfont=9999\nмусор"), Look { font: 250, ..Look::default() });
        let _ = std::fs::remove_dir_all(&root);
    }
    #[test]
    fn photos_stay_inside() {
        for n in 0..9usize {
            for (w, h) in [(180.0, 140.0), (300.0, 280.0), (900.0, 700.0)] {
                let (space, all) = layout(w, h, 1.0, &vec![(4000, 3000); n]);
                assert_eq!(all.len(), n.min(if n == 2 { 2 } else { 6 }));
                assert!(all.iter().all(|r| r[0] >= 12.0 && r[0] + r[2] <= w - 11.9 && r[1] >= h - space - 0.1 && r[1] + r[3] <= h - 11.9), "{n} {w}");
                assert!(space <= h * 0.5 + 24.0);
            }
        }
    }
}
