//! Рамка, которой обводят плитки. Пустое место рабочего стола принадлежит Проводнику, поэтому нажатие
//! на нём видно только со стороны. Смотрим за мышью, лишь пока рабочий стол впереди: в играх и
//! программах этого перехвата нет вовсе.
use super::app::{with, CLASS_BAND};
use crate::draw::{paint, rounded};
use crate::win::{class_of, place, put_at};
use smooth_shapes::color::Color;
use std::cell::{Cell, RefCell};
use tiny_skia::{FillRule, Pixmap, Stroke, Transform};
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub const START: u32 = WM_APP + 5;
/// Правую кнопку нажали где-то рядом с рабочим столом.
pub const RIGHT: u32 = WM_APP + 6;
pub const TIMER: usize = 7;

struct Band {
    from: POINT,
    to: POINT,
    win: Option<HWND>,
    /// Что было выделено раньше и остаётся с Ctrl.
    kept: Vec<usize>,
}
thread_local! {
    static HOOK: Cell<Option<HHOOK>> = const { Cell::new(None) };
    static HOST: Cell<isize> = const { Cell::new(0) };
    static BAND: RefCell<Option<Band>> = const { RefCell::new(None) };
}

fn is_down(k: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(k.0 as i32) < 0 }
}
/// Главная кнопка: у левшей она справа.
fn button() -> bool {
    is_down(if unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0 { VK_RBUTTON } else { VK_LBUTTON })
}
fn bare(h: HWND) -> bool {
    h.is_invalid() || matches!(class_of(h).as_str(), "Progman" | "WorkerW" | "#32769")
}
/// Под указателем ничего, кроме обоев.
fn wallpaper(p: POINT) -> bool {
    unsafe { bare(GetAncestor(WindowFromPoint(p), GA_ROOT)) }
}

unsafe extern "system" fn mouse(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if code == HC_ACTION as i32 && matches!(w.0 as u32, WM_LBUTTONDOWN | WM_RBUTTONDOWN) {
            let p = (*(l.0 as *const MSLLHOOKSTRUCT)).pt;
            // Здесь нельзя задерживаться: мышь ждёт.
            let _ = PostMessageW(Some(HWND(HOST.get() as _)), if w.0 as u32 == WM_LBUTTONDOWN { START } else { RIGHT }, WPARAM(0), LPARAM((p.y as isize) << 32 | p.x as u32 as isize));
        }
        CallNextHookEx(None, code, w, l)
    }
}

/// Другое окно вышло вперёд.
pub fn front(host: HWND) {
    HOST.set(host.0 as isize);
    let h = unsafe { GetForegroundWindow() };
    let desk = bare(h) || h == host;
    match (desk, HOOK.get()) {
        (true, None) => unsafe {
            let hi = GetModuleHandleW(None).unwrap_or_default();
            HOOK.set(SetWindowsHookExW(WH_MOUSE_LL, Some(mouse), Some(hi.into()), 0).ok());
            // Нажатие, которым рабочий стол вывели вперёд, перехват уже не застал.
            if h != host && button() {
                let mut p = POINT::default();
                let _ = GetCursorPos(&mut p);
                begin(host, p);
            }
        },
        (false, Some(k)) => {
            stop_watching(k);
        }
        _ => {}
    }
}
fn stop_watching(k: HHOOK) {
    unsafe {
        let _ = UnhookWindowsHookEx(k);
    }
    HOOK.set(None);
}

/// Впереди сам рабочий стол.
pub fn ahead() -> bool {
    bare(unsafe { GetForegroundWindow() })
}
pub fn on_wallpaper(l: LPARAM) -> bool {
    wallpaper(POINT { x: l.0 as i32, y: (l.0 >> 32) as i32 })
}
pub fn start(host: HWND, l: LPARAM) {
    begin(host, POINT { x: l.0 as i32, y: (l.0 >> 32) as i32 });
}
fn begin(host: HWND, from: POINT) {
    if BAND.with_borrow(|b| b.is_some()) || !button() || !wallpaper(from) {
        return;
    }
    let kept = with(|a| {
        let kept = if is_down(VK_CONTROL) { a.selected() } else { vec![] };
        a.select(|n| kept.contains(&n));
        kept
    });
    let Some(kept) = kept else { return };
    BAND.set(Some(Band { from, to: from, win: None, kept }));
    unsafe {
        SetTimer(Some(host), TIMER, 15, None);
    }
}

pub fn follow(host: HWND) {
    let mut p = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut p);
    }
    if !button() || is_down(VK_ESCAPE) {
        return finish(host);
    }
    let Some(mut b) = BAND.take() else { return finish(host) };
    let far = (p.x - b.from.x).abs().max((p.y - b.from.y).abs()) > 5;
    if p != b.to && (far || b.win.is_some()) {
        b.to = p;
        let r = RECT { left: p.x.min(b.from.x), top: p.y.min(b.from.y), right: p.x.max(b.from.x) + 1, bottom: p.y.max(b.from.y) + 1 };
        with(|a| {
            let k = a.scale();
            let hit = a.within(r);
            a.select(|n| hit.contains(&n) || b.kept.contains(&n));
            if b.win.is_none() {
                b.win = super::app::window(CLASS_BAND);
            }
            if let (Some(w), Some(p)) = (b.win, draw(r, k, a.accent())) {
                unsafe {
                    put_at(w, &p, Some(POINT { x: r.left, y: r.top }));
                    if !IsWindowVisible(w).as_bool() {
                        // Над плитками, но под всеми остальными окнами.
                        let above = a.top().and_then(|t| GetWindow(t, GW_HWNDPREV).ok()).unwrap_or(HWND_BOTTOM);
                        let _ = SetWindowPos(w, Some(above), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
                    }
                }
            }
        });
    }
    BAND.set(Some(b));
}
fn draw(r: RECT, k: f32, c: Color) -> Option<Pixmap> {
    let (w, h) = ((r.right - r.left).max(1) as u32, (r.bottom - r.top).max(1) as u32);
    let mut p = Pixmap::new(w, h)?;
    let line = k.max(1.0);
    let round = (7.0 * k).min(w.min(h) as f32 / 2.0 - line / 2.0).max(0.0);
    if w as f32 <= line * 2.0 || h as f32 <= line * 2.0 {
        p.fill(tiny_skia::Color::from_rgba(c.r, c.g, c.b, 0.7)?);
        return Some(p);
    }
    let path = rounded(line / 2.0, line / 2.0, w as f32 - line, h as f32 - line, round);
    p.fill_path(&path, &paint(c.alpha(0.16)), FillRule::Winding, Transform::identity(), None);
    p.stroke_path(&path, &paint(c.alpha(0.75)), &Stroke { width: line, ..Default::default() }, Transform::identity(), None);
    Some(p)
}

fn finish(host: HWND) {
    unsafe {
        let _ = KillTimer(Some(host), TIMER);
    }
    let Some(b) = BAND.take() else { return };
    if let Some(w) = b.win {
        unsafe {
            let _ = DestroyWindow(w);
        }
        if with(|a| !a.selected().is_empty()) == Some(true) {
            keyboard(host);
        }
    }
}
/// Delete, Ctrl+C и стрелки должны достаться плиткам. Нажимали не на наше окно, поэтому Windows
/// отдаёт клавиатуру, только если попросить вместе с тем, у кого она сейчас.
pub fn keyboard(host: HWND) {
    unsafe {
        if SetForegroundWindow(host).as_bool() && GetForegroundWindow() == host {
            return;
        }
        let (me, it) = (GetCurrentThreadId(), GetWindowThreadProcessId(GetForegroundWindow(), None));
        if it != 0 && it != me && AttachThreadInput(me, it, true).as_bool() {
            let _ = SetForegroundWindow(host);
            let _ = AttachThreadInput(me, it, false);
        }
    }
}

pub unsafe extern "system" fn window(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(h, m, w, l) }
}
pub fn busy() -> bool {
    BAND.with_borrow(|b| b.is_some())
}
pub fn end() {
    if let Some(k) = HOOK.get() {
        stop_watching(k);
    }
    BAND.set(None);
}

/// Плитка считается обведённой, если рамка задела её заметную часть.
pub fn touches(band: RECT, tile: RECT) -> bool {
    let (w, h) = ((tile.right - tile.left) / 5, (tile.bottom - tile.top) / 8);
    band.left < tile.right - w && band.right > tile.left + w && band.top < tile.bottom - h && band.bottom > tile.top + h
}
/// Где окна, для отбора.
pub fn hits(band: RECT, all: impl Iterator<Item = HWND>) -> Vec<usize> {
    all.enumerate().filter(|(_, h)| touches(band, place(*h))).map(|(n, _)| n).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_band_takes_what_it_touches() {
        let r = |left, top, right, bottom| RECT { left, top, right, bottom };
        let tile = r(100, 100, 200, 220);
        assert!(touches(r(0, 0, 150, 150), tile) && touches(r(140, 140, 150, 150), tile));
        assert!(!touches(r(0, 0, 110, 300), tile) && !touches(r(0, 0, 99, 99), tile) && !touches(r(195, 0, 300, 300), tile));
    }
}
