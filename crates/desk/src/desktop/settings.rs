//! Что запоминается между запусками.
use crate::grid::Place;
use std::collections::BTreeMap;
use std::path::PathBuf;
use windows::core::*;
use windows::Win32::System::Registry::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// Проценты.
    pub size: u32,
    /// Имена видны всегда, а не только под указателем.
    pub names: bool,
    /// Насколько затемнено стекло, в процентах. `None` — столько, сколько идёт к выбранному стеклу.
    pub veil: Option<u32>,
    /// Без этого значки лежат прямо на обоях.
    pub backed: bool,
    pub places: BTreeMap<String, Place>,
}
impl Default for Settings {
    fn default() -> Self {
        Settings { size: 100, names: true, veil: None, backed: true, places: BTreeMap::new() }
    }
}
fn file() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("DarialUI").join("tiles.txt"))
}
/// Там, где настройки лежали под прежним именем.
fn before() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Smooth Desktop").join("settings.txt"))
}
impl Settings {
    pub fn parse(s: &str) -> Settings {
        let mut out = Settings::default();
        for (k, v) in s.lines().filter_map(|l| l.split_once('=')) {
            match k {
                "size" => out.size = v.parse().unwrap_or(100).clamp(60, 200),
                "names" => out.names = v != "0",
                "veil" => out.veil = v.parse().ok().map(|v: u32| v.min(95)),
                "backed" => out.backed = v != "0",
                // экран,столбец,строка|чьё место
                "at" => {
                    let Some((p, key)) = v.split_once('|') else { continue };
                    let n: Vec<i32> = p.split(',').filter_map(|n| n.parse().ok()).collect();
                    if let [screen, col, row] = n[..] {
                        if screen >= 0 && !key.is_empty() {
                            out.places.insert(key.into(), Place { screen: screen as usize, col, row });
                        }
                    }
                }
                _ => {}
            }
        }
        out
    }
    pub fn text(&self) -> String {
        let mut s = format!("size={}\nnames={}\n", self.size, self.names as u8);
        if let Some(v) = self.veil {
            s += &format!("veil={v}\n");
        }
        if !self.backed {
            s += "backed=0\n";
        }
        for (k, p) in &self.places {
            s += &format!("at={},{},{}|{k}\n", p.screen, p.col, p.row);
        }
        s
    }
    /// `None`, если программа здесь ещё не бывала.
    pub fn load() -> Option<Settings> {
        [file(), before()].into_iter().flatten().find_map(|f| std::fs::read_to_string(f).ok()).map(|s| Settings::parse(&s))
    }
    pub fn save(&self) {
        let Some(f) = file() else { return };
        let _ = f.parent().map(std::fs::create_dir_all);
        // Сначала рядом, потом на место: выключение посреди записи ничего не испортит.
        let new = f.with_extension("new");
        if std::fs::write(&new, self.text()).is_ok() {
            let _ = std::fs::rename(&new, &f);
        }
    }
}

const RUN: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const NAME: PCWSTR = w!("Smooth Desktop");
/// Отдельная программа запускалась сама; теперь её запускает панель.
pub fn forget_autostart() {
    unsafe {
        let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, NAME);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn places_survive_a_restart() {
        let mut s = Settings { size: 125, names: false, veil: Some(20), backed: false, ..Default::default() };
        s.places.insert(r"C:\Users\a\Desktop\Счёт = 5 | копия.lnk".into(), Place { screen: 1, col: 4, row: 2 });
        s.places.insert("::{645FF040-5081-101B-9F08-00AA002F954E}".into(), Place { screen: 0, col: 0, row: 0 });
        assert_eq!(Settings::parse(&s.text()), s);
        assert_eq!(Settings::parse("size=x\nat=1,2\nat=a,b,c|k\nat=-1,0,0|k\nмусор"), Settings::default());
    }
}
