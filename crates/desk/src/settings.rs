//! Что запоминается между запусками: простой текстовый файл и ключ автозапуска.
use crate::draw::Face;
use std::path::PathBuf;
use windows::core::*;
use windows::Win32::System::Registry::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub face: Face,
    pub seconds: bool,
    /// Проценты: 80, 100, 130 или 160.
    pub size: u32,
    pub locked: bool,
    /// Левый верхний угол в пикселях; `None` до первого запуска.
    pub at: Option<(i32, i32)>,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            face: Face::Digits,
            seconds: false,
            size: 100,
            locked: false,
            at: None,
        }
    }
}

fn file() -> Option<PathBuf> {
    Some(
        PathBuf::from(std::env::var_os("LOCALAPPDATA")?)
            .join("DarialUI")
            .join("clock.txt"),
    )
}
/// Там, где настройки лежали под прежним именем.
fn before() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Smooth Clock").join("settings.txt"))
}

pub fn known() -> bool {
    [file(), before()].into_iter().flatten().any(|f| f.exists())
}

impl Settings {
    pub fn parse(s: &str) -> Settings {
        let mut out = Settings::default();
        let (mut x, mut y) = (None, None);
        for (k, v) in s.lines().filter_map(|l| l.split_once('=')) {
            let v = v.trim();
            match k.trim() {
                "face" => {
                    out.face = if v == "hands" {
                        Face::Hands
                    } else {
                        Face::Digits
                    }
                }
                "seconds" => out.seconds = v == "1",
                "locked" => out.locked = v == "1",
                "size" => out.size = v.parse().unwrap_or(100).clamp(50, 300),
                "x" => x = v.parse().ok(),
                "y" => y = v.parse().ok(),
                _ => {}
            }
        }
        out.at = x.zip(y);
        out
    }
    pub fn text(&self) -> String {
        let face = if self.face == Face::Hands {
            "hands"
        } else {
            "digits"
        };
        let mut s = format!(
            "face={face}\nseconds={}\nlocked={}\nsize={}\n",
            self.seconds as u8, self.locked as u8, self.size
        );
        if let Some((x, y)) = self.at {
            s += &format!("x={x}\ny={y}\n");
        }
        s
    }
    pub fn load() -> Settings {
        [file(), before()]
            .into_iter()
            .flatten()
            .find_map(|f| std::fs::read_to_string(f).ok())
            .map(|s| Settings::parse(&s))
            .unwrap_or_default()
    }
    pub fn save(&self) {
        if let Some(f) = file() {
            let _ = f.parent().map(std::fs::create_dir_all);
            let _ = std::fs::write(f, self.text());
        }
    }
}

const RUN: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const NAME: PCWSTR = w!("Smooth Clock");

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
    fn settings_survive_a_restart() {
        let s = Settings {
            face: Face::Hands,
            seconds: true,
            size: 130,
            locked: true,
            at: Some((-1200, 40)),
        };
        assert_eq!(Settings::parse(&s.text()), s);
        assert_eq!(Settings::parse(""), Settings::default());
        assert_eq!(Settings::parse("size=abc\nx=5\nмусор"), Settings::default());
    }
}
