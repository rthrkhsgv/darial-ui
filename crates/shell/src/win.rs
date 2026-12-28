//! Windows and their messages. A window procedure only writes down what happened; the program
//! reads it later, so nothing is ever called back in the middle of something else.
use smooth_platform::util::{hwnd, id};
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Power::*;
use windows::Win32::System::RemoteDesktop::*;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::Ime::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Input::{GetCurrentInputMessageSource, IMDT_TOUCHPAD, INPUT_MESSAGE_SOURCE};
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Left,
    Right,
    Middle,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Ime {
    /// Text being composed inline, with the caret offset in characters.
    Preedit(String, usize),
    /// Final composed text to insert into the active field.
    Commit(String),
    /// The input method finished or cancelled composition.
    End,
}

/// What happened, in the order it happened. The first number is the window, points are desktop pixels.
#[derive(Clone, Debug, PartialEq)]
pub enum Ev {
    Move(isize, i32, i32),
    Leave(isize),
    Press(isize, Button, i32, i32),
    Release(isize, Button, i32, i32),
    /// The mouse was taken away in the middle of a drag.
    Lost,
    Wheel(isize, Wheel, i32, i32),
    Key(u16),
    Char(char),
    Ime(Ime),
    Active(isize, bool),
    /// The shell hook: code and window.
    Shell(u32, isize),
    Clipboard,
    InputLanguage,
    Settings(u32),
    Display,
    /// Woke up from sleep.
    Resumed,
    /// The screen went on or off, or the session was locked or unlocked.
    Visible(bool),
    Power,
    /// The brightness of the built-in screen changed, maybe by its own keys.
    Bright,
    Explorer,
    /// Explorer reported that appbar positions changed (`ABN_POSCHANGED`).
    Strip,
    /// The session ends; keep what must be kept.
    Ending,
    /// Another instance was started with this request.
    Call(Call),
    /// External drag position and whether the stash can keep it. `None` when it leaves.
    Drag(isize, Option<(i32, i32, bool)>),
    Drop(isize, Vec<String>, Option<String>),
    /// A screen reader or another tool wants something from the place with this number.
    Ask(isize, usize, crate::uia::Ask),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Call {
    Show = 1,
    Quit = 2,
    /// Show or put away the planet on the desktop.
    World = 3,
    /// The planet asks for the weather of the town.
    Weather = 4,
    /// Whether the planet turns by itself: the other way from now on.
    Turn = 5,
}

/// Keep the source of a scroll even when a burst of small deltas adds up to a whole notch.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wheel {
    pub delta: i32,
    pub precise: bool,
}

impl Wheel {
    fn new(delta: i32, touchpad: bool) -> Self {
        // Windows can also label a precision touchpad as a mouse.
        Self { delta, precise: touchpad || delta % WHEEL_DELTA as i32 != 0 }
    }

    pub fn distance(self, lines: u32, viewport: f32) -> f32 {
        // Logical units per line. Windows asks for u32::MAX for "one screen at a time".
        let notch = (lines as f32 * 24.0).min(viewport);
        -(self.delta as f32) * notch / WHEEL_DELTA as f32
    }
}

pub fn wheel_lines() -> u32 {
    if let Some(n) = WHEEL_LINES.get() {
        return n;
    }
    let mut n = 3u32;
    unsafe {
        let _ = SystemParametersInfoW(SPI_GETWHEELSCROLLLINES, 0, Some(&mut n as *mut _ as _), Default::default());
    }
    WHEEL_LINES.set(Some(n));
    n
}

thread_local! {
    static QUEUE: RefCell<VecDeque<Ev>> = const { RefCell::new(VecDeque::new()) };
    static TEXT_CURSOR: Cell<bool> = const { Cell::new(false) };
    static HIGH: Cell<u16> = const { Cell::new(0) };
    static CALLED: Cell<bool> = const { Cell::new(false) };
    static WATCHED: Cell<isize> = const { Cell::new(0) };
    static WHEEL_LINES: Cell<Option<u32>> = const { Cell::new(None) };
    static IDS: Cell<[u32; 3]> = const { Cell::new([0; 3]) };
}

pub const WAKE: u32 = WM_APP + 1;
/// Callback of the reserved strips.
pub const STRIP: u32 = WM_APP + 2;

fn enqueue(q: &mut VecDeque<Ev>, e: Ev) {
    // One compositor update per queued burst. Keep reversals separate so that scrolling
    // back from a clamped edge responds immediately, even inside one message batch.
    if let (Ev::Wheel(h, turn, x, y), Some(Ev::Wheel(prev, last, px, py))) = (&e, q.back_mut()) {
        if (*h, *x, *y) == (*prev, *px, *py) && last.delta.signum() == turn.delta.signum() {
            last.delta = last.delta.saturating_add(turn.delta);
            last.precise |= turn.precise;
            return;
        }
    }
    if let (Ev::Move(a, ..), Some(Ev::Move(b, ..))) = (&e, q.back()) {
        if a == b {
            q.pop_back();
        }
    }
    q.push_back(e);
}

pub fn push(e: Ev) {
    QUEUE.with_borrow_mut(|q| enqueue(q, e));
    // Many messages are sent, not posted, and `GetMessageW` handles those without returning. A
    // posted one makes it return, so that the event is not left until something else happens.
    if !CALLED.replace(true) {
        unsafe {
            let _ = PostThreadMessageW(GetCurrentThreadId(), WM_NULL, WPARAM(0), LPARAM(0));
        }
    }
}
pub fn next() -> Option<Ev> {
    let e = QUEUE.with_borrow_mut(|q| q.pop_front());
    if e.is_none() {
        CALLED.set(false);
    }
    e
}
/// The pointer over text: a text cursor.
pub fn text_cursor(on: bool) {
    if TEXT_CURSOR.replace(on) != on {
        unsafe {
            if let Ok(c) = LoadCursorW(None, if on { IDC_IBEAM } else { IDC_ARROW }) {
                SetCursor(Some(c));
            }
        }
    }
}

fn call_message() -> u32 {
    unsafe { RegisterWindowMessageW(w!("SmoothShellCall")) }
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        let me = id(h);
        let (x, y) = ((l.0 & 0xffff) as i16 as i32, (l.0 >> 16 & 0xffff) as i16 as i32);
        let screen = |x: i32, y: i32| {
            let mut p = POINT { x, y };
            let _ = ClientToScreen(h, &mut p);
            (p.x, p.y)
        };
        let [shell, explorer, call] = IDS.get();
        match m {
            WM_MOUSEMOVE => {
                if WATCHED.replace(me) != me {
                    let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
                    let _ = TrackMouseEvent(&mut t);
                }
                let (sx, sy) = screen(x, y);
                push(Ev::Move(me, sx, sy));
            }
            // WM_MOUSELEAVE
            0x02A3 => {
                WATCHED.set(0);
                push(Ev::Leave(me));
            }
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                let (sx, sy) = screen(x, y);
                push(Ev::Press(me, Button::Left, sx, sy));
            }
            WM_RBUTTONDOWN => {
                let (sx, sy) = screen(x, y);
                push(Ev::Press(me, Button::Right, sx, sy));
            }
            WM_MBUTTONDOWN => {
                let (sx, sy) = screen(x, y);
                push(Ev::Press(me, Button::Middle, sx, sy));
            }
            WM_LBUTTONUP => {
                let (sx, sy) = screen(x, y);
                push(Ev::Release(me, Button::Left, sx, sy));
            }
            WM_RBUTTONUP => {
                let (sx, sy) = screen(x, y);
                push(Ev::Release(me, Button::Right, sx, sy));
            }
            WM_MBUTTONUP => {
                let (sx, sy) = screen(x, y);
                push(Ev::Release(me, Button::Middle, sx, sy));
            }
            WM_CAPTURECHANGED => push(Ev::Lost),
            WM_MOUSEWHEEL => {
                let mut source = INPUT_MESSAGE_SOURCE::default();
                let touchpad = GetCurrentInputMessageSource(&mut source).is_ok() && source.deviceType == IMDT_TOUCHPAD;
                push(Ev::Wheel(me, Wheel::new((w.0 >> 16) as i16 as i32, touchpad), x, y));
            }
            WM_SETCURSOR => {
                if let Ok(c) = LoadCursorW(None, if TEXT_CURSOR.get() { IDC_IBEAM } else { IDC_ARROW }) {
                    SetCursor(Some(c));
                }
                return LRESULT(1);
            }
            WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
            WM_KEYDOWN | WM_SYSKEYDOWN => {
                // Keys consumed by an input method arrive as VK_PROCESSKEY; do not fire shell shortcuts for them.
                if w.0 as u16 != VK_PROCESSKEY.0 {
                    push(Ev::Key(w.0 as u16));
                }
                // Alt+F4 must reach nobody, F10 must not open a menu.
                if m == WM_KEYDOWN {
                    return LRESULT(0);
                }
            }
            WM_SYSCOMMAND | WM_CLOSE => return LRESULT(0),
            WM_IME_SETCONTEXT => {
                // We draw the composition string inline; keep only the candidate list window.
                let flags = l.0 & !(ISC_SHOWUICOMPOSITIONWINDOW as isize);
                return DefWindowProcW(h, m, w, LPARAM(flags));
            }
            WM_IME_STARTCOMPOSITION => {}
            WM_IME_COMPOSITION => {
                let flags = l.0 as u32;
                let c = ImmGetContext(h);
                if !c.is_invalid() {
                    if flags & GCS_RESULTSTR.0 != 0 {
                        if let Some(s) = ime_string(c, GCS_RESULTSTR) {
                            push(Ev::Ime(Ime::Commit(s)));
                        }
                    }
                    if flags & GCS_COMPSTR.0 != 0 {
                        if let Some(s) = ime_string(c, GCS_COMPSTR) {
                            let cur = ime_cursor(c, &s);
                            push(Ev::Ime(Ime::Preedit(s, cur)));
                        }
                    } else if flags == 0 {
                        push(Ev::Ime(Ime::Preedit(String::new(), 0)));
                    }
                    let _ = ImmReleaseContext(h, c);
                }
            }
            WM_IME_ENDCOMPOSITION => push(Ev::Ime(Ime::End)),
            WM_INPUTLANGCHANGE => {
                push(Ev::InputLanguage);
                return DefWindowProcW(h, m, w, l);
            }
            WM_CHAR => {
                let u = w.0 as u16;
                if (0xD800..0xDC00).contains(&u) {
                    HIGH.set(u);
                } else {
                    let pair = [HIGH.take(), u];
                    let s = if (0xDC00..0xE000).contains(&u) { &pair[..] } else { &pair[1..] };
                    if let Some(Ok(c)) = char::decode_utf16(s.iter().copied()).next() {
                        push(Ev::Char(c));
                    }
                }
            }
            WM_ACTIVATE => {
                push(Ev::Active(me, w.0 & 0xffff != WA_INACTIVE as usize));
                // This is what gives the window the keyboard.
                return DefWindowProcW(h, m, w, l);
            }
            WM_CLIPBOARDUPDATE => push(Ev::Clipboard),
            WM_SETTINGCHANGE => {
                WHEEL_LINES.set(None);
                push(Ev::Settings(w.0 as u32));
            }
            WM_DISPLAYCHANGE | WM_DPICHANGED => push(Ev::Display),
            WM_POWERBROADCAST => match w.0 as u32 {
                PBT_APMRESUMEAUTOMATIC => push(Ev::Resumed),
                PBT_POWERSETTINGCHANGE => {
                    let s = &*(l.0 as *const POWERBROADCAST_SETTING);
                    if s.PowerSetting == windows::Win32::System::SystemServices::GUID_CONSOLE_DISPLAY_STATE {
                        push(Ev::Visible(s.Data[0] != 0));
                    } else if s.PowerSetting == BRIGHTNESS {
                        push(Ev::Bright);
                    }
                }
                _ => push(Ev::Power),
            },
            WM_WTSSESSION_CHANGE => match w.0 as u32 {
                WTS_SESSION_LOCK => push(Ev::Visible(false)),
                WTS_SESSION_UNLOCK => push(Ev::Visible(true)),
                _ => {}
            },
            WM_QUERYENDSESSION => {
                push(Ev::Ending);
                return LRESULT(1);
            }
            WM_ENDSESSION if w.0 != 0 => smooth_platform::taskbar::give_back(std::time::Duration::from_secs(2)),
            WM_GETOBJECT => {
                if let Some(r) = crate::uia::answer(h, w, l) {
                    return r;
                }
                return DefWindowProcW(h, m, w, l);
            }
            // ABN_POSCHANGED (1): Explorer recalculated the work area; check our strip.
            // ABN_FULLSCREENAPP (2) and friends: look at the windows again.
            STRIP if w.0 == 1 => push(Ev::Strip),
            STRIP => push(Ev::Shell(4, 0)),
            _ if m == shell && shell != 0 => push(Ev::Shell(w.0 as u32, l.0)),
            _ if m == explorer && explorer != 0 => push(Ev::Explorer),
            _ if m == call && call != 0 => push(Ev::Call([Call::Quit, Call::World, Call::Weather, Call::Turn].into_iter().find(|c| *c as usize == w.0).unwrap_or(Call::Show))),
            _ => return DefWindowProcW(h, m, w, l),
        }
        LRESULT(0)
    }
}

pub const CLASS: PCWSTR = w!("SmoothShell");
const HOST: PCWSTR = w!("SmoothShellHost");

pub fn register() -> Result<()> {
    unsafe {
        let hi = GetModuleHandleW(None)?;
        IDS.set([RegisterWindowMessageW(w!("SHELLHOOK")), RegisterWindowMessageW(w!("TaskbarCreated")), call_message()]);
        for name in [CLASS, HOST] {
            let wc = WNDCLASSW { style: CS_DBLCLKS, lpfnWndProc: Some(proc), hInstance: hi.into(), lpszClassName: name, hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default() };
            if RegisterClassW(&wc) == 0 {
                return Err(Error::from_thread());
            }
        }
        Ok(())
    }
}

/// A dark line over the one that some maximised windows leave at the bottom of the screen. Clicks go through it.
pub struct Seam(isize, Cell<(i32, i32, i32, i32)>);
impl Seam {
    pub fn new() -> Result<Seam> {
        unsafe {
            let hi = GetModuleHandleW(None)?;
            const NAME: PCWSTR = w!("DarialSeam");
            unsafe extern "system" fn plain(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
                unsafe { DefWindowProcW(h, m, w, l) }
            }
            // The second time it is there already.
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(plain), hInstance: hi.into(), lpszClassName: NAME, hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0), ..Default::default() });
            let ex = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_LAYERED;
            let h = CreateWindowExW(ex, NAME, None, WS_POPUP, 0, 0, 0, 0, None, None, Some(hi.into()), None)?;
            SetLayeredWindowAttributes(h, COLORREF(0), 255, LWA_ALPHA)?;
            Ok(Seam(id(h), Cell::default()))
        }
    }
    pub fn put(&self, at: (i32, i32, i32, i32)) {
        if self.1.replace(at) != at {
            let _ = unsafe { SetWindowPos(hwnd(self.0), Some(HWND_TOPMOST), at.0, at.1, at.2, at.3, SWP_NOACTIVATE | SWP_SHOWWINDOW) };
        }
    }
}
impl Drop for Seam {
    fn drop(&mut self) {
        destroy(self.0);
    }
}

/// Instances with different data are different programs.
fn home() -> HSTRING {
    smooth_platform::util::data_dir().as_os_str().into()
}
/// `GUID_DEVICE_POWER_POLICY_VIDEO_BRIGHTNESS`
const BRIGHTNESS: windows::core::GUID = windows::core::GUID::from_u128(0xaded5e82_b909_4619_9949_f5d71dac0bcb);

/// The window that hears about the system. Never shown.
pub fn host() -> Result<isize> {
    unsafe {
        let hi = GetModuleHandleW(None)?;
        let h = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, HOST, &home(), WS_POPUP, 0, 0, 0, 0, None, None, Some(hi.into()), None)?;
        let _ = RegisterShellHookWindow(h);
        let _ = RegisterPowerSettingNotification(h.into(), &windows::Win32::System::SystemServices::GUID_CONSOLE_DISPLAY_STATE, DEVICE_NOTIFY_WINDOW_HANDLE);
        let _ = RegisterPowerSettingNotification(h.into(), &BRIGHTNESS, DEVICE_NOTIFY_WINDOW_HANDLE);
        let _ = WTSRegisterSessionNotification(h, NOTIFY_FOR_THIS_SESSION);
        // Another instance may run without our rights, or with more; Explorer runs at medium
        // integrity and broadcasts TaskbarCreated when it restarts.
        let [shell, explorer, call] = IDS.get();
        let call = if call != 0 { call } else { call_message() };
        for msg in [shell, explorer, call] {
            if msg != 0 {
                let _ = ChangeWindowMessageFilterEx(h, msg, MSGFLT_ALLOW, None);
            }
        }
        smooth_platform::clipboard::watch(id(h));
        Ok(id(h))
    }
}

/// A pair of windows for one screen: one covering it that shows things and lets every click through,
/// and one invisible window sized tightly to its active region so fullscreen detectors (such as live
/// wallpaper engines and Windows itself) do not mistake a focused panel for a fullscreen app.
pub fn pair(x: i32, y: i32, w: i32, h: i32) -> Result<(isize, isize)> {
    unsafe {
        let hi = GetModuleHandleW(None)?;
        let common = WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST;
        let show = CreateWindowExW(common | WS_EX_TRANSPARENT | WS_EX_LAYERED, CLASS, w!(""), WS_POPUP, x, y, w, h, None, None, Some(hi.into()), None)?;
        let _ = SetLayeredWindowAttributes(show, COLORREF(0), 255, LWA_ALPHA);
        // Allow medium-integrity Explorer to deliver AppBar notifications (ABN_POSCHANGED,
        // ABN_FULLSCREENAPP, etc.) to our reserved strip callback window when Smooth runs elevated.
        let _ = ChangeWindowMessageFilterEx(show, STRIP, MSGFLT_ALLOW, None);
        let input = CreateWindowExW(common, CLASS, &HSTRING::from(smooth_core::APP), WS_POPUP, x, y, 1, 1, None, None, Some(hi.into()), None).inspect_err(|_| destroy(id(show)))?;
        SetWindowRgn(input, Some(CreateRectRgn(0, 0, 0, 0)), false);
        for h in [show, input] {
            // They cover the whole screen, but are not a program in full screen. Without this mark Windows takes them for one,
            // turns on "do not disturb" by itself, and notifications arrive without a sound.
            let _ = SetPropW(h, w!("NonRudeHWND"), Some(HANDLE(1 as _)));
            let on = BOOL(1);
            use windows::Win32::Graphics::Dwm::*;
            let _ = DwmSetWindowAttribute(h, DWMWA_USE_HOSTBACKDROPBRUSH, &on as *const _ as _, 4);
            // Neither shows up in Win+Tab, and "show desktop" leaves them alone.
            let _ = DwmSetWindowAttribute(h, DWMWA_EXCLUDED_FROM_PEEK, &on as *const _ as _, 4);
        }
        Ok((id(show), id(input)))
    }
}
fn rect_matches(r: RECT, x: i32, y: i32, w: i32, h_px: i32) -> bool {
    r.left == x && r.top == y && r.right - r.left == w && r.bottom - r.top == h_px
}
/// Whether a window's current screen rectangle matches `(x, y, w, h_px)`.
pub fn matches_rect(h: isize, x: i32, y: i32, w: i32, h_px: i32) -> bool {
    let mut r = RECT::default();
    unsafe { GetWindowRect(hwnd(h), &mut r).is_ok() && rect_matches(r, x, y, w, h_px) }
}
/// Move and resize a window without activating or redrawing it.
pub fn place(h: isize, x: i32, y: i32, w: i32, h_px: i32) {
    unsafe {
        let _ = SetWindowPos(hwnd(h), None, x, y, w, h_px, SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOREDRAW | SWP_NOOWNERZORDER);
    }
}
/// Let the window take clicks in these rounded boxes (`left, top, right, bottom, radius`) only.
pub fn region(input: isize, origin: (i32, i32), boxes: &[(i32, i32, i32, i32, i32)]) {
    let (ox, oy) = origin;
    unsafe {
        let all = CreateRectRgn(0, 0, 0, 0);
        for (l, t, r, b, q) in boxes {
            let one = CreateRoundRectRgn(*l - ox, *t - oy, *r - ox + 1, *b - oy + 1, *q * 2, *q * 2);
            CombineRgn(Some(all), Some(all), Some(one), RGN_OR);
            let _ = DeleteObject(one.into());
        }
        SetWindowRgn(hwnd(input), Some(all), false);
    }
}
pub fn visible(h: isize, on: bool) {
    unsafe {
        let _ = ShowWindow(hwnd(h), if on { SW_SHOWNOACTIVATE } else { SW_HIDE });
    }
}
static TRAY_POPUP: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

/// Remember the active tray popup so `raise` does not jump back over it.
pub fn set_tray_popup(popup: isize) {
    TRAY_POPUP.store(popup, std::sync::atomic::Ordering::Relaxed);
}

pub fn raise(h: isize) {
    let popup = TRAY_POPUP.load(std::sync::atomic::Ordering::Relaxed);
    if popup != 0 && smooth_platform::wins::exists(popup) {
        behind(h, popup);
        return;
    }
    unsafe {
        let _ = SetWindowPos(hwnd(h), Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER);
    }
}

/// Place a bar window behind a tray app's popup. Drops `WS_EX_TOPMOST` while the popup is open,
/// and avoids passing a topmost `popup` as `hWndInsertAfter` (which would re-promote `h` back to
/// topmost right before apps like Monitorian clear `Topmost` after `Activate()`).
pub fn behind(h: isize, popup: isize) {
    unsafe {
        let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER;
        let _ = SetWindowPos(hwnd(h), Some(HWND_NOTOPMOST), 0, 0, 0, 0, flags);
        let p_ex = WINDOW_EX_STYLE(GetWindowLongW(hwnd(popup), GWL_EXSTYLE) as u32);
        if !p_ex.contains(WS_EX_TOPMOST) {
            let _ = SetWindowPos(hwnd(h), Some(hwnd(popup)), 0, 0, 0, 0, flags);
        }
    }
}
pub fn destroy(h: isize) {
    unsafe {
        let _ = DestroyWindow(hwnd(h));
    }
}
/// Make the thread that owns a window look at the list of events.
pub fn nudge(h: isize) {
    unsafe {
        let _ = PostMessageW(Some(hwnd(h)), WM_NULL, WPARAM(0), LPARAM(0));
    }
}
/// Does one of our windows hold the mouse?
pub fn captured() -> bool {
    unsafe { !GetCapture().is_invalid() }
}
pub fn capture(h: Option<isize>) {
    unsafe {
        match h {
            Some(h) => {
                SetCapture(hwnd(h));
            }
            None => {
                let _ = ReleaseCapture();
            }
        }
    }
}
pub fn cursor_confined() -> bool {
    unsafe {
        let mut r = RECT::default();
        GetClipCursor(&mut r).is_ok() && (r.right - r.left < GetSystemMetrics(SM_CXVIRTUALSCREEN) || r.bottom - r.top < GetSystemMetrics(SM_CYVIRTUALSCREEN))
    }
}
pub fn release_cursor() {
    unsafe {
        let _ = ClipCursor(None);
        if let Ok(arrow) = LoadCursorW(None, IDC_ARROW) {
            SetCursor(Some(arrow));
        }
    }
}
/// Take the keyboard.
pub fn focus(h: isize) {
    unsafe {
        smooth_platform::util::foreground(hwnd(h));
        let _ = SetFocus(Some(hwnd(h)));
    }
}
pub fn held(k: VIRTUAL_KEY) -> bool {
    unsafe { GetKeyState(k.0 as i32) < 0 }
}
unsafe fn ime_string(c: HIMC, kind: IME_COMPOSITION_STRING) -> Option<String> {
    unsafe {
        let bytes = ImmGetCompositionStringW(c, kind, None, 0);
        if bytes < 0 {
            return None;
        }
        if bytes == 0 {
            return Some(String::new());
        }
        let mut buf = vec![0u16; bytes as usize / 2];
        let got = ImmGetCompositionStringW(c, kind, Some(buf.as_mut_ptr() as *mut _), bytes as u32);
        if got < 0 {
            return None;
        }
        buf.truncate(got as usize / 2);
        Some(String::from_utf16_lossy(&buf))
    }
}
fn utf16_to_char_offset(s: &str, utf16_pos: usize) -> usize {
    let mut units = 0;
    for (i, ch) in s.chars().enumerate() {
        if units >= utf16_pos {
            return i;
        }
        units += ch.len_utf16();
    }
    s.chars().count()
}
unsafe fn ime_cursor(c: HIMC, text: &str) -> usize {
    let pos = unsafe { ImmGetCompositionStringW(c, GCS_CURSORPOS, None, 0) };
    if pos <= 0 {
        0
    } else {
        utf16_to_char_offset(text, pos as usize)
    }
}
/// Tell the input method where the caret is, so its candidate window opens next to it.
pub fn caret(h: isize, x: i32, y: i32, height: i32) {
    unsafe {
        let c = ImmGetContext(hwnd(h));
        if !c.is_invalid() {
            let p = POINT { x, y };
            let _ = ImmSetCompositionWindow(c, &COMPOSITIONFORM { dwStyle: CFS_POINT, ptCurrentPos: p, rcArea: Default::default() });
            let _ = ImmSetCandidateWindow(c, &CANDIDATEFORM { dwIndex: 0, dwStyle: CFS_EXCLUDE, ptCurrentPos: p, rcArea: RECT { left: x, top: y, right: x + 1, bottom: y + height + 3 } });
            let _ = ImmReleaseContext(hwnd(h), c);
        }
    }
}
/// Cancel any active input-method composition on this window.
pub fn cancel_ime(h: isize) {
    unsafe {
        let c = ImmGetContext(hwnd(h));
        if !c.is_invalid() {
            let _ = ImmNotifyIME(c, NI_COMPOSITIONSTR, CPS_CANCEL, 0);
            let _ = ImmReleaseContext(hwnd(h), c);
        }
    }
}

/// Whether an instance is running and has come far enough to be spoken to.
pub fn there() -> bool {
    unsafe { FindWindowW(HOST, &home()).is_ok() }
}
/// Send a request to the instance that is already running.
pub fn call(c: Call) -> Option<u32> {
    call_in(&smooth_platform::util::data_dir(), c)
}
/// The copy that uses this data folder.
pub fn call_in(dir: &std::path::Path, c: Call) -> Option<u32> {
    unsafe {
        let h = FindWindowW(HOST, &HSTRING::from(dir.as_os_str())).ok()?;
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        PostMessageW(Some(h), call_message(), WPARAM(c as usize), LPARAM(0)).ok().map(|_| pid)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rect_matches_checks_origin_and_size() {
        let r = RECT { left: -1920, top: 0, right: 0, bottom: 1080 };
        assert!(rect_matches(r, -1920, 0, 1920, 1080));
        assert!(!rect_matches(r, 0, 0, 1920, 1080));
        assert!(!rect_matches(r, -1920, 0, 1024, 768));
    }
    #[test]
    fn utf16_cursor_handles_cjk_and_surrogates() {
        assert_eq!(utf16_to_char_offset("hai'hao", 3), 3);
        assert_eq!(utf16_to_char_offset("明天下午", 2), 2);
        assert_eq!(utf16_to_char_offset("a😀b", 3), 2);
        assert_eq!(utf16_to_char_offset("a😀b", 4), 3);
        assert_eq!(utf16_to_char_offset("a😀b", 99), 3);
    }
}

#[cfg(test)]
mod wheel_tests {
    use super::*;

    #[test]
    fn precision_packets_keep_fractional_travel_and_reversals() {
        let mut q = VecDeque::new();
        let fine = Wheel::new(-1, false);
        for _ in 0..120 {
            enqueue(&mut q, Ev::Wheel(1, fine, 20, 30));
        }
        enqueue(&mut q, Ev::Wheel(1, Wheel::new(1, false), 20, 30));
        enqueue(&mut q, Ev::Wheel(2, Wheel::new(1, false), 20, 30));
        assert_eq!(q.len(), 3);
        let Some(Ev::Wheel(_, batch, ..)) = q.pop_front() else { panic!() };
        assert!(batch.precise);
        assert!(fine.distance(3, 600.0) > 0.0 && fine.distance(3, 600.0) < 1.0);
        let total = fine.distance(3, 600.0) * 120.0;
        assert!((batch.distance(3, 600.0) - total).abs() < 0.001);
        assert_eq!(batch.distance(3, 600.0), -Wheel::new(120, false).distance(3, 600.0));
    }

    #[test]
    fn system_scroll_preferences_respect_page_size_and_zero_lines() {
        let notch = Wheel::new(120, false);
        assert!(!notch.precise);
        assert!(Wheel::new(120, true).precise);
        assert_eq!(notch.distance(0, 500.0), 0.0);
        assert_eq!(notch.distance(u32::MAX, 500.0), -500.0);
        assert_eq!(notch.distance(100, 350.0), -350.0);
        assert_eq!(Wheel::new(-60, true).distance(u32::MAX, 500.0), 250.0);
    }
}
