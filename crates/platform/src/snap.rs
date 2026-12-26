//! What a window looks like, kept for when it is minimised and has nothing to show. The pictures stay
//! in memory: they are never written to disk.
use crate::image::{from_hbitmap, Pixels};
use crate::util::hwnd;
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS};
use windows::Win32::UI::WindowsAndMessaging::*;

/// Sharp enough for a preview on a dense screen.
const WIDEST: u32 = 1100;

/// `None` for a window that is minimised, does not answer or keeps its content to itself.
pub fn take(h: isize) -> Option<Pixels> {
    let w = hwnd(h);
    unsafe {
        if !IsWindowVisible(w).as_bool() || IsIconic(w).as_bool() || IsHungAppWindow(w).as_bool() {
            return None;
        }
        let mut r = RECT::default();
        GetWindowRect(w, &mut r).ok()?;
        let (wide, high) = (r.right - r.left, r.bottom - r.top);
        if !(80..=10_000).contains(&wide) || !(60..=10_000).contains(&high) {
            return None;
        }
        // Around it is an edge that cannot be seen, only grabbed.
        let mut q = r;
        let _ = DwmGetWindowAttribute(w, DWMWA_EXTENDED_FRAME_BOUNDS, &mut q as *mut _ as _, size_of::<RECT>() as u32);
        let screen = GetDC(None);
        let dc = CreateCompatibleDC(Some(screen));
        let bitmap = CreateCompatibleBitmap(screen, wide, high);
        ReleaseDC(None, screen);
        let old = SelectObject(dc, bitmap.into());
        // With what the graphics card draws, which most programs of today are made of.
        const FULL: PRINT_WINDOW_FLAGS = PRINT_WINDOW_FLAGS(2);
        let drawn = PrintWindow(w, dc, FULL).as_bool();
        SelectObject(dc, old);
        let p = if drawn && !IsIconic(w).as_bool() { from_hbitmap(bitmap) } else { None };
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(dc);
        let p = cut(p?, q.left - r.left, q.top - r.top, q.right - q.left, q.bottom - q.top)?;
        if plain(&p) {
            return None;
        }
        Some(if p.w > WIDEST { p.shrink(WIDEST, (p.h * WIDEST / p.w).max(1)) } else { p })
    }
}
/// A part of it, without transparency.
fn cut(p: Pixels, x: i32, y: i32, w: i32, h: i32) -> Option<Pixels> {
    let (x, y) = (x.max(0) as u32, y.max(0) as u32);
    let (w, h) = ((w.max(0) as u32).min(p.w.checked_sub(x)?), (h.max(0) as u32).min(p.h.checked_sub(y)?));
    if w == 0 || h == 0 {
        return None;
    }
    let mut bgra = Vec::with_capacity((w * h * 4) as usize);
    for row in y..y + h {
        let at = ((row * p.w + x) * 4) as usize;
        bgra.extend_from_slice(&p.bgra[at..at + (w * 4) as usize]);
    }
    bgra.as_chunks_mut::<4>().0.iter_mut().for_each(|q| q[3] = 255);
    Some(Pixels { w, h, bgra })
}
/// All of one colour: the program did not draw anything for us.
fn plain(p: &Pixels) -> bool {
    let all = p.bgra.as_chunks::<4>().0;
    all.iter().step_by(37).all(|q| q == &all[0])
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cuts_the_edge_off() {
        let p = Pixels { w: 4, h: 3, bgra: (0..12u8).flat_map(|i| [i, i, i, 0]).collect() };
        let q = cut(p.clone(), 1, 0, 2, 2).unwrap();
        assert_eq!((q.w, q.h), (2, 2));
        assert_eq!(q.bgra, [1, 1, 1, 255, 2, 2, 2, 255, 5, 5, 5, 255, 6, 6, 6, 255]);
        assert_eq!(cut(p.clone(), 0, 0, 90, 90).map(|q| (q.w, q.h)), Some((4, 3)));
        assert!(cut(p.clone(), 9, 0, 2, 2).is_none() && cut(p, 0, 0, 0, 2).is_none());
    }
    #[test]
    fn nothing_drawn_is_no_picture() {
        assert!(plain(&Pixels { w: 40, h: 40, bgra: [0, 0, 0, 255].repeat(1600) }));
        let mut p = Pixels { w: 40, h: 40, bgra: [0, 0, 0, 255].repeat(1600) };
        p.bgra[37 * 4 * 5] = 200;
        assert!(!plain(&p));
    }
}
