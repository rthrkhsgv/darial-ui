//! The keyboard layout of the program in front.
use windows::Win32::Foundation::*;
use windows::Win32::Globalization::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// The window that has the keyboard. In programs from the store it belongs to another thread than the one in front.
fn focused() -> HWND {
    unsafe {
        let mut g = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
        match GetGUIThreadInfo(0, &mut g) {
            Ok(()) if !g.hwndFocus.is_invalid() => g.hwndFocus,
            _ => GetForegroundWindow(),
        }
    }
}

/// `RU`, `EN`, … `None` when there is only one layout, so nothing to tell apart.
pub fn current() -> Option<String> {
    unsafe {
        if GetKeyboardLayoutList(None) < 2 {
            return None;
        }
        let h = GetKeyboardLayout(GetWindowThreadProcessId(focused(), None));
        let language = h.0 as usize as u32 & 0xffff;
        if language == 0 {
            return None;
        }
        let mut name = [0u16; 85];
        LCIDToLocaleName(language, Some(&mut name), 0);
        let name = crate::util::text(&name);
        let short = name.split('-').next().unwrap_or("").to_uppercase();
        (!short.is_empty()).then_some(short)
    }
}

/// Ask the program in front to take the next layout, as Win+Space does.
pub fn next() {
    unsafe {
        let _ = PostMessageW(Some(focused()), WM_INPUTLANGCHANGEREQUEST, WPARAM(INPUTLANGCHANGE_FORWARD as usize), LPARAM(0));
    }
}
