//! Окно на рабочем столе.
use crate::settings::Settings;
use crate::say::{self, tr};
use crate::draw::{self, Face, Fit, Fonts, Glass, Time};
use crate::win::*;
use image::RgbaImage;
use std::cell::RefCell;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use tiny_skia::Pixmap;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT};
use windows::Win32::UI::WindowsAndMessaging::*;

pub const CLASS: PCWSTR = w!("SmoothClock");
/// Таймеры.
const TICK: usize = 1;
const FADE: usize = 2;
const RELOAD: usize = 3;
const DESK: usize = 4;
const FADE_TIME: Duration = Duration::from_millis(260);
/// Пункты меню.
const DIGITS: usize = 10;
const HANDS: usize = 11;
const SECONDS: usize = 12;
const LOCK: usize = 13;
pub const QUIT: usize = 15;
/// То же, но не от пользователя.
pub const BYE: usize = 16;
const SIZES: [(usize, u32, &str); 4] = [(20, 80, "Small"), (21, 100, "Normal"), (22, 130, "Large"), (23, 160, "Huge")];
const WORLD: usize = 14;

struct App {
    set: Settings,
    fonts: Fonts,
    /// Обои экрана, где стоят часы.
    wall: Option<Wall>,
    glass: Option<Glass>,
    shown: Option<Pixmap>,
    /// Откуда и с какого мгновения перетекает картинка.
    from: Option<(Pixmap, Instant)>,
    /// Где внутри окна схватили мышью.
    grab: Option<(i32, i32)>,
    /// Указатель над часами: тогда видна кнопка планеты.
    over: bool,
    moved: bool,
}
struct Wall {
    path: String,
    changed: Option<std::time::SystemTime>,
    image: RgbaImage,
    fit: Fit,
    back: [u8; 3],
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}
/// Сообщения приходят и изнутри вызовов Windows, поэтому второй заход просто пропускается.
fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok()?.as_mut().map(f))
}

fn fonts() -> Option<Fonts> {
    let dir =
        PathBuf::from(std::env::var_os("WINDIR").unwrap_or("C:\\Windows".into())).join("Fonts");
    let read = |n: &str| std::fs::read(dir.join(n)).ok();
    if let Some(f) = read("SegUIVar.ttf") {
        if let Some(f) = Fonts::new(f.clone(), f) {
            return Some(f);
        }
    }
    let text = read("segoeui.ttf")
        .or_else(|| read("arial.ttf"))
        .or_else(|| read("tahoma.ttf"))?;
    Fonts::new(read("segoeuisl.ttf").unwrap_or(text.clone()), text)
}

fn now() -> (Time, u32) {
    let t = unsafe { GetLocalTime() };
    let time = Time {
        hour: t.wHour as u32,
        minute: t.wMinute as u32,
        second: t.wSecond as u32,
        weekday: (t.wDayOfWeek as usize + 6) % 7,
        day: t.wDay as u32,
        month: t.wMonth as usize,
        year: t.wYear as i32,
    };
    (time, t.wMilliseconds as u32)
}




impl App {
    fn size(&self, m: HMONITOR) -> (f32, (u32, u32)) {
        let k = scale_of(m) * self.set.size as f32 / 100.0;
        (k, draw::size(self.set.face, self.set.seconds, k))
    }

    /// Прочесть обои, если они сменились.
    fn wallpaper(&mut self, screen: RECT) {
        let (path, fit, back) = wallpaper_of(screen);
        let changed = path
            .as_ref()
            .and_then(|p| std::fs::metadata(p).ok()?.modified().ok());
        if let (Some(w), Some(p)) = (&mut self.wall, &path) {
            if w.path == *p && w.changed == changed {
                (w.fit, w.back) = (fit, back);
                return;
            }
        }
        self.wall = match path {
            // HEIC и другие редкие форматы: Windows держит рядом свою копию в JPEG.
            Some(p) => open(&p)
                .or_else(|| {
                    open(
                        &PathBuf::from(std::env::var_os("APPDATA")?)
                            .join(r"Microsoft\Windows\Themes\TranscodedWallpaper")
                            .to_string_lossy(),
                    )
                })
                .map(|image| Wall {
                    path: p,
                    changed,
                    image,
                    fit,
                    back,
                }),
            // Обоев нет, только цвет.
            None => Some(Wall {
                path: String::new(),
                changed: None,
                image: RgbaImage::from_pixel(1, 1, image::Rgba([back[0], back[1], back[2], 255])),
                fit: Fit::Stretch,
                back,
            }),
        };
    }

    /// Заново вырезать стекло: сменились место, размер или обои.
    fn cut(&mut self, h: HWND) {
        let m = unsafe { MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST) };
        let (k, size) = self.size(m);
        let (r, s) = (place(h), monitor(m).rcMonitor);
        let screen = (
            (s.right - s.left).max(1) as u32,
            (s.bottom - s.top).max(1) as u32,
        );
        let behind = self.wall.as_ref().map(|w| {
            // Уменьшенные при чтении обои в режимах без растяжения чуть сместятся; под размытием этого не видно.
            draw::behind(
                &w.image,
                w.fit,
                w.back,
                screen,
                (r.left - s.left, r.top - s.top),
                size,
            )
        });
        self.glass = Some(Glass::new(
            self.set.face,
            self.set.seconds,
            k,
            behind.as_ref(),
        ));
        if let Some(g) = &mut self.glass {
            g.numbers(&self.fonts);
        }
        self.from = None;
        self.paint(h);
    }

    fn paint(&mut self, h: HWND) {
        let Some(g) = &self.glass else { return };
        let mut p = g.show(&self.fonts, &now().0);
        if self.over {
            g.planet(&mut p);
        }
        put(h, &p);
        self.shown = Some(p);
    }

    /// Прошла минута или секунда.
    fn tick(&mut self, h: HWND) {
        let Some(g) = &self.glass else { return };
        let mut next = g.show(&self.fonts, &now().0);
        if self.over {
            g.planet(&mut next);
        }
        if self.shown.as_ref() == Some(&next) {
            return;
        }
        // Секунды сменяются сразу, иначе картинка перетекала бы всё время.
        let old = self.shown.replace(next);
        match old {
            Some(old) if !self.set.seconds && moves() => {
                self.from = Some((old, Instant::now()));
                unsafe {
                    SetTimer(Some(h), FADE, 16, None);
                }
            }
            _ => self.shown.as_ref().map_or((), |p| put(h, p)),
        }
    }
    fn fade(&mut self, h: HWND) {
        let done = match (&self.from, &self.shown) {
            (Some((from, since)), Some(to)) => {
                let t = since.elapsed().as_secs_f32() / FADE_TIME.as_secs_f32();
                if t < 1.0 {
                    // Разгоняется и плавно тормозит.
                    put(h, &draw::blend(from, to, t * t * (3.0 - 2.0 * t)));
                } else {
                    put(h, to);
                }
                t >= 1.0
            }
            _ => true,
        };
        if done {
            self.from = None;
            unsafe {
                let _ = KillTimer(Some(h), FADE);
            }
        }
    }

    /// Подогнать окно под размер и не дать ему оказаться за пределами экранов.
    fn fit(&mut self, h: HWND) {
        unsafe {
            let r = place(h);
            let m = MonitorFromRect(&r, MONITOR_DEFAULTTONEAREST);
            let (k, (w, hh)) = self.size(m);
            let (w, hh) = (w as i32, hh as i32);
            let a = monitor(m).rcWork;
            // Прозрачные поля могут выходить за край, сама карточка нет.
            let e = (draw::MARGIN * k) as i32;
            let x = r.left.min(a.right - w + e).max(a.left - e);
            let y = r.top.min(a.bottom - hh + e).max(a.top - e);
            let _ = SetWindowPos(h, None, x, y, w, hh, SWP_NOZORDER | SWP_NOACTIVATE);
        }
    }
}



/// Win+D поднимает рабочий стол над окнами. Часы должны остаться сразу над ним и под всем остальным.
pub fn above_desktop(h: HWND) {
    unsafe {
        let mut over = h;
        // Есть ли рабочий стол выше нас? Самый верхний из них и решает.
        let mut desktop = None;
        for _ in 0..2000 {
            match GetWindow(over, GW_HWNDPREV) {
                Ok(w) if !w.is_invalid() => over = w,
                _ => break,
            }
            if is_desktop(over) {
                desktop = Some(over);
            }
        }
        if let Some(d) = desktop {
            let after = GetWindow(d, GW_HWNDPREV)
                .ok()
                .filter(|w| !w.is_invalid())
                .unwrap_or(HWND_TOP);
            let _ = SetWindowPos(
                h,
                Some(after),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
            );
        }
    }
}
unsafe extern "system" fn front_changed(
    _: HWINEVENTHOOK,
    _: u32,
    _: HWND,
    _: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    if let Ok(h) = unsafe { FindWindowW(CLASS, None) } {
        above_desktop(h);
        // Порядок окон меняется и после этого события.
        unsafe {
            SetTimer(Some(h), DESK, 200, None);
        }
    }
}

fn next_tick(h: HWND) {
    let seconds = with(|a| a.set.seconds).unwrap_or(false);
    let (t, ms) = now();
    let wait = if seconds {
        1000 - ms
    } else {
        (60 - t.second) * 1000 - ms
    };
    unsafe {
        // Чуть позже границы, чтобы не проснуться на миг раньше.
        SetTimer(Some(h), TICK, wait + 5, None);
    }
}

fn menu(h: HWND) {
    let Some(s) = with(|a| a.set) else { return };
    unsafe {
        let (Ok(m), Ok(sizes)) = (CreatePopupMenu(), CreatePopupMenu()) else {
            return;
        };
        let check = |on: bool| if on { MF_CHECKED } else { MF_UNCHECKED };
        for (id, size, name) in SIZES {
            let _ = AppendMenuW(sizes, MF_STRING | check(size == s.size), id, &HSTRING::from(tr(name)));
        }
        let _ = AppendMenuW(
            m,
            MF_STRING | check(s.face == Face::Digits),
            DIGITS,
            &HSTRING::from(tr("Digits")),
        );
        let _ = AppendMenuW(
            m,
            MF_STRING | check(s.face == Face::Hands),
            HANDS,
            &HSTRING::from(tr("With hands")),
        );
        let _ = AppendMenuW(m, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(
            m,
            MF_STRING | check(s.seconds),
            SECONDS,
            &HSTRING::from(tr("Show the seconds")),
        );
        let _ = AppendMenuW(m, MF_POPUP, sizes.0 as usize, &HSTRING::from(tr("Size")));
        let _ = AppendMenuW(
            m,
            MF_STRING | check(s.locked),
            LOCK,
            &HSTRING::from(tr("Keep in place")),
        );
        let _ = AppendMenuW(m, MF_STRING, WORLD, &HSTRING::from(tr("Planet: the time in other cities")));
        let _ = AppendMenuW(m, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(m, MF_STRING, QUIT, &HSTRING::from(tr("Remove the clock")));
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        // Иначе меню не закроется щелчком мимо него.
        let _ = SetForegroundWindow(h);
        let id = TrackPopupMenu(
            m,
            TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY,
            p.x,
            p.y,
            None,
            h,
            None,
        )
        .0 as usize;
        let _ = DestroyMenu(m);
        choose(h, id);
    }
}
fn world() {
    if let Some(h) = say::from() {
        (h.world)();
    }
}
fn over(h: HWND, on: bool) {
    with(|a| {
        if a.over != on {
            a.over = on;
            a.paint(h);
        }
    });
}
fn choose(h: HWND, id: usize) {
    match id {
        QUIT | BYE => unsafe {
            if id == QUIT {
                crate::BY_USER.store(true, std::sync::atomic::Ordering::Relaxed);
            }
            let _ = DestroyWindow(h);
            PostQuitMessage(0);
            return;
        },
        WORLD => return world(),
        _ => {}
    }
    let changed = with(|a| {
        let was = a.set;
        match id {
            DIGITS => a.set.face = Face::Digits,
            HANDS => a.set.face = Face::Hands,
            SECONDS => a.set.seconds ^= true,
            LOCK => a.set.locked ^= true,
            _ => {
                if let Some(s) = SIZES.iter().find(|s| s.0 == id) {
                    a.set.size = s.1;
                }
            }
        }
        a.set != was
    });
    if changed == Some(true) {
        settle(h);
        next_tick(h);
    }
}
/// Размер, место и стекло заново, и всё это запомнить.
fn settle(h: HWND) {
    with(|a| {
        a.fit(h);
        let m = unsafe { MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST) };
        a.wallpaper(monitor(m).rcMonitor);
        a.cut(h);
        let r = place(h);
        a.set.at = Some((r.left, r.top));
        a.set.save();
    });
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let (x, y) = (
        (l.0 & 0xffff) as i16 as i32,
        (l.0 >> 16 & 0xffff) as i16 as i32,
    );
    unsafe {
        match m {
            WM_TIMER if w.0 == TICK => {
                with(|a| a.tick(h));
                next_tick(h);
            }
            WM_TIMER if w.0 == FADE => {
                with(|a| a.fade(h));
            }
            WM_TIMER if w.0 == DESK => {
                let _ = KillTimer(Some(h), DESK);
                above_desktop(h);
            }
            WM_TIMER if w.0 == RELOAD => {
                let _ = KillTimer(Some(h), RELOAD);
                if with(|a| a.grab.is_none()) == Some(true) {
                    settle(h);
                    above_desktop(h);
                }
            }
            // Обои, масштаб, экраны: Windows присылает несколько подряд, хватит одного раза.
            WM_SETTINGCHANGE | WM_DISPLAYCHANGE | WM_DPICHANGED => {
                SetTimer(Some(h), RELOAD, 700, None);
            }
            // Проснулись или переведены часы.
            WM_TIMECHANGE | WM_POWERBROADCAST => {
                with(|a| a.tick(h));
                next_tick(h);
                return LRESULT(1);
            }
            WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
            WM_LBUTTONDOWN => {
                if with(|a| (!a.set.locked).then(|| a.grab = Some((x, y))))
                    .flatten()
                    .is_some()
                {
                    SetCapture(h);
                }
            }
            WM_MOUSEMOVE => {
                if with(|a| a.over) == Some(false) {
                    over(h, true);
                    let _ = TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 });
                }
                if let Some((gx, gy)) = with(|a| a.grab).flatten().filter(|g| (x - g.0).abs() + (y - g.1).abs() > 3 || with(|a| a.moved) == Some(true)) {
                    with(|a| a.moved = true);
                    let r = place(h);
                    let _ = SetWindowPos(
                        h,
                        None,
                        r.left + x - gx,
                        r.top + y - gy,
                        0,
                        0,
                        SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                    // Стекло на ходу показывает то, что под ним.
                    with(|a| a.cut(h));
                }
            }
            WM_MOUSELEAVE => over(h, false),
            WM_LBUTTONUP => {
                let click = with(|a| !a.moved && a.glass.as_ref().is_some_and(|g| g.on_planet(x as f32, y as f32))) == Some(true);
                let _ = ReleaseCapture();
                if click {
                    world();
                }
            }
            WM_CAPTURECHANGED => {
                if with(|a| a.grab.take()).flatten().is_some() && with(|a| std::mem::take(&mut a.moved)) == Some(true) {
                    settle(h);
                }
            }
            WM_RBUTTONUP => menu(h),
            // Alt+F4 после меню не должен убрать часы.
            WM_CLOSE => {}
            WM_COMMAND => choose(h, w.0 & 0xffff),
            _ => return DefWindowProcW(h, m, w, l),
        }
        LRESULT(0)
    }
}

pub fn run() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _once = CreateMutexW(None, false, w!("SmoothClockIsRunning"));
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return;
        }
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let Some(fonts) = fonts() else {
            MessageBoxW(
                None,
                &HSTRING::from(tr("There is no typeface to write with.")),
                &HSTRING::from(tr("Clock")),
                MB_ICONERROR,
            );
            return;
        };
        let set = Settings::load();
        let Ok(hi) = GetModuleHandleW(None) else {
            return;
        };
        let class = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: hi.into(),
            lpszClassName: CLASS,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            ..Default::default()
        };
        RegisterClassW(&class);

        // В первый раз — справа вверху главного экрана.
        let (x, y) = set.at.unwrap_or_else(|| {
            let m = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
            let (a, k) = (monitor(m).rcWork, scale_of(m));
            (
                a.right
                    - ((draw::card(set.face, set.seconds).0 + draw::MARGIN * 2.0 + 16.0) * k)
                        as i32,
                a.top + (16.0 * k) as i32,
            )
        });
        let style = WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let Ok(h) = CreateWindowExW(
            style,
            CLASS,
            &HSTRING::from(tr("Clock")),
            WS_POPUP,
            x,
            y,
            10,
            10,
            None,
            None,
            Some(hi.into()),
            None,
        ) else {
            return;
        };
        APP.set(Some(App {
            set,
            fonts,
            wall: None,
            glass: None,
            shown: None,
            from: None,
            grab: None,
            over: false,
            moved: false,
        }));
        settle(h);
        let _ = SetWindowPos(
            h,
            Some(HWND_BOTTOM),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
        // Показанное впервые окно может всё-таки оказаться наверху.
        let _ = SetWindowPos(h, Some(HWND_BOTTOM), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        above_desktop(h);
        next_tick(h);
        let hook = SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            None,
            Some(front_changed),
            0,
            0,
            WINEVENT_OUTOFCONTEXT,
        );

        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        let _ = UnhookWinEvent(hook);
    }
}
