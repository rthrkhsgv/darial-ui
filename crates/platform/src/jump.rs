//! What an app offers behind a right click on its icon: the documents used with it, and what it can do at once.
use crate::util::take;
use smooth_core::jump::{self, Kind};
use std::path::{Path, PathBuf};
use windows::core::*;
use windows::Win32::Foundation::MAX_PATH;
use windows::Win32::Storage::EnhancedStorage::PKEY_Title;
use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
use windows::Win32::System::Com::*;
use windows::Win32::System::Environment::ExpandEnvironmentStringsW;
use windows::Win32::UI::Shell::Common::IObjectArray;
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
use windows::Win32::UI::Shell::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Task {
    pub name: String,
    pub exe: String,
    pub args: String,
    pub dir: String,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct List {
    /// Name and path, newest first.
    pub recent: Vec<(String, String)>,
    /// Lists with names of the app's own.
    pub groups: Vec<(String, Vec<Task>)>,
    pub tasks: Vec<Task>,
}

/// `id` is the name Windows knows the app by. The documents are left out if they are not wanted.
pub fn list(id: &str, documents: bool) -> List {
    let mut out = List::default();
    let file = std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join(r"Microsoft\Windows\Recent\CustomDestinations").join(jump::file(id)));
    // Some megabytes would not be a list any more.
    let file = file.filter(|f| f.metadata().is_ok_and(|m| m.len() < 8 << 20)).and_then(|f| std::fs::read(f).ok()).unwrap_or_default();
    let mut known = false;
    for g in jump::groups(&file) {
        let tasks = || g.links.iter().take(12).filter_map(|l| task(l)).collect::<Vec<_>>();
        match g.kind {
            Kind::Known => known = true,
            Kind::Tasks => out.tasks = tasks(),
            // They tell as much about what was open as documents do.
            Kind::Named(name) if documents => out.groups.push((indirect(&name), tasks())),
            Kind::Named(_) => {}
        }
    }
    out.groups.retain(|g| !g.1.is_empty());
    if documents && (known || out.groups.is_empty()) {
        out.recent = recent(id, 8).unwrap_or_default();
    }
    out
}

fn recent(id: &str, max: u32) -> Result<Vec<(String, String)>> {
    unsafe {
        let lists: IApplicationDocumentLists = CoCreateInstance(&ApplicationDocumentLists, None, CLSCTX_INPROC_SERVER)?;
        lists.SetAppID(&HSTRING::from(id))?;
        let all: IObjectArray = lists.GetList(ADLT_RECENT, max)?;
        let mut out = vec![];
        for n in 0..all.GetCount()? {
            let path = match all.GetAt::<IShellItem>(n) {
                Ok(i) => i.GetDisplayName(SIGDN_FILESYSPATH).map(take).unwrap_or_default(),
                Err(_) => all.GetAt::<IShellLinkW>(n).map(|l| path_of(&l)).unwrap_or_default(),
            };
            // Do not wake a sleeping network share just to list it.
            let p = Path::new(&path);
            if path.is_empty() || path.starts_with("\\\\") || !p.exists() {
                continue;
            }
            let name = p.file_name().map_or(path.clone(), |n| n.to_string_lossy().into_owned());
            out.push((name, path));
        }
        Ok(out)
    }
}

fn path_of(l: &IShellLinkW) -> String {
    let mut b = [0u16; 1024];
    match unsafe { l.GetPath(&mut b, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32) } {
        Ok(()) => expand(&text(&b)),
        Err(_) => String::new(),
    }
}
fn text(b: &[u16]) -> String {
    String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(b.len())])
}
fn expand(s: &str) -> String {
    if !s.contains('%') {
        return s.into();
    }
    let mut b = [0u16; 2048];
    let n = unsafe { ExpandEnvironmentStringsW(&HSTRING::from(s), Some(&mut b)) } as usize;
    if n == 0 || n > b.len() {
        s.into()
    } else {
        text(&b)
    }
}
/// `@shell32.dll,-123` stands for a text in the language of Windows.
fn indirect(s: &str) -> String {
    if !s.starts_with('@') {
        return s.into();
    }
    let mut b = [0u16; 512];
    match unsafe { SHLoadIndirectString(&HSTRING::from(s), &mut b, None) } {
        Ok(()) => text(&b),
        Err(_) => String::new(),
    }
}
fn task(link: &[u8]) -> Option<Task> {
    unsafe {
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        l.cast::<IPersistStream>().ok()?.Load(&SHCreateMemStream(Some(link))?).ok()?;
        let exe = path_of(&l);
        let (mut args, mut dir, mut about) = ([0u16; 4096], [0u16; MAX_PATH as usize * 2], [0u16; 1024]);
        let _ = l.GetArguments(&mut args);
        let _ = l.GetWorkingDirectory(&mut dir);
        let title = l.cast::<IPropertyStore>().and_then(|p| p.GetValue(&PKEY_Title)).and_then(|v| PropVariantToStringAlloc(&v)).map(take).unwrap_or_default();
        let mut name = indirect(&title);
        if name.trim().is_empty() && l.GetDescription(&mut about).is_ok() {
            name = indirect(&text(&about));
        }
        if name.trim().is_empty() {
            name = Path::new(&exe).file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        }
        // Lines between them are shortcuts to nowhere.
        (!exe.is_empty() && !name.trim().is_empty()).then(|| Task { name: name.trim().into(), exe, args: text(&args), dir: expand(&text(&dir)) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_shortcut_of_windows_is_a_task() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let exe = format!("{}\\System32\\cmd.exe", std::env::var("SystemRoot").unwrap());
        let at = std::env::temp_dir().join(format!("darial-jump-{}.lnk", std::process::id()));
        crate::apps::write_link(&at, &exe, "/k echo \u{43F}\u{440}", "Say it").unwrap();
        let link = std::fs::read(&at).unwrap();
        let _ = std::fs::remove_file(&at);
        // As in the file of an app: one group of tasks with this one in it.
        let mut file: Vec<u8> = [2u32, 1, 0, 2, 1].iter().flat_map(|n| n.to_le_bytes()).collect();
        file.extend(&link[4..20]);
        file.extend(&link);
        file.extend(0xBABF_FBABu32.to_le_bytes());
        let g = jump::groups(&file);
        assert_eq!((g.len(), g[0].links.len(), g[0].links[0].len()), (1, 1, link.len()));
        let t = task(g[0].links[0]).unwrap();
        assert_eq!((t.name.as_str(), t.exe.to_lowercase(), t.args.as_str()), ("Say it", exe.to_lowercase(), "/k echo \u{43F}\u{440}"));
    }
    #[test]
    fn an_unknown_app_offers_nothing() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        assert_eq!(list("Nobody.Has.This.App", true), List::default());
        assert!(task(b"no shortcut").is_none());
        assert_eq!((indirect("Plain"), expand("no variables")), ("Plain".into(), "no variables".into()));
    }
}
