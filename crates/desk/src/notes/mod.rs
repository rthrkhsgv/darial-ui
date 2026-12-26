//! Заметки: карточки на рабочем столе, куда пишут текст и вставляют фотографии.
mod clip;
mod store;

use crate::clock::above_desktop;
use crate::draw::{paint, rounded};
use crate::win::*;
use smooth_shapes::color::{accent, rgb, Color};
use std::cell::{Cell, RefCell};
use store::{layout, Look, Note};
use tiny_skia::*;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, LoadLibraryW};
use windows::Win32::System::Ole::{OleInitialize, RevokeDragDrop};
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Controls::RichEdit::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Невидимое окно, через которое с заметками говорит панель.
pub const CLASS: PCWSTR = w!("SmoothNotes");
const NOTE: PCWSTR = w!("SmoothNote");
pub const BYE: u32 = WM_APP + 1;
pub const NEW: u32 = WM_APP + 2;

const SAVE: usize = 1;
const RELOAD: usize = 2;
const DESK: usize = 3;

const ADD: usize = 10;
const PASTE: usize = 11;
const TOP: usize = 12;
const DELETE: usize = 13;
const HIDE: usize = 14;
const OPEN: usize = 20;
const COPY: usize = 21;
const REMOVE: usize = 22;
const COLORS: usize = 30;
const FONTS: usize = 40;
const TINTS: [PCWSTR; 6] = [w!("Стекло"), w!("Синяя"), w!("Зелёная"), w!("Фиолетовая"), w!("Янтарная"), w!("Розовая")];
const SIZES: [(u32, PCWSTR); 4] = [(85, w!("Мелкий")), (100, w!("Обычный")), (125, w!("Крупный")), (160, w!("Огромный"))];

const HEAD: f32 = 32.0;
const PAD: f32 = 12.0;
const HINT: &str = "Напишите что-нибудь\nили вставьте фото: Ctrl+V";

struct Card {
    win: HWND,
    edit: HWND,
    note: Note,
    k: f32,
    /// Уменьшенные фотографии, по одной на файл.
    shots: Vec<Pixmap>,
}
struct App {
    host: HWND,
    cards: Vec<Card>,
    /// Цвет обоев.
    hue: Color,
}
thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    static BUSY: Cell<bool> = const { Cell::new(false) };
}
/// Сообщения приходят и изнутри вызовов Windows, поэтому второй заход просто пропускается.
fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok()?.as_mut().map(f))
}
fn card<R>(h: HWND, f: impl FnOnce(&mut Card) -> R) -> Option<R> {
    with(|a| a.cards.iter_mut().find(|c| c.win == h).map(f)).flatten()
}

fn tint(n: usize, hue: Color) -> Color {
    let (h, s, l) = match n {
        1 => (218.0, 0.36, 0.17),
        2 => (152.0, 0.32, 0.14),
        3 => (266.0, 0.30, 0.18),
        4 => (36.0, 0.42, 0.15),
        5 => (342.0, 0.32, 0.17),
        _ => (hue.hsl().0, 0.18, 0.11),
    };
    Color::from_hsl(h, s, l)
}
fn bgr(c: Color) -> COLORREF {
    let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
    COLORREF(b(c.b) << 16 | b(c.g) << 8 | b(c.r))
}
fn hue() -> Color {
    let m = unsafe { MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY) };
    wallpaper_of(monitor(m).rcMonitor).0.and_then(|p| open(&p)).and_then(|i| accent(&image::imageops::thumbnail(&i, 96, 64))).unwrap_or(rgb(0x7aa2f7))
}
/// Уменьшенная копия: заметка маленькая, а снимки бывают огромными.
fn shot(p: &std::path::Path) -> Pixmap {
    let i = open(&p.to_string_lossy()).map(|i| {
        let k = (900.0 / i.width().max(i.height()) as f32).min(1.0);
        image::imageops::thumbnail(&i, ((i.width() as f32 * k) as u32).max(1), ((i.height() as f32 * k) as u32).max(1))
    });
    let i = i.unwrap_or_else(|| image::RgbaImage::from_pixel(4, 3, image::Rgba([90, 90, 100, 255])));
    let mut p = Pixmap::new(i.width(), i.height()).expect("не пустая");
    for (o, s) in p.pixels_mut().iter_mut().zip(i.pixels()) {
        *o = ColorU8::from_rgba(s[0], s[1], s[2], s[3]).premultiply();
    }
    p
}

impl Card {
    fn sizes(&self) -> Vec<(u32, u32)> {
        self.shots.iter().map(|s| (s.width(), s.height())).collect()
    }
    fn photos(&self, w: f32, h: f32) -> (f32, Vec<[f32; 4]>) {
        layout(w, h, self.k, &self.sizes())
    }
    fn draw(&self, w: u32, h: u32, back: Color) -> Option<Pixmap> {
        let k = self.k;
        let mut p = Pixmap::new(w, h)?;
        let (wf, hf) = (w as f32, h as f32);
        let whole = Rect::from_xywh(0.0, 0.0, wf, hf)?;
        p.fill_rect(whole, &paint(back), Transform::identity(), None);
        // Шапка чуть светлее: за неё заметку и таскают.
        p.fill_rect(Rect::from_xywh(0.0, 0.0, wf, HEAD * k)?, &paint(Color::WHITE.alpha(0.045)), Transform::identity(), None);
        let ink = paint(Color::WHITE.alpha(0.62));
        let [plus, dots] = buttons(wf, k);
        let (x, y, a) = (plus[0] + plus[2] / 2.0, plus[1] + plus[3] / 2.0, 5.5 * k);
        for (dx, dy) in [(a, 0.7 * k), (0.7 * k, a)] {
            p.fill_path(&rounded(x - dx, y - dy, dx * 2.0, dy * 2.0, 0.7 * k), &ink, FillRule::Winding, Transform::identity(), None);
        }
        let (x, y) = (dots[0] + dots[2] / 2.0, dots[1] + dots[3] / 2.0);
        for n in -1..=1 {
            p.fill_path(&PathBuilder::from_circle(x + n as f32 * 5.0 * k, y, 1.35 * k)?, &ink, FillRule::Winding, Transform::identity(), None);
        }
        for (r, s) in self.photos(wf, hf).1.iter().zip(&self.shots) {
            let z = (r[2] / s.width() as f32).max(r[3] / s.height() as f32);
            let (sw, sh) = (s.width() as f32 * z, s.height() as f32 * z);
            let at = Transform::from_row(z, 0.0, 0.0, z, r[0] + (r[2] - sw) / 2.0, r[1] + (r[3] - sh) / 2.0);
            let look = Paint { shader: Pattern::new(s.as_ref(), SpreadMode::Pad, FilterQuality::Bilinear, 1.0, at), anti_alias: true, ..Default::default() };
            p.fill_path(&rounded(r[0], r[1], r[2], r[3], 9.0 * k), &look, FillRule::Winding, Transform::identity(), None);
        }
        // Не поместившиеся считаем на последней.
        if let Some(r) = self.photos(wf, hf).1.last().filter(|_| self.hidden(wf, hf) > 0) {
            p.fill_path(&rounded(r[0], r[1], r[2], r[3], 9.0 * k), &paint(Color::BLACK.alpha(0.55)), FillRule::Winding, Transform::identity(), None);
        }
        Some(p)
    }
    fn hidden(&self, w: f32, h: f32) -> usize {
        self.shots.len() - self.photos(w, h).1.len()
    }
}
fn buttons(w: f32, k: f32) -> [[f32; 4]; 2] {
    [[w - 64.0 * k, 3.0 * k, 28.0 * k, 26.0 * k], [w - 34.0 * k, 3.0 * k, 28.0 * k, 26.0 * k]]
}
fn inside(r: &[f32; 4], x: i32, y: i32) -> bool {
    let (x, y) = (x as f32, y as f32);
    x >= r[0] && y >= r[1] && x < r[0] + r[2] && y < r[1] + r[3]
}
fn client(h: HWND) -> (f32, f32) {
    let r = place(h);
    ((r.right - r.left) as f32, (r.bottom - r.top) as f32)
}
fn font(px: f32, weight: i32) -> HFONT {
    unsafe { CreateFontW(-px as i32, 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, w!("Segoe UI")) }
}
fn words(dc: HDC, s: &str, r: RECT, px: f32, c: Color, how: DRAW_TEXT_FORMAT) {
    unsafe {
        let f = font(px, 400);
        let old = SelectObject(dc, f.into());
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, bgr(c));
        let mut t: Vec<u16> = s.encode_utf16().collect();
        let mut r = r;
        DrawTextW(dc, &mut t, &mut r, how);
        SelectObject(dc, old);
        let _ = DeleteObject(f.into());
    }
}

fn show(h: HWND) {
    unsafe {
        let mut ps = PAINTSTRUCT::default();
        let dc = BeginPaint(h, &mut ps);
        let (w, hh) = client(h);
        let done = with(|a| {
            let c = a.cards.iter().find(|c| c.win == h)?;
            let p = c.draw(w as u32, hh as u32, tint(c.note.look.color, a.hue))?;
            let last = c.photos(w, hh).1.last().copied().zip(Some(c.hidden(w, hh)).filter(|n| *n > 0));
            Some((p, last, c.k))
        })
        .flatten();
        if let Some((p, last, k)) = done {
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: p.width() as i32, biHeight: -(p.height() as i32), biPlanes: 1, biBitCount: 32, ..Default::default() },
                ..Default::default()
            };
            let bits: Vec<u8> = p.data().as_chunks::<4>().0.iter().flat_map(|c| [c[2], c[1], c[0], 255]).collect();
            SetDIBitsToDevice(dc, 0, 0, p.width(), p.height(), 0, 0, 0, p.height(), bits.as_ptr() as _, &info, DIB_RGB_COLORS);
            if let Some((r, n)) = last {
                let r = RECT { left: r[0] as i32, top: r[1] as i32, right: (r[0] + r[2]) as i32, bottom: (r[1] + r[3]) as i32 };
                words(dc, &format!("+{n}"), r, 17.0 * k, Color::WHITE, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
            }
        }
        let _ = EndPaint(h, &ps);
    }
}

/// Поле с текстом занимает всё, что осталось от шапки и фотографий.
fn arrange(h: HWND) {
    let (w, hh) = client(h);
    let Some((edit, k, below)) = card(h, |c| (c.edit, c.k, c.photos(w, hh).0)) else { return };
    let (x, y) = (PAD * k, (HEAD + 8.0) * k);
    let space = if below > 0.0 { below + 6.0 * k } else { PAD * k };
    unsafe {
        let _ = SetWindowPos(edit, None, x as i32, y as i32, (w - 2.0 * x).max(10.0) as i32, (hh - y - space).max(10.0) as i32, SWP_NOZORDER | SWP_NOACTIVATE);
        let _ = InvalidateRect(Some(h), None, false);
        let _ = InvalidateRect(Some(edit), None, true);
    }
}
/// Цвет, буквы, слой: всё, что меняется из меню.
fn dress(h: HWND) {
    let Some(Some((edit, look, back))) = with(|a| {
        let hue = a.hue;
        a.cards.iter().find(|c| c.win == h).map(|c| (c.edit, c.note.look, tint(c.note.look.color, hue)))
    }) else {
        return;
    };
    unsafe {
        const EM_SETBKGNDCOLOR: u32 = WM_USER + 67;
        SendMessageW(edit, EM_SETBKGNDCOLOR, Some(WPARAM(0)), Some(LPARAM(bgr(back).0 as isize)));
        let mut f = CHARFORMAT2W::default();
        f.Base.cbSize = size_of::<CHARFORMAT2W>() as u32;
        f.Base.dwMask = CFM_COLOR | CFM_SIZE | CFM_FACE | CFM_BOLD;
        // В двадцатых долях пункта.
        f.Base.yHeight = (210 * look.font / 100) as i32;
        f.Base.crTextColor = bgr(rgb(0xf2f2f5));
        for (o, c) in f.Base.szFaceName.iter_mut().zip("Segoe UI".encode_utf16()) {
            *o = c;
        }
        SendMessageW(edit, EM_SETCHARFORMAT, Some(WPARAM(SCF_ALL as usize)), Some(LPARAM(&f as *const _ as isize)));
        SendMessageW(edit, EM_SETCHARFORMAT, Some(WPARAM(0)), Some(LPARAM(&f as *const _ as isize)));
        let set = |what: DWMWINDOWATTRIBUTE, v: u32| {
            let _ = DwmSetWindowAttribute(h, what, &v as *const u32 as _, 4);
        };
        set(DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND.0 as u32);
        set(DWMWA_BORDER_COLOR, bgr(back.mix(Color::WHITE, 0.14)).0);
        let _ = SetWindowPos(h, Some(if look.top { HWND_TOPMOST } else { HWND_NOTOPMOST }), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        let _ = InvalidateRect(Some(h), None, true);
        let _ = InvalidateRect(Some(edit), None, true);
    }
}
/// Обратно на рабочий стол: над плитками, под остальными окнами.
fn lower(h: HWND) {
    if card(h, |c| c.note.look.top) != Some(false) {
        return;
    }
    unsafe {
        let (mut w, mut before) = (GetTopWindow(None).unwrap_or_default(), None);
        for _ in 0..4000 {
            if w.is_invalid() {
                break;
            }
            if class_of(w) == "SmoothDeskTile" || is_desktop(w) {
                let _ = SetWindowPos(h, Some(before.unwrap_or(HWND_TOP)), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                return;
            }
            if w != h {
                before = Some(w);
            }
            w = GetWindow(w, GW_HWNDNEXT).unwrap_or_default();
        }
        let _ = SetWindowPos(h, Some(HWND_BOTTOM), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }
}

fn text_of(edit: HWND) -> String {
    unsafe {
        let mut b = vec![0u16; GetWindowTextLengthW(edit).max(0) as usize + 1];
        let n = GetWindowTextW(edit, &mut b).max(0) as usize;
        String::from_utf16_lossy(&b[..n])
    }
}
fn save_text(h: HWND) {
    let Some(edit) = card(h, |c| c.edit) else { return };
    let text = text_of(edit);
    card(h, |c| {
        if c.note.text != text {
            c.note.text = text;
            let _ = c.note.save_text();
        }
    });
}
fn save_look(h: HWND) {
    let r = place(h);
    card(h, |c| {
        c.note.look.at = Some((r.left, r.top));
        c.note.look.size = Some((r.right - r.left, r.bottom - r.top));
        let _ = c.note.save_look();
    });
}

fn put_photos(h: HWND, all: Vec<clip::Photo>) {
    let Some(old) = card(h, |c| {
        let old = c.photos(client(h).0, client(h).1).0;
        for (b, kind) in &all {
            if c.note.add(b, kind).is_ok() {
                if let Some(p) = c.note.photos.last() {
                    c.shots.push(shot(p));
                }
            }
        }
        old
    }) else {
        return;
    };
    // Первой фотографии нужно место: заметка подрастает, чтобы текст не сжался в полоску.
    let (w, hh) = client(h);
    if let (true, Some(k)) = (old == 0.0 && !all.is_empty(), card(h, |c| c.k)) {
        let r = place(h);
        let a = unsafe { monitor(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST)).rcWork };
        let more = ((hh + 130.0 * k) as i32).min(a.bottom - r.top - (8.0 * k) as i32);
        if more > hh as i32 {
            unsafe {
                let _ = SetWindowPos(h, None, 0, 0, w as i32, more, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
            }
            save_look(h);
        }
    }
    arrange(h);
}
fn to_bin(p: &std::path::Path) {
    // Список имён заканчивается двумя нулями.
    let from: Vec<u16> = p.to_string_lossy().encode_utf16().chain([0, 0]).collect();
    let mut o = SHFILEOPSTRUCTW { wFunc: FO_DELETE, pFrom: PCWSTR(from.as_ptr()), fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT | FOF_NOERRORUI).0 as u16, ..Default::default() };
    unsafe {
        SHFileOperationW(&mut o);
    }
}
fn delete(h: HWND) {
    save_text(h);
    let Some((empty, dir)) = card(h, |c| (c.note.empty(), c.note.dir.clone())) else { return };
    BUSY.set(true);
    let sure = empty || unsafe { MessageBoxW(Some(h), w!("Удалить заметку? Она попадёт в корзину вместе с фотографиями."), w!("Заметки"), MB_YESNO | MB_ICONQUESTION) } == IDYES;
    BUSY.set(false);
    if !sure {
        return;
    }
    // Сначала из списка: закрываясь, окно ничего больше не должно записать.
    with(|a| a.cards.retain(|c| c.win != h));
    unsafe {
        let _ = DestroyWindow(h);
    }
    if empty {
        let _ = std::fs::remove_dir_all(&dir);
    } else {
        to_bin(&dir);
    }
}

fn menu(h: HWND, photo: Option<usize>) {
    let Some(look) = card(h, |c| c.note.look) else { return };
    unsafe {
        let (Ok(m), Ok(tints), Ok(sizes)) = (CreatePopupMenu(), CreatePopupMenu(), CreatePopupMenu()) else { return };
        let check = |on: bool| MF_STRING | if on { MF_CHECKED } else { MF_UNCHECKED };
        if photo.is_some() {
            for (id, s) in [(OPEN, w!("Открыть фото")), (COPY, w!("Копировать фото")), (REMOVE, w!("Удалить фото"))] {
                let _ = AppendMenuW(m, MF_STRING, id, s);
            }
        } else {
            let _ = AppendMenuW(m, MF_STRING, ADD, w!("Новая заметка\tCtrl+N"));
            let _ = AppendMenuW(m, if clip::photo_waits() { MF_STRING } else { MF_GRAYED }, PASTE, w!("Вставить фото\tCtrl+V"));
            let _ = AppendMenuW(m, MF_SEPARATOR, 0, None);
            for (n, s) in TINTS.into_iter().enumerate() {
                let _ = AppendMenuW(tints, check(n == look.color), COLORS + n, s);
            }
            for (n, (v, s)) in SIZES.into_iter().enumerate() {
                let _ = AppendMenuW(sizes, check(v == look.font), FONTS + n, s);
            }
            let _ = AppendMenuW(m, MF_POPUP, tints.0 as usize, w!("Цвет"));
            let _ = AppendMenuW(m, MF_POPUP, sizes.0 as usize, w!("Размер текста"));
            let _ = AppendMenuW(m, check(look.top), TOP, w!("Поверх всех окон"));
            let _ = AppendMenuW(m, MF_SEPARATOR, 0, None);
            let _ = AppendMenuW(m, MF_STRING, DELETE, w!("Удалить заметку"));
            let _ = AppendMenuW(m, MF_STRING, HIDE, w!("Скрыть все заметки"));
        }
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        let _ = SetForegroundWindow(h);
        BUSY.set(true);
        let id = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY, p.x, p.y, None, h, None).0 as usize;
        BUSY.set(false);
        let _ = DestroyMenu(m);
        if photo.is_some() {
            let _ = DestroyMenu(tints);
            let _ = DestroyMenu(sizes);
        }
        choose(h, id, photo);
    }
}
fn choose(h: HWND, id: usize, photo: Option<usize>) {
    let file = photo.and_then(|n| card(h, |c| c.note.photos.get(n).cloned()).flatten());
    match (id, file) {
        (OPEN, Some(f)) => open_photo(h, &f),
        (COPY, Some(f)) => {
            clip::copy(h, &f);
        }
        (REMOVE, Some(f)) => {
            card(h, |c| {
                if let Some(n) = c.note.photos.iter().position(|p| *p == f) {
                    c.note.photos.remove(n);
                    c.shots.remove(n);
                }
            });
            to_bin(&f);
            arrange(h);
        }
        (ADD, _) => add(true),
        (PASTE, _) => put_photos(h, clip::photos(h)),
        (DELETE, _) => delete(h),
        (HIDE, _) => {
            crate::BY_USER.store(true, std::sync::atomic::Ordering::Relaxed);
            leave();
        }
        (TOP | COLORS.., _) => {
            card(h, |c| {
                let l = &mut c.note.look;
                match id {
                    TOP => l.top ^= true,
                    _ if id >= FONTS => l.font = SIZES.get(id - FONTS).map_or(l.font, |s| s.0),
                    _ => l.color = id - COLORS,
                }
            });
            dress(h);
            save_look(h);
        }
        _ => {}
    }
}
fn open_photo(h: HWND, f: &std::path::Path) {
    unsafe {
        ShellExecuteW(Some(h), w!("open"), &HSTRING::from(f.as_os_str()), None, None, SW_SHOWNORMAL);
    }
}
fn photo_at(h: HWND, x: i32, y: i32) -> Option<usize> {
    let (w, hh) = client(h);
    card(h, |c| c.photos(w, hh).1.iter().position(|r| inside(r, x, y))).flatten()
}

/// Новая заметка; пустая, если такая уже есть, подойдёт и сама.
fn add(focus: bool) {
    let wins: Vec<HWND> = with(|a| a.cards.iter().map(|c| c.win).collect()).unwrap_or_default();
    wins.iter().for_each(|h| save_text(*h));
    let free = with(|a| a.cards.iter().rev().find(|c| c.note.empty()).map(|c| c.win)).flatten();
    let h = free.or_else(|| {
        let root = store::root()?;
        // Рядом с последней и того же цвета.
        let last = with(|a| a.cards.last().map(|c| (c.win, c.note.look, c.k))).flatten();
        let look = last.map_or(Look::default(), |(h, l, k)| {
            let (r, d) = (place(h), (30.0 * k) as i32);
            Look { at: Some((r.left - d, r.top + d)), size: None, top: false, ..l }
        });
        stand(Note::new(&root, look).ok()?)
    });
    if let (true, Some(h)) = (focus, h) {
        unsafe {
            let _ = SetWindowPos(h, Some(HWND_TOP), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
            let _ = SetForegroundWindow(h);
        }
    }
}
/// Окно для заметки.
fn stand(note: Note) -> Option<HWND> {
    unsafe {
        let hi = GetModuleHandleW(None).ok()?;
        let near = note.look.at.map_or(POINT::default(), |(x, y)| POINT { x: x + 40, y: y + 20 });
        let m = MonitorFromPoint(near, if note.look.at.is_some() { MONITOR_DEFAULTTONEAREST } else { MONITOR_DEFAULTTOPRIMARY });
        let (a, k) = (monitor(m).rcWork, scale_of(m));
        let (w, h) = note.look.size.unwrap_or(((280.0 * k) as i32, (220.0 * k) as i32));
        // В первый раз — справа, под часами. Экран мог и уменьшиться.
        let (x, y) = note.look.at.unwrap_or((a.right - w - (28.0 * k) as i32, a.top + (250.0 * k) as i32));
        let (x, y) = (x.min(a.right - w).max(a.left), y.min(a.bottom - h).max(a.top));
        let win = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_ACCEPTFILES, NOTE, w!("Заметка"), WS_POPUP | WS_CLIPCHILDREN, x, y, w, h, None, None, Some(hi.into()), None).ok()?;
        let style = WINDOW_STYLE(WS_CHILD.0 | WS_VISIBLE.0 | (ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN | ES_NOHIDESEL) as u32);
        let edit = CreateWindowExW(Default::default(), w!("RICHEDIT50W"), w!(""), style, 0, 0, 10, 10, Some(win), None, Some(hi.into()), None).ok()?;
        SendMessageW(edit, EM_SETTEXTMODE, Some(WPARAM((TM_PLAINTEXT.0 | TM_MULTILEVELUNDO.0) as usize)), Some(LPARAM(0)));
        SendMessageW(edit, EM_EXLIMITTEXT, Some(WPARAM(0)), Some(LPARAM(4_000_000)));
        let _ = SetWindowTextW(edit, &HSTRING::from(&note.text));
        let _ = SetWindowSubclass(edit, Some(typing), 1, 0);
        // Иначе поле принимало бы файлы само и ничего с ними не делало.
        let _ = RevokeDragDrop(edit);
        let shots = note.photos.iter().map(|p| shot(p)).collect();
        with(|a| a.cards.push(Card { win, edit, note, k, shots }));
        dress(win);
        SendMessageW(edit, EM_EMPTYUNDOBUFFER, None, None);
        // Только теперь: своё же заполнение правкой не считается.
        SendMessageW(edit, EM_SETEVENTMASK, Some(WPARAM(0)), Some(LPARAM(ENM_CHANGE as isize)));
        arrange(win);
        let _ = ShowWindow(win, SW_SHOWNOACTIVATE);
        lower(win);
        Some(win)
    }
}
const EM_EMPTYUNDOBUFFER: u32 = 0xCD;
const EM_LINESCROLL: u32 = 0xB6;

fn leave() {
    let wins: Vec<HWND> = with(|a| a.cards.iter().map(|c| c.win).collect()).unwrap_or_default();
    for h in &wins {
        save_text(*h);
    }
    with(|a| a.cards.clear());
    for h in wins {
        unsafe {
            let _ = DestroyWindow(h);
        }
    }
    unsafe { PostQuitMessage(0) }
}

/// Поле с текстом: фотографии, подсказка и клавиши, которых оно само не знает.
unsafe extern "system" fn typing(e: HWND, m: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
    unsafe {
        let h = GetParent(e).unwrap_or_default();
        let ctrl = GetKeyState(VK_CONTROL.0 as i32) < 0 && GetKeyState(VK_MENU.0 as i32) >= 0;
        let shift = GetKeyState(VK_SHIFT.0 as i32) < 0;
        match m {
            WM_KEYDOWN if (ctrl && w.0 == VK_V.0 as usize || shift && w.0 == VK_INSERT.0 as usize) && clip::photo_waits() => {
                put_photos(h, clip::photos(h));
                return LRESULT(0);
            }
            WM_PASTE if clip::photo_waits() => {
                put_photos(h, clip::photos(h));
                return LRESULT(0);
            }
            WM_KEYDOWN if ctrl && w.0 == VK_N.0 as usize => {
                add(true);
                return LRESULT(0);
            }
            // Следы тех же нажатий: поле приняло бы их за команды.
            WM_CHAR if w.0 == 0x0E || w.0 == 0x16 && clip::photo_waits() => return LRESULT(0),
            WM_MOUSEWHEEL => {
                let lines = -((w.0 >> 16) as i16 as i32) * 3 / 120;
                SendMessageW(e, EM_LINESCROLL, Some(WPARAM(0)), Some(LPARAM(lines as isize)));
                return LRESULT(0);
            }
            WM_RBUTTONUP => {
                edit_menu(e, h);
                return LRESULT(0);
            }
            WM_PAINT => {
                let r = DefSubclassProc(e, m, w, l);
                if GetWindowTextLengthW(e) == 0 {
                    if let Some((k, f)) = card(h, |c| (c.k, c.note.look.font)) {
                        let dc = GetDC(Some(e));
                        let mut b = RECT::default();
                        let _ = GetClientRect(e, &mut b);
                        b.left += (2.0 * k) as i32;
                        words(dc, HINT, b, 14.0 * k * f as f32 / 100.0, Color { r: 0.56, g: 0.56, b: 0.6, a: 1.0 }, DT_LEFT | DT_WORDBREAK | DT_NOPREFIX);
                        ReleaseDC(Some(e), dc);
                    }
                }
                return r;
            }
            _ => {}
        }
        DefSubclassProc(e, m, w, l)
    }
}
fn edit_menu(e: HWND, h: HWND) {
    unsafe {
        let Ok(m) = CreatePopupMenu() else { return };
        let mut sel = CHARRANGE::default();
        SendMessageW(e, EM_EXGETSEL, None, Some(LPARAM(&mut sel as *mut _ as isize)));
        let some = |on: bool| if on { MF_STRING } else { MF_GRAYED };
        let chosen = sel.cpMax != sel.cpMin;
        const EM_CANPASTE: u32 = WM_USER + 50;
        const EM_CANUNDO: u32 = 0xC6;
        let photo = clip::photo_waits();
        let text = SendMessageW(e, EM_CANPASTE, None, None).0 != 0;
        for (id, on, s) in [
            (1, SendMessageW(e, EM_CANUNDO, None, None).0 != 0, w!("Отменить\tCtrl+Z")),
            (0, true, w!("")),
            (2, chosen, w!("Вырезать\tCtrl+X")),
            (3, chosen, w!("Копировать\tCtrl+C")),
            (4, photo || text, if photo { w!("Вставить фото\tCtrl+V") } else { w!("Вставить\tCtrl+V") }),
            (0, true, w!("")),
            (5, true, w!("Выделить всё\tCtrl+A")),
        ] {
            let _ = if id == 0 { AppendMenuW(m, MF_SEPARATOR, 0, None) } else { AppendMenuW(m, some(on), id, s) };
        }
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        BUSY.set(true);
        let id = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY, p.x, p.y, None, h, None).0;
        BUSY.set(false);
        let _ = DestroyMenu(m);
        match id {
            1 => SendMessageW(e, WM_UNDO, None, None),
            2 => SendMessageW(e, WM_CUT, None, None),
            3 => SendMessageW(e, WM_COPY, None, None),
            4 => SendMessageW(e, WM_PASTE, None, None),
            5 => {
                let all = CHARRANGE { cpMin: 0, cpMax: -1 };
                SendMessageW(e, EM_EXSETSEL, None, Some(LPARAM(&all as *const _ as isize)))
            }
            _ => LRESULT(0),
        };
    }
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let (x, y) = ((l.0 & 0xffff) as i16 as i32, (l.0 >> 16 & 0xffff) as i16 as i32);
    unsafe {
        match m {
            WM_PAINT => show(h),
            WM_ERASEBKGND => return LRESULT(1),
            WM_SIZE => arrange(h),
            WM_GETMINMAXINFO => {
                let k = GetDpiForWindow(h).max(96) as f32 / 96.0;
                (*(l.0 as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: (170.0 * k) as i32, y: (120.0 * k) as i32 };
            }
            WM_NCHITTEST => {
                let r = place(h);
                let k = card(h, |c| c.k).unwrap_or(1.0);
                let e = (7.0 * k) as i32;
                let (left, right, top, low) = (x < r.left + e, x >= r.right - e, y < r.top + e, y >= r.bottom - e);
                let hit = match (left, right, top, low) {
                    (true, _, true, _) => HTTOPLEFT,
                    (_, true, true, _) => HTTOPRIGHT,
                    (true, _, _, true) => HTBOTTOMLEFT,
                    (_, true, _, true) => HTBOTTOMRIGHT,
                    (true, ..) => HTLEFT,
                    (_, true, ..) => HTRIGHT,
                    (_, _, true, _) => HTTOP,
                    (_, _, _, true) => HTBOTTOM,
                    _ => {
                        let (cx, cy) = (x - r.left, y - r.top);
                        let on = buttons(client(h).0, k).iter().any(|b| inside(b, cx, cy));
                        if cy < (HEAD * k) as i32 && !on { HTCAPTION } else { HTCLIENT }
                    }
                };
                return LRESULT(hit as isize);
            }
            // Двойной щелчок по шапке развернул бы заметку во весь экран.
            WM_NCLBUTTONDBLCLK => {}
            WM_NCRBUTTONUP => menu(h, None),
            WM_LBUTTONUP => {
                let k = card(h, |c| c.k).unwrap_or(1.0);
                let [plus, dots] = buttons(client(h).0, k);
                if inside(&plus, x, y) {
                    add(true);
                } else if inside(&dots, x, y) {
                    menu(h, None);
                } else if let Some(f) = photo_at(h, x, y).and_then(|n| card(h, |c| c.note.photos.get(n).cloned()).flatten()) {
                    open_photo(h, &f);
                }
            }
            WM_RBUTTONUP => menu(h, photo_at(h, x, y)),
            WM_DROPFILES => {
                let d = HDROP(w.0 as _);
                let all = clip::files(d);
                DragFinish(d);
                put_photos(h, clip::from_files(all));
            }
            WM_EXITSIZEMOVE => save_look(h),
            WM_ACTIVATE => {
                if w.0 & 0xffff == WA_INACTIVE as usize {
                    save_text(h);
                    if !BUSY.get() {
                        lower(h);
                    }
                } else if let Some(e) = card(h, |c| c.edit) {
                    let _ = SetFocus(Some(e));
                }
            }
            WM_SETFOCUS => {
                if let Some(e) = card(h, |c| c.edit) {
                    let _ = SetFocus(Some(e));
                }
            }
            WM_COMMAND if (w.0 >> 16) as u32 == EN_CHANGE => {
                // Подсказка занимает две строки, а поле перерисовало бы одну.
                let e = HWND(l.0 as _);
                if GetWindowTextLengthW(e) <= 1 {
                    let _ = InvalidateRect(Some(e), None, true);
                }
                SetTimer(Some(h), SAVE, 600, None);
            }
            WM_TIMER if w.0 == SAVE => {
                let _ = KillTimer(Some(h), SAVE);
                save_text(h);
            }
            WM_DPICHANGED => {
                let r = *(l.0 as *const RECT);
                card(h, |c| c.k = (w.0 & 0xffff) as f32 / 96.0);
                let _ = SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                arrange(h);
            }
            WM_ENDSESSION => save_text(h),
            // Alt+F4 не должен убрать заметку.
            WM_CLOSE => {}
            _ => return DefWindowProcW(h, m, w, l),
        }
        LRESULT(0)
    }
}
unsafe extern "system" fn host(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match m {
            BYE => leave(),
            NEW => add(true),
            WM_SETTINGCHANGE | WM_DISPLAYCHANGE => {
                SetTimer(Some(h), RELOAD, 900, None);
            }
            WM_TIMER if w.0 == RELOAD => {
                let _ = KillTimer(Some(h), RELOAD);
                let new = hue();
                let wins = with(|a| {
                    a.hue = new;
                    a.cards.iter().map(|c| c.win).collect::<Vec<_>>()
                });
                wins.into_iter().flatten().for_each(dress);
            }
            WM_TIMER if w.0 == DESK => {
                let _ = KillTimer(Some(h), DESK);
                raise();
            }
            WM_CLOSE => {}
            _ => return DefWindowProcW(h, m, w, l),
        }
        LRESULT(0)
    }
}
/// Win+D поднимает рабочий стол над окнами, и заметки поднимаются вместе с ним.
fn raise() {
    let wins: Vec<HWND> = with(|a| a.cards.iter().map(|c| c.win).collect()).unwrap_or_default();
    wins.into_iter().for_each(above_desktop);
}
unsafe extern "system" fn front_changed(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    raise();
    if let Some(h) = with(|a| a.host) {
        // Порядок окон меняется и после этого события.
        unsafe {
            SetTimer(Some(h), DESK, 200, None);
        }
    }
}

pub fn run() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = OleInitialize(None);
        let (Ok(hi), Ok(_), Some(root)) = (GetModuleHandleW(None), LoadLibraryW(w!("Msftedit.dll")), store::root()) else { return };
        for (name, f) in [(CLASS, host as unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT), (NOTE, proc)] {
            let c = WNDCLASSW { style: CS_DBLCLKS, lpfnWndProc: Some(f), hInstance: hi.into(), lpszClassName: name, hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), ..Default::default() };
            RegisterClassW(&c);
        }
        let Ok(h) = CreateWindowExW(WS_EX_TOOLWINDOW, CLASS, w!("Заметки"), WS_POPUP, 0, 0, 0, 0, None, None, Some(hi.into()), None) else { return };
        let first = !root.exists();
        APP.set(Some(App { host: h, cards: vec![], hue: hue() }));
        for n in store::list(&root) {
            stand(n);
        }
        if first {
            add(false);
        }
        let hook = SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(front_changed), 0, 0, WINEVENT_OUTOFCONTEXT);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        let _ = UnhookWinEvent(hook);
        let _ = DestroyWindow(h);
        APP.set(None);
    }
}
