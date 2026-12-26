//! Explorer's windows in the colours of the program: title bar, edge, corners, and Windows' own transparency.
//! Nothing gets inside Explorer; Windows offers all of this for any window.
use crate::util::{hwnd, id};
use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::{Mutex, MutexGuard};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Colours as 0xRRGGBB.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dress {
    pub dark: bool,
    pub title: u32,
    pub text: u32,
    pub edge: u32,
    /// How much of what is behind comes through, in percent.
    pub clear: u8,
}

static WISH: Mutex<Option<Dress>> = Mutex::new(None);
/// What each window wears now, and whether it was layered before us.
static WORN: Mutex<Option<HashMap<isize, (Dress, bool)>>> = Mutex::new(None);

fn worn() -> MutexGuard<'static, Option<HashMap<isize, (Dress, bool)>>> {
    WORN.lock().unwrap_or_else(|e| e.into_inner())
}

/// Dress every Explorer window, or with nothing to wear give them back as they were.
/// Asking Explorer can take a while, so this happens beside; the last wish counts, whichever is done first.
pub fn dress(d: Option<Dress>) {
    *WISH.lock().unwrap_or_else(|e| e.into_inner()) = d;
    crate::util::thread("folders", settle);
}

/// The program ends: give all of them back now.
pub fn undress() {
    *WISH.lock().unwrap_or_else(|e| e.into_inner()) = None;
    settle();
}

fn settle() {
    let mut worn = worn();
    let d = *WISH.lock().unwrap_or_else(|e| e.into_inner());
    let worn = worn.get_or_insert_default();
    let open = open();
    worn.retain(|h, _| open.contains(h));
    for h in open {
        let w = hwnd(h);
        match d {
            Some(d) if worn.get(&h).is_none_or(|x| x.0 != d) => unsafe {
                // One that hangs would hold us too. It gets its turn later.
                if IsHungAppWindow(w).as_bool() {
                    continue;
                }
                let layered = worn.get(&h).map_or_else(|| styles(w) & WS_EX_LAYERED.0 != 0, |x| x.1);
                colours(w, d.dark.then_some(1), bgr(d.title), bgr(d.text), bgr(d.edge));
                clear(w, d.clear, layered);
                worn.insert(h, (d, layered));
            },
            None => {
                if let Some((_, layered)) = worn.remove(&h) {
                    colours(w, None, DWMWA_COLOR_DEFAULT, DWMWA_COLOR_DEFAULT, DWMWA_COLOR_DEFAULT);
                    clear(w, 0, layered);
                }
            }
            _ => {}
        }
    }
}

/// The folder windows that are open, minimised ones too.
fn open() -> Vec<isize> {
    let mut all = Vec::new();
    let mut last = None;
    while let Ok(h) = unsafe { FindWindowExW(None, last, w!("CabinetWClass"), None) } {
        // The order may change meanwhile, which could go round for ever.
        if h.is_invalid() || all.contains(&id(h)) || all.len() > 200 {
            break;
        }
        all.push(id(h));
        last = Some(h);
    }
    all
}

fn styles(h: HWND) -> u32 {
    unsafe { GetWindowLongPtrW(h, GWL_EXSTYLE) as u32 }
}

fn clear(h: HWND, percent: u8, layered: bool) {
    let now = styles(h);
    unsafe {
        if percent > 0 {
            if now & WS_EX_LAYERED.0 == 0 {
                SetWindowLongPtrW(h, GWL_EXSTYLE, (now | WS_EX_LAYERED.0) as _);
            }
            let _ = SetLayeredWindowAttributes(h, COLORREF(0), alpha(percent), LWA_ALPHA);
        } else if now & WS_EX_LAYERED.0 != 0 {
            let _ = SetLayeredWindowAttributes(h, COLORREF(0), 255, LWA_ALPHA);
            if !layered {
                SetWindowLongPtrW(h, GWL_EXSTYLE, (now & !WS_EX_LAYERED.0) as _);
            }
        }
    }
}

/// Never so clear that the names cannot be read.
fn alpha(percent: u8) -> u8 {
    (255.0 * (1.0 - percent.min(40) as f32 / 100.0)).round() as u8
}

fn colours(h: HWND, dark: Option<i32>, title: u32, text: u32, edge: u32) {
    let set = |what: DWMWINDOWATTRIBUTE, v: u32| unsafe {
        // Older Windows knows none of these and says so; it then simply stays as it was.
        let _ = DwmSetWindowAttribute(h, what, &v as *const u32 as *const c_void, 4);
    };
    // Explorer sets this itself by the theme of Windows, so there is nothing to take back.
    if let Some(on) = dark {
        set(DWMWA_USE_IMMERSIVE_DARK_MODE, on as u32);
    }
    set(DWMWA_CAPTION_COLOR, title);
    set(DWMWA_TEXT_COLOR, text);
    set(DWMWA_BORDER_COLOR, edge);
    let round = if title == DWMWA_COLOR_DEFAULT { DWMWCP_DEFAULT } else { DWMWCP_ROUND };
    set(DWMWA_WINDOW_CORNER_PREFERENCE, round.0 as u32);
}

/// Windows wants blue first.
fn bgr(c: u32) -> u32 {
    (c & 0xff) << 16 | c & 0xff00 | c >> 16 & 0xff
}

#[cfg(test)]
mod tests {
    use super::*;
    fn wear(d: Option<Dress>) {
        *WISH.lock().unwrap() = d;
        settle();
    }
    #[test]
    fn colours_turn_round() {
        assert_eq!(bgr(0x112233), 0x332211);
    }
    #[test]
    fn names_stay_readable() {
        assert_eq!((alpha(0), alpha(10), alpha(100)), (255, 230, 153));
    }
    #[test]
    fn a_window_gets_its_dress_and_gives_it_back() {
        unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
            unsafe { DefWindowProcW(h, m, w, l) }
        }
        unsafe {
            let class = WNDCLASSW { lpfnWndProc: Some(proc), lpszClassName: w!("CabinetWClass"), ..Default::default() };
            RegisterClassW(&class);
            let h = CreateWindowExW(Default::default(), w!("CabinetWClass"), w!("t"), WS_OVERLAPPEDWINDOW, 0, 0, 300, 200, None, None, None, None).unwrap();
            let see = || {
                let mut a = 0u8;
                GetLayeredWindowAttributes(h, None, Some(&mut a), None).ok().map(|_| a)
            };
            let d = Dress { dark: true, title: 0x101014, text: 0xffffff, edge: 0x303040, clear: 10 };
            wear(Some(d));
            assert_eq!((styles(h) & WS_EX_LAYERED.0 != 0, see()), (true, Some(230)));
            wear(Some(Dress { clear: 0, ..d }));
            assert_eq!(styles(h) & WS_EX_LAYERED.0, 0);
            wear(Some(d));
            wear(None);
            assert_eq!(styles(h) & WS_EX_LAYERED.0, 0);
            assert!(worn().as_ref().unwrap().is_empty());
            let _ = DestroyWindow(h);
        }
    }
}
