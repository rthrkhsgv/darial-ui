//! Black cursors. Each set is one file inside the program; Windows wants a file for every role, so they are written out
//! when a set is chosen. What was there before is remembered and can come back.
use serde_json::{json, Map, Value};
use smooth_platform::image::Pixels;
use smooth_platform::util::{self, data_dir};
use std::path::{Path, PathBuf};
use windows::Win32::System::Registry::HKEY_CURRENT_USER;
use windows::Win32::UI::WindowsAndMessaging::{SystemParametersInfoW, SPIF_SENDCHANGE, SPI_SETCURSORS};

/// Name in the settings, name to show, the file.
pub const SETS: [(&str, &str, &[u8]); 5] = [
    ("classic", "Classic", include_bytes!("../cursors/classic.pack")),
    ("gorge", "Gorge", include_bytes!("../cursors/gorge.pack")),
    ("facets", "Facets", include_bytes!("../cursors/facets.pack")),
    ("drop", "Drop", include_bytes!("../cursors/drop.pack")),
    ("bibata", "Bibata Modern Classic", include_bytes!("../cursors/bibata.pack")),
];
/// The order is that of `art/cursors/build.py`, the names are those Windows has for them.
const ROLES: [&str; 17] = ["Arrow", "Help", "AppStarting", "Wait", "Crosshair", "IBeam", "NWPen", "No", "SizeNS", "SizeWE", "SizeNWSE", "SizeNESW", "SizeAll", "UpArrow", "Hand", "Pin", "Person"];
const KEY: &str = r"Control Panel\Cursors";
const SCHEME: &str = "Scheme Source";
/// How long a moving cursor takes for one round, in sixtieths of a second.
const ROUND: u32 = 120;

/// One picture as a PNG, and its side.
type Picture<'a> = (u16, &'a [u8]);
struct Role<'a> {
    /// Of the side, from 0 to 65535.
    hot: (u16, u16),
    frames: Vec<Vec<Picture<'a>>>,
}

fn unpack(b: &[u8]) -> Option<Vec<Role<'_>>> {
    let mut at = 0;
    let mut take = |n: usize| {
        let s = b.get(at..at + n)?;
        at += n;
        Some(s)
    };
    let u16_ = |b: &[u8]| u16::from_le_bytes([b[0], b[1]]);
    (take(4)? == b"DCUR").then_some(())?;
    let n = u16_(take(2)?);
    let mut out = vec![];
    for _ in 0..n {
        let h = take(8)?;
        let (frames, sizes, hot) = (u16_(h), u16_(&h[2..]), (u16_(&h[4..]), u16_(&h[6..])));
        let mut all = vec![];
        for _ in 0..frames {
            let mut one = vec![];
            for _ in 0..sizes {
                let h = take(6)?;
                let long = u32::from_le_bytes([h[2], h[3], h[4], h[5]]) as usize;
                one.push((u16_(h), take(long)?));
            }
            all.push(one);
        }
        out.push(Role { hot, frames: all });
    }
    Some(out)
}

/// A `.cur` file: the sizes one after the other as plain bitmaps, which every program can read.
fn cur(frame: &[Picture], hot: (u16, u16)) -> Option<Vec<u8>> {
    let mut dir = vec![0, 0, 2, 0, frame.len() as u8, 0];
    let mut data: Vec<u8> = vec![];
    let start = 6 + 16 * frame.len();
    for (side, png) in frame {
        let p = image::load_from_memory(png).ok()?.to_rgba8();
        let n = *side as u32;
        if p.dimensions() != (n, n) {
            return None;
        }
        let at = |h: u16| (h as u32 * n / 65535).min(n - 1) as u16;
        // One bit for each point, and whole groups of four bytes for each line.
        let line = n.div_ceil(32) * 4;
        let size = 40 + n * n * 4 + line * n;
        dir.extend([n as u8, n as u8, 0, 0]);
        dir.extend(at(hot.0).to_le_bytes());
        dir.extend(at(hot.1).to_le_bytes());
        dir.extend(size.to_le_bytes());
        dir.extend(((start + data.len()) as u32).to_le_bytes());
        for v in [40, n, n * 2, 1 | 32 << 16, 0, n * n * 4 + line * n, 0, 0, 0, 0] {
            data.extend(v.to_le_bytes());
        }
        // From the bottom up, blue first.
        for y in (0..n).rev() {
            for x in 0..n {
                let [r, g, b, a] = p.get_pixel(x, y).0;
                data.extend([b, g, r, a]);
            }
        }
        for y in (0..n).rev() {
            let from = data.len();
            data.resize(from + line as usize, 0);
            for x in (0..n).filter(|x| p.get_pixel(*x, y).0[3] == 0) {
                data[from + (x / 8) as usize] |= 0x80 >> (x % 8);
            }
        }
    }
    dir.extend(data);
    Some(dir)
}
/// An `.ani` file: whole cursors in a row.
fn ani(role: &Role) -> Option<Vec<u8>> {
    let chunk = |name: &[u8; 4], d: &[u8]| {
        let mut v = name.to_vec();
        v.extend((d.len() as u32).to_le_bytes());
        v.extend(d);
        v.resize(v.len().next_multiple_of(2), 0);
        v
    };
    let n = role.frames.len() as u32;
    let head: Vec<u8> = [36, n, n, 0, 0, 0, 0, (ROUND / n).max(1), 1].into_iter().flat_map(u32::to_le_bytes).collect();
    let mut frames = b"fram".to_vec();
    for f in &role.frames {
        frames.extend(chunk(b"icon", &cur(f, role.hot)?));
    }
    let mut all = b"ACON".to_vec();
    all.extend(chunk(b"anih", &head));
    all.extend(chunk(b"LIST", &frames));
    Some(chunk(b"RIFF", &all))
}

/// Write a set to `dir`; the answer has the file of each role.
fn write(set: &str, dir: &Path) -> std::io::Result<Vec<(&'static str, PathBuf)>> {
    let bad = || std::io::Error::other("unreadable cursors");
    let bytes = SETS.iter().find(|s| s.0 == set).ok_or_else(bad)?.2;
    std::fs::create_dir_all(dir)?;
    let mut out = vec![];
    for (role, name) in unpack(bytes).ok_or_else(bad)?.iter().zip(ROLES) {
        let (b, end) = if role.frames.len() > 1 { (ani(role), "ani") } else { (role.frames.first().and_then(|f| cur(f, role.hot)), "cur") };
        let f = dir.join(format!("{name}.{end}"));
        std::fs::write(&f, b.ok_or_else(bad)?)?;
        out.push((name, f));
    }
    Ok(out)
}

fn before() -> PathBuf {
    data_dir().join("cursors").join("before.json")
}
/// Whether there is something to go back to.
pub fn can_go_back() -> bool {
    before().exists()
}
fn tell_windows() {
    unsafe {
        let _ = SystemParametersInfoW(SPI_SETCURSORS, 0, None, SPIF_SENDCHANGE);
    }
}
/// Use a set, or with an empty name those from before.
pub fn apply(set: &str) -> Result<(), String> {
    if set.is_empty() {
        go_back();
        return Ok(());
    }
    let wrong = |e: std::io::Error| e.to_string();
    let files = write(set, &data_dir().join("cursors").join(set)).map_err(wrong)?;
    if !can_go_back() {
        let mut m = Map::new();
        for r in ROLES.iter().chain(&[""]) {
            m.insert(r.to_string(), util::reg_text(HKEY_CURRENT_USER, KEY, r).map_or(Value::Null, Value::from));
        }
        m.insert(SCHEME.into(), util::reg_u32(HKEY_CURRENT_USER, KEY, SCHEME).map_or(Value::Null, Value::from));
        std::fs::write(before(), json!(m).to_string()).map_err(wrong)?;
    }
    for (role, f) in files {
        util::reg_set_text(HKEY_CURRENT_USER, KEY, role, &f.to_string_lossy()).map_err(|e| e.message())?;
    }
    let _ = util::reg_set_text(HKEY_CURRENT_USER, KEY, "", "Darial UI");
    if let Some(s) = SETS.iter().find(|s| s.0 == set) {
        let _ = std::fs::write(stamp(set), mark(s.2));
    }
    let _ = util::reg_set_u32(HKEY_CURRENT_USER, KEY, SCHEME, 1);
    tell_windows();
    Ok(())
}
/// A new version may draw a set anew: then the files of the one in use are written again. Not if Windows was given others since.
pub fn refresh(set: &str) {
    let ours = util::reg_text(HKEY_CURRENT_USER, KEY, "Arrow").is_some_and(|f| Path::new(&f).starts_with(data_dir().join("cursors").join(set)));
    let same = |s: &&(&str, &str, &[u8])| std::fs::read_to_string(stamp(set)).is_ok_and(|t| t == mark(s.2));
    if ours && SETS.iter().find(|s| s.0 == set).is_some_and(|s| !same(&s)) {
        let _ = apply(set);
    }
}
fn stamp(set: &str) -> PathBuf {
    data_dir().join("cursors").join(set).join("drawn.txt")
}
/// What the files were made from.
fn mark(pack: &[u8]) -> String {
    let sum = pack.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ *b as u64).wrapping_mul(0x100_0000_01b3));
    format!("{sum:x} {ROUND}")
}
/// The cursors from before the first change.
pub fn go_back() {
    let Some(m) = std::fs::read_to_string(before()).ok().and_then(|t| serde_json::from_str::<Map<String, Value>>(&t).ok()) else { return };
    for (k, v) in &m {
        match v {
            Value::String(s) => drop(util::reg_set_text(HKEY_CURRENT_USER, KEY, k, s)),
            Value::Number(n) => drop(util::reg_set_u32(HKEY_CURRENT_USER, KEY, k, n.as_u64().unwrap_or(0) as u32)),
            _ => util::reg_delete(HKEY_CURRENT_USER, KEY, k),
        }
    }
    let _ = std::fs::remove_file(before());
    tell_windows();
}

/// A few roles of a set side by side, for the settings.
pub fn preview(set: &str) -> Option<Pixels> {
    const SIDE: u32 = 48;
    let roles = unpack(SETS.iter().find(|s| s.0 == set)?.2)?;
    let show = ["Arrow", "Hand", "Wait", "IBeam"];
    let mut p = Pixels { w: SIDE * show.len() as u32, h: SIDE, bgra: vec![0; (SIDE * SIDE * 4) as usize * show.len()] };
    for (n, name) in show.iter().enumerate() {
        let role = &roles[ROLES.iter().position(|r| r == name)?];
        let png = role.frames.first()?.iter().find(|f| f.0 as u32 == SIDE)?.1;
        for (x, y, c) in image::load_from_memory(png).ok()?.to_rgba8().enumerate_pixels() {
            let [r, g, b, a] = c.0;
            let i = ((y * p.w + x + n as u32 * SIDE) * 4) as usize;
            let m = |v: u8| (v as u32 * a as u32 / 255) as u8;
            p.bgra[i..i + 4].copy_from_slice(&[m(b), m(g), m(r), a]);
        }
    }
    Some(p)
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::core::HSTRING;
    use windows::Win32::UI::WindowsAndMessaging::{DestroyCursor, GetIconInfo, LoadCursorFromFileW, HICON, ICONINFO};
    #[test]
    fn every_set_is_whole() {
        for (set, _, b) in SETS {
            let all = unpack(b).unwrap();
            assert_eq!(all.len(), ROLES.len(), "{set}");
            assert!(all[2].frames.len() > 4 && all[3].frames.len() > 4 && all[0].frames.len() == 1);
            assert!(preview(set).unwrap().bgra.iter().any(|v| *v > 0));
        }
        assert!(unpack(b"DCUR").is_none() && unpack(&SETS[0].2[..5000]).is_none());
    }
    #[test]
    fn a_round_takes_two_seconds() {
        for (set, _, b) in SETS {
            for r in unpack(b).unwrap().iter().filter(|r| r.frames.len() > 1) {
                let a = ani(r).unwrap();
                // The head begins after `RIFF`, `ACON` and its own name and length.
                let n = |i: usize| u32::from_le_bytes(a[20 + i * 4..24 + i * 4].try_into().unwrap());
                assert_eq!((n(0), n(1) as usize), (36, r.frames.len()), "{set}");
                assert!((100..=130).contains(&(n(1) * n(7))), "{set}: {}", n(1) * n(7));
            }
        }
    }
    #[test]
    fn windows_can_read_them() {
        let dir = std::env::temp_dir().join(format!("darial-cursors-{}", std::process::id()));
        for (set, _, _) in SETS {
            for (role, f) in write(set, &dir).unwrap() {
                unsafe {
                    let c = LoadCursorFromFileW(&HSTRING::from(f.as_path())).unwrap_or_else(|e| panic!("{set} {role}: {e}"));
                    let mut i = ICONINFO::default();
                    GetIconInfo(HICON(c.0), &mut i).unwrap();
                    assert!(!i.fIcon.as_bool());
                    if role == "Arrow" {
                        assert!(i.xHotspot < 12 && i.yHotspot < 8, "{set}: {} {}", i.xHotspot, i.yHotspot);
                    }
                    let _ = DestroyCursor(c);
                }
            }
        }
        let _ = std::fs::remove_dir_all(dir);
    }
}
