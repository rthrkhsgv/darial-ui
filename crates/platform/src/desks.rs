//! Virtual desktops. Windows has no official way to list or change them, so the list comes from where
//! Explorer writes it down, and they are changed with the keys everybody can press.
use crate::util::{reg_bytes, reg_text};
use windows::Win32::System::Registry::HKEY_CURRENT_USER;

const PATH: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\VirtualDesktops";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Desks {
    /// The name the user gave it; empty for none.
    pub names: Vec<String>,
    pub current: usize,
}

pub fn list() -> Desks {
    let read = |n: &str| reg_bytes(HKEY_CURRENT_USER, PATH, n).unwrap_or_default();
    parse(&read("VirtualDesktopIDs"), &read("CurrentVirtualDesktop"), |id| reg_text(HKEY_CURRENT_USER, &format!("{PATH}\\Desktops\\{id}"), "Name").unwrap_or_default())
}
/// Before anyone has made a second one there may be no list at all.
fn parse(ids: &[u8], current: &[u8], name: impl Fn(&str) -> String) -> Desks {
    let all: Vec<&[u8]> = ids.chunks_exact(16).collect();
    if all.is_empty() {
        return Desks { names: vec![String::new()], current: 0 };
    }
    Desks { names: all.iter().map(|id| name(&guid(id))).collect(), current: all.iter().position(|id| *id == current).unwrap_or(0) }
}
fn guid(b: &[u8]) -> String {
    let hex = |r: &[u8]| r.iter().map(|x| format!("{x:02X}")).collect::<String>();
    let back = |r: &[u8]| hex(&r.iter().rev().copied().collect::<Vec<_>>());
    format!("{{{}-{}-{}-{}-{}}}", back(&b[..4]), back(&b[4..6]), back(&b[6..8]), hex(&b[8..10]), hex(&b[10..16]))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_what_explorer_writes() {
        let ids: Vec<u8> = (0..48).collect();
        let d = parse(&ids, &ids[16..32], |id| if id == "{03020100-0504-0706-0809-0A0B0C0D0E0F}" { "Работа".into() } else { String::new() });
        assert_eq!(d, Desks { names: vec!["Работа".into(), String::new(), String::new()], current: 1 });
        assert_eq!(parse(&[], &[], |_| String::new()).names.len(), 1);
        assert_eq!(parse(&ids[..20], &[1], |_| String::new()), Desks { names: vec![String::new()], current: 0 });
    }
}
