//! То, что нужно от Windows и часам, и плиткам.
use crate::draw::{behind, Fit};
use image::RgbaImage;
use tiny_skia::Pixmap;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub fn monitor(m: HMONITOR) -> MONITORINFO {
    let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe {
        let _ = GetMonitorInfoW(m, &mut i);
    }
    i
}

pub fn scale_of(m: HMONITOR) -> f32 {
    let (mut x, mut y) = (96, 96);
    unsafe {
        let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut x, &mut y);
    }
    x as f32 / 96.0
}

pub fn place(h: HWND) -> RECT {
    let mut r = RECT::default();
    unsafe {
        let _ = GetWindowRect(h, &mut r);
    }
    r
}

/// Файл обоев именно этого экрана и способ, которым Windows его растягивает.
pub fn wallpaper_of(screen: RECT) -> (Option<String>, Fit, [u8; 3]) {
    let asked = || -> Result<(String, Fit, [u8; 3])> {
        unsafe {
            let d: IDesktopWallpaper = CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL)?;
            let c = d.GetBackgroundColor()?.0;
            let fit = match d.GetPosition()? {
                DWPOS_CENTER => Fit::Center,
                DWPOS_TILE => Fit::Tile,
                DWPOS_STRETCH => Fit::Stretch,
                DWPOS_FIT => Fit::Fit,
                _ => Fit::Fill,
            };
            let mut path = String::new();
            for i in 0..d.GetMonitorDevicePathCount()? {
                let id = d.GetMonitorDevicePathAt(i)?;
                let here = d.GetMonitorRECT(PCWSTR(id.0)).is_ok_and(|r| r == screen);
                let file = if here { d.GetWallpaper(PCWSTR(id.0)).ok() } else { None };
                CoTaskMemFree(Some(id.0 as _));
                if let Some(f) = file {
                    path = f.to_string().unwrap_or_default();
                    CoTaskMemFree(Some(f.0 as _));
                    break;
                }
            }
            Ok((path, fit, [c as u8, (c >> 8) as u8, (c >> 16) as u8]))
        }
    };
    match asked() {
        Ok((p, fit, back)) => ((!p.is_empty()).then_some(p), fit, back),
        Err(_) => {
            let mut b = [0u16; 260];
            unsafe {
                let _ = SystemParametersInfoW(SPI_GETDESKWALLPAPER, b.len() as u32, Some(b.as_mut_ptr() as _), Default::default());
            }
            let p = String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(0)]);
            ((!p.is_empty()).then_some(p), Fit::Fill, [0; 3])
        }
    }
}

/// Имя файла ничего не говорит о формате: копия, которую держит Windows, вовсе без расширения.
pub fn open(path: &str) -> Option<RgbaImage> {
    let img = image::ImageReader::open(path).ok()?.with_guessed_format().ok()?.decode().ok()?;
    // Больше четырёх тысяч точек размытому фону не нужно, а память они занимают.
    Some(if img.width().max(img.height()) > 4096 { img.thumbnail(4096, 4096) } else { img }.to_rgba8())
}

/// Включена ли анимация в самой Windows.
pub fn moves() -> bool {
    let mut on = BOOL(1);
    unsafe {
        let _ = SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut on as *mut _ as _), Default::default());
    }
    on.as_bool()
}

/// Включена экономия заряда.
pub fn saving() -> bool {
    let mut s = windows::Win32::System::Power::SYSTEM_POWER_STATUS::default();
    unsafe { windows::Win32::System::Power::GetSystemPowerStatus(&mut s).is_ok() && s.SystemStatusFlag == 1 }
}
/// В этой точке экрана сверху именно это окно.
pub fn top_at(h: HWND, x: i32, y: i32) -> bool {
    unsafe { WindowFromPoint(POINT { x, y }) == h }
}

/// Показать картинку вместе с прозрачностью.
pub fn put(h: HWND, p: &Pixmap) {
    put_at(h, p, None)
}
/// То же, но сразу на новом месте: иначе окно успевает мелькнуть старым.
pub fn put_at(h: HWND, p: &Pixmap, at: Option<POINT>) {
    unsafe {
        let (w, hh) = (p.width() as i32, p.height() as i32);
        let screen = GetDC(None);
        let dc = CreateCompatibleDC(Some(screen));
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -hh, biPlanes: 1, biBitCount: 32, ..Default::default() },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        if let Ok(b) = CreateDIBSection(Some(screen), &info, DIB_RGB_COLORS, &mut bits, None, 0) {
            if !bits.is_null() {
                let out = std::slice::from_raw_parts_mut(bits as *mut u8, p.data().len());
                for (o, i) in out.chunks_exact_mut(4).zip(p.data().chunks_exact(4)) {
                    o.copy_from_slice(&[i[2], i[1], i[0], i[3]]);
                }
                let old = SelectObject(dc, b.into());
                let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
                let _ =
                    UpdateLayeredWindow(h, Some(screen), at.as_ref().map(|p| p as *const _), Some(&SIZE { cx: w, cy: hh }), Some(dc), Some(&POINT::default()), COLORREF(0), Some(&blend), ULW_ALPHA);
                SelectObject(dc, old);
            }
            let _ = DeleteObject(b.into());
        }
        let _ = DeleteDC(dc);
        ReleaseDC(None, screen);
    }
}

pub fn class_of(h: HWND) -> String {
    let mut b = [0u16; 64];
    let n = unsafe { GetClassNameW(h, &mut b) };
    String::from_utf16_lossy(&b[..n.max(0) as usize])
}

pub fn is_desktop(h: HWND) -> bool {
    matches!(class_of(h).as_str(), "Progman" | "WorkerW") && unsafe { IsWindowVisible(h) }.as_bool()
}

/// Секунды по Гринвичу и сдвиг местного времени от него.
pub fn clock_now() -> (i64, i64) {
    use windows::Win32::System::SystemInformation::{GetLocalTime, GetSystemTime};
    let secs = |t: SYSTEMTIME| crate::days::Day::new(t.wYear as i32, t.wMonth as u8, t.wDay as u8).number() * 86400 + t.wHour as i64 * 3600 + t.wMinute as i64 * 60 + t.wSecond as i64;
    let (u, l) = unsafe { (secs(GetSystemTime()), secs(GetLocalTime())) };
    // Между двумя вопросами могла пройти секунда.
    (u, (l - u + 30).div_euclid(60) * 60)
}
/// Миллисекунды от начала местного дня.
pub fn clock_ms() -> i64 {
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    ((t.wHour as i64 * 60 + t.wMinute as i64) * 60 + t.wSecond as i64) * 1000 + t.wMilliseconds as i64
}

/// Обои одного экрана.
pub struct Wall {
    path: Option<String>,
    changed: Option<std::time::SystemTime>,
    image: RgbaImage,
    fit: Fit,
    back: [u8; 3],
}
impl Wall {
    /// Прочесть заново, только если сменились.
    pub fn look(old: Option<Wall>, screen: RECT) -> Wall {
        let (path, fit, back) = wallpaper_of(screen);
        let changed = path.as_ref().and_then(|p| std::fs::metadata(p).ok()?.modified().ok());
        if let Some(w) = old.filter(|w| w.path == path && w.changed == changed) {
            return Wall { fit: if w.path.is_some() { fit } else { w.fit }, back, ..w };
        }
        // Редкие форматы Windows держит рядом в виде JPEG.
        let copy = || open(&std::path::PathBuf::from(std::env::var_os("APPDATA")?).join(r"Microsoft\Windows\Themes\TranscodedWallpaper").to_string_lossy());
        let image = path.as_ref().and_then(|p| open(p).or_else(copy));
        let fit = if image.is_some() { fit } else { Fit::Stretch };
        Wall { path, changed, image: image.unwrap_or_else(|| RgbaImage::from_pixel(1, 1, image::Rgba([back[0], back[1], back[2], 255]))), fit, back }
    }
    /// Что лежит под прямоугольником на экране `m`.
    pub fn under(&self, m: HMONITOR, at: (i32, i32), size: (u32, u32)) -> RgbaImage {
        let s = monitor(m).rcMonitor;
        let screen = ((s.right - s.left).max(1) as u32, (s.bottom - s.top).max(1) as u32);
        behind(&self.image, self.fit, self.back, screen, (at.0 - s.left, at.1 - s.top), size)
    }
}

/// Разбудить спящий компьютер в этот миг (секунды по Гринвичу); `None` — не будить. Решают настройки питания Windows.
pub fn wake_at(unix: Option<i64>) {
    use std::sync::OnceLock;
    use windows::Win32::System::Threading::*;
    static TIMER: OnceLock<isize> = OnceLock::new();
    unsafe {
        if unix.is_none() && TIMER.get().is_none() {
            return;
        }
        let t = *TIMER.get_or_init(|| CreateWaitableTimerW(None, true, None).map_or(0, |h| h.0 as isize));
        if t == 0 {
            return;
        }
        let t = HANDLE(t as _);
        let _ = match unix {
            // Сотни наносекунд от 1601 года.
            Some(u) => SetWaitableTimer(t, &((u + 11_644_473_600) * 10_000_000), 0, None, None, true),
            None => CancelWaitableTimer(t),
        };
    }
}
/// Не дать погаснуть экрану, пока на нём звонит будильник.
pub fn light_up() {
    use windows::Win32::System::Power::*;
    unsafe {
        SetThreadExecutionState(ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED);
    }
}
