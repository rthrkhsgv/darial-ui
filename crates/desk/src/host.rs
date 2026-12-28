//! Окно стеклянного виджета на рабочем столе. Виджет только рисует и отвечает на мышь, всё, что про Windows, — здесь.
use crate::clock::above_desktop;
use crate::ink::Ink;
use crate::say::{self, tr};
use crate::sheet::Frost;
use crate::win::*;
use smooth_shapes::color::Color;
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use tiny_skia::Pixmap;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Controls::{EM_SETCUEBANNER, EM_SETSEL, WM_MOUSELEAVE};
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::*;

pub const BYE: u32 = WM_APP + 1;
/// Панель что-то поменяла: перечитать своё.
pub const FRESH: u32 = WM_APP + 2;
const DONE: u32 = WM_APP + 3;
/// Метка текста, который присылает панель.
pub const TOLD: usize = 0x5744_4c54;
const FIELD: PCWSTR = w!("SmoothField");
/// Таймеры самого окна; у виджетов номера меньше.
const RELOAD: usize = 1000;
const DESK: usize = 1001;
const LAG: usize = 1002;
/// Общие пункты меню.
const LOCK: usize = 9001;
const REMOVE: usize = 9002;
const SIZE: usize = 9010;
const SIZES: [(u32, &str); 5] = [(70, "Tiny"), (85, "Small"), (100, "Normal"), (125, "Large"), (150, "Huge")];

/// Поле ввода поверх нарисованного.
pub struct Field {
    pub id: usize,
    /// Где оно внутри виджета, при масштабе 1.
    pub at: [f32; 4],
    pub text: String,
    pub hint: String,
    pub size: f32,
    pub back: Color,
    pub ink: Color,
}
#[derive(Clone, Default)]
pub struct Item {
    pub id: usize,
    pub text: String,
    pub on: bool,
    pub grey: bool,
    pub sub: Vec<Item>,
}
impl Item {
    pub fn new(id: usize, text: impl Into<String>) -> Item {
        Item { id, text: text.into(), ..Default::default() }
    }
    pub fn check(id: usize, text: impl Into<String>, on: bool) -> Item {
        Item { on, ..Item::new(id, text) }
    }
    pub fn line() -> Item {
        Item::default()
    }
    pub fn more(text: impl Into<String>, sub: Vec<Item>) -> Item {
        Item { sub, ..Item::new(0, text) }
    }
}
type Job = Box<dyn FnOnce() -> Box<dyn Any + Send> + Send>;
enum Wish {
    Redraw,
    Resize,
    Timer(usize, Option<u32>),
    Field(Option<Field>),
    Job(Job),
    Open(Spec),
    Close,
}
/// Чего виджет хочет от окна. Всё исполняется, когда он закончил отвечать.
#[derive(Default)]
pub struct Cx(Vec<Wish>);
impl Cx {
    pub fn redraw(&mut self) {
        self.0.push(Wish::Redraw);
    }
    pub fn resize(&mut self) {
        self.0.push(Wish::Resize);
    }
    pub fn timer(&mut self, id: usize, ms: Option<u32>) {
        self.0.push(Wish::Timer(id, ms));
    }
    pub fn field(&mut self, f: Option<Field>) {
        self.0.push(Wish::Field(f));
    }
    /// Сделать в стороне; ответ придёт в `got`.
    pub fn job<T: Any + Send>(&mut self, f: impl FnOnce() -> T + Send + 'static) {
        self.0.push(Wish::Job(Box::new(move || Box::new(f()))));
    }
    pub fn open(&mut self, s: Spec) {
        self.0.push(Wish::Open(s));
    }
    pub fn close(&mut self) {
        self.0.push(Wish::Close);
    }
}

/// Все координаты — при масштабе 1, от левого верхнего угла окна.
pub trait Widget {
    fn size(&self) -> (f32, f32);
    /// Стекло под всем окном: сменились место, размер или обои.
    fn glass(&mut self, f: Frost);
    fn draw(&mut self) -> Pixmap;
    fn start(&mut self, _: &mut Cx) {}
    /// Нажали. `false` — виджету это место не нужно, за него двигают окно.
    fn press(&mut self, _x: f32, _y: f32, _: &mut Cx) -> bool {
        false
    }
    fn drag(&mut self, _x: f32, _y: f32, _: &mut Cx) {}
    fn release(&mut self, _x: f32, _y: f32, _: &mut Cx) {}
    /// Щёлкнули по месту, за которое двигают окно, но не сдвинули его.
    fn tap(&mut self, _x: f32, _y: f32, _: &mut Cx) {}
    fn over(&mut self, _at: Option<(f32, f32)>, _: &mut Cx) {}
    fn wheel(&mut self, _n: f32, _x: f32, _y: f32, _: &mut Cx) {}
    fn timer(&mut self, _id: usize, _: &mut Cx) {}
    fn typed(&mut self, _id: usize, _s: &str, _: &mut Cx) {}
    fn enter(&mut self, _id: usize, _s: &str, _: &mut Cx) {}
    /// Стрелки в поле ввода.
    fn arrow(&mut self, _id: usize, _down: bool, _: &mut Cx) {}
    /// Поле закрылось: щёлкнули мимо или нажали Esc.
    fn left(&mut self, _id: usize, _s: &str, _: &mut Cx) {}
    fn got(&mut self, _: Box<dyn Any + Send>, _: &mut Cx) {}
    fn menu(&mut self, _x: f32, _y: f32) -> Vec<Item> {
        vec![]
    }
    fn chose(&mut self, _id: usize, _: &mut Cx) {}
    /// Началась игра или кончилась. Окно на это время спрятано.
    fn rest(&mut self, _on: bool, _: &mut Cx) {}
    /// Панель прислала текст.
    fn told(&mut self, _: &str, _: &mut Cx) {}
    /// Панель просит перечитать или сменилось время.
    fn fresh(&mut self, _: &mut Cx) {}
}
/// Окно, которое надо открыть.
pub struct Spec {
    pub class: PCWSTR,
    pub title: &'static str,
    /// Имя файла, где помнится место; без него окно не двигают и оно поверх всех.
    pub file: Option<&'static str>,
    pub remove: &'static str,
    /// Где встать в первый раз: отступ от правого и верхнего края экрана.
    pub first: (f32, f32),
    pub widget: Box<dyn Widget>,
}

#[derive(Clone, Copy, PartialEq)]
struct Spot {
    at: Option<(i32, i32)>,
    size: u32,
    locked: bool,
}
struct Host {
    h: HWND,
    w: Box<dyn Widget>,
    spec: (Option<&'static str>, &'static str),
    spot: Spot,
    wall: Option<Wall>,
    /// Окно двигают: где схватили.
    grab: Option<(i32, i32)>,
    own: bool,
    inside: bool,
    /// Где нажали и сдвинули ли с тех пор окно.
    down: Option<(i32, i32)>,
    moved: bool,
    /// Когда стекло рисовали на ходу и сколько после этого подождать.
    cut_at: Option<(std::time::Instant, std::time::Duration)>,
    /// Спрятано на время игры.
    rests: bool,
}
thread_local! {
    static ALL: RefCell<Vec<(isize, Option<Host>)>> = const { RefCell::new(vec![]) };
    static ENTRY: Cell<Option<(isize, isize, usize)>> = const { Cell::new(None) };
    static LOOK: Cell<(COLORREF, COLORREF)> = const { Cell::new((COLORREF(0), COLORREF(0))) };
}
fn id(h: HWND) -> isize {
    h.0 as isize
}
fn hwnd(h: isize) -> HWND {
    HWND(h as _)
}
/// На время работы хозяин вынут из списка: вложенный вызов его просто не найдёт.
fn with<R>(h: HWND, f: impl FnOnce(&mut Host) -> R) -> Option<R> {
    let mut me = ALL.with(|a| a.borrow_mut().iter_mut().find(|x| x.0 == id(h)).and_then(|x| x.1.take()))?;
    let r = f(&mut me);
    ALL.with(|a| {
        if let Some(x) = a.borrow_mut().iter_mut().find(|x| x.0 == id(h)) {
            x.1 = Some(me);
        }
    });
    Some(r)
}
/// Спросить виджет и исполнить то, чего он захотел.
fn ask<R>(h: HWND, f: impl FnOnce(&mut dyn Widget, &mut Cx) -> R) -> Option<R> {
    let mut cx = Cx::default();
    let r = with(h, |a| f(&mut *a.w, &mut cx));
    obey(h, cx);
    r
}
fn obey(h: HWND, cx: Cx) {
    let (mut redraw, mut resize) = (false, false);
    let mut rest = vec![];
    for w in cx.0 {
        match w {
            Wish::Redraw => redraw = true,
            Wish::Resize => resize = true,
            w => rest.push(w),
        }
    }
    if resize {
        settle(h, false);
    } else if redraw {
        with(h, |a| {
            if !a.rests {
                put(h, &a.w.draw());
            }
        });
    }
    for w in rest {
        unsafe {
            match w {
                Wish::Timer(n, Some(ms)) => {
                    SetTimer(Some(h), n, ms.max(1), None);
                }
                Wish::Timer(n, None) => {
                    let _ = KillTimer(Some(h), n);
                }
                Wish::Field(Some(f)) => field(h, f),
                Wish::Field(None) => close_field(),
                Wish::Job(j) => {
                    let to = id(h);
                    std::thread::spawn(move || {
                        let r = Box::into_raw(Box::new(j())) as isize;
                        if PostMessageW(Some(hwnd(to)), DONE, WPARAM(0), LPARAM(r)).is_err() {
                            drop(Box::from_raw(r as *mut Box<dyn Any + Send>));
                        }
                    });
                }
                Wish::Open(s) => {
                    stand(s);
                }
                Wish::Close => {
                    let _ = PostMessageW(Some(h), BYE, WPARAM(0), LPARAM(0));
                }
                Wish::Redraw | Wish::Resize => {}
            }
        }
    }
}

pub fn data() -> Option<PathBuf> {
    std::env::var_os("SMOOTH_HOME").map(PathBuf::from).or_else(|| Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("DarialUI")))
}
/// Записать целиком или не трогать прежнее.
pub fn write(name: &str, text: &str) {
    let Some(f) = data().map(|d| d.join(name)) else { return };
    let _ = f.parent().map(std::fs::create_dir_all);
    let new = f.with_extension("new");
    if std::fs::write(&new, text).is_ok() {
        let _ = std::fs::rename(&new, &f);
    }
}
pub fn read(name: &str) -> Option<String> {
    std::fs::read_to_string(data()?.join(name)).ok()
}
impl Spot {
    fn load(name: &str) -> Spot {
        let mut s = Spot { at: None, size: 100, locked: false };
        let (mut x, mut y) = (None, None);
        for (k, v) in read(name).unwrap_or_default().lines().filter_map(|l| l.split_once('=')) {
            match k {
                "x" => x = v.parse().ok(),
                "y" => y = v.parse().ok(),
                "size" => s.size = v.parse().unwrap_or(100).clamp(50, 250),
                "locked" => s.locked = v == "1",
                _ => {}
            }
        }
        s.at = x.zip(y);
        s
    }
    fn save(&self, name: &str) {
        let at = self.at.map_or(String::new(), |(x, y)| format!("x={x}\ny={y}\n"));
        write(name, &format!("size={}\nlocked={}\n{at}", self.size, self.locked as u8));
    }
}

/// Шрифты: выбранный в настройках или свой у Windows, а за ним запасные для чужих букв.
pub fn ink() -> Option<Rc<Ink>> {
    thread_local!(static INK: RefCell<Option<Rc<Ink>>> = const { RefCell::new(None) });
    if let Some(i) = INK.with(|i| i.borrow().clone()) {
        return Some(i);
    }
    let dir = PathBuf::from(std::env::var_os("WINDIR").unwrap_or("C:\\Windows".into())).join("Fonts");
    let read = |n: &str| std::fs::read(dir.join(n)).ok();
    let more = match say::code() {
        "ja" => "YuGothM.ttc",
        "ko" => "malgun.ttf",
        "zh-tw" => "msjh.ttc",
        "zh-cn" => "msyh.ttc",
        "ka" | "hy" => "sylfaen.ttf",
        _ => "seguisym.ttf",
    };
    let rest: Vec<Vec<u8>> = ["segoeui.ttf", "arial.ttf", more].into_iter().filter_map(read).collect();
    let own = say::from().and_then(|h| h.font.as_ref()).and_then(|f| std::fs::read(f).ok());
    let made = own.and_then(|f| Ink::new(f.clone(), f.clone(), f, &rest)).or_else(|| {
        let f = read("SegUIVar.ttf")?;
        Ink::new(f.clone(), f.clone(), f, &rest)
    });
    let made = made.or_else(|| {
        let t = read("segoeui.ttf").or_else(|| read("arial.ttf")).or_else(|| read("tahoma.ttf"))?;
        Ink::new(read("segoeuisl.ttf").unwrap_or(t.clone()), t.clone(), read("seguisb.ttf").unwrap_or(t), &rest)
    })?;
    let made = Rc::new(made);
    INK.with(|i| *i.borrow_mut() = Some(made.clone()));
    Some(made)
}

fn px((w, h): (f32, f32), k: f32) -> (u32, u32) {
    ((w * k).round().max(1.0) as u32, (h * k).round().max(1.0) as u32)
}
impl Host {
    fn scale(&self, m: HMONITOR) -> f32 {
        scale_of(m) * self.spot.size as f32 / 100.0
    }
    fn cut(&mut self, r: RECT, size: (u32, u32), k: f32, m: HMONITOR) {
        let b = self.wall.as_ref().map(|w| w.under(m, (r.left, r.top), size));
        self.w.glass(Frost::new(size.0, size.1, k, crate::sheet::CLEAR, b.as_ref()));
    }
}
/// Размер, место и стекло заново. `keep` — запомнить это место.
fn settle(h: HWND, keep: bool) {
    with(h, |a| {
        let r = place(h);
        let r = if keep { r } else { a.spot.at.map_or(r, |(x, y)| RECT { left: x, top: y, right: x + r.right - r.left, bottom: y + r.bottom - r.top }) };
        let m = unsafe { MonitorFromRect(&RECT { right: r.right.max(r.left + 40), bottom: r.bottom.max(r.top + 40), ..r }, MONITOR_DEFAULTTONEAREST) };
        let k = a.scale(m);
        let size = px(a.w.size(), k);
        let (w, hh, e) = (size.0 as i32, size.1 as i32, (12.0 * k) as i32);
        let work = monitor(m).rcWork;
        let x = r.left.min(work.right - w + e).max(work.left - e);
        let y = r.top.min(work.bottom - hh + e).max(work.top - e);
        if keep || a.spot.at.is_none() {
            a.spot.at = Some((x, y));
        }
        if let (true, Some(f)) = (keep, a.spec.0) {
            a.spot.save(f);
        }
        a.wall = Some(Wall::look(a.wall.take(), monitor(m).rcMonitor));
        a.cut(RECT { left: x, top: y, right: x + w, bottom: y + hh }, size, k, m);
        put_at(h, &a.w.draw(), Some(POINT { x, y }));
    });
}
/// Стекло для окна, которое сейчас двигают.
fn recut(h: HWND, r: RECT) {
    with(h, |a| {
        let t = std::time::Instant::now();
        let m = unsafe { MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST) };
        a.cut(r, ((r.right - r.left) as u32, (r.bottom - r.top) as u32), a.scale(m), m);
        put_at(h, &a.w.draw(), Some(POINT { x: r.left, y: r.top }));
        a.cut_at = Some((std::time::Instant::now(), t.elapsed()));
    });
}
fn logical(h: HWND, l: LPARAM) -> (f32, f32) {
    let k = with(h, |a| a.scale(unsafe { MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST) })).unwrap_or(1.0);
    ((l.0 & 0xffff) as i16 as f32 / k, (l.0 >> 16 & 0xffff) as i16 as f32 / k)
}

fn build(all: &[Item]) -> Option<HMENU> {
    unsafe {
        let m = CreatePopupMenu().ok()?;
        for i in all {
            let mut f = if i.on { MF_CHECKED } else { MF_UNCHECKED } | if i.grey { MF_GRAYED } else { MF_ENABLED };
            let mut n = i.id;
            if !i.sub.is_empty() {
                f |= MF_POPUP;
                n = build(&i.sub)?.0 as usize;
            }
            let _ = if i.text.is_empty() { AppendMenuW(m, MF_SEPARATOR, 0, None) } else { AppendMenuW(m, MF_STRING | f, n, &HSTRING::from(i.text.as_str())) };
        }
        Some(m)
    }
}
fn menu(h: HWND, at: POINT) {
    let r = place(h);
    let k = with(h, |a| a.scale(unsafe { MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST) })).unwrap_or(1.0);
    let (x, y) = ((at.x - r.left) as f32 / k, (at.y - r.top) as f32 / k);
    let Some(all) = with(h, |a| {
        let mut all = a.w.menu(x, y);
        if a.spec.0.is_some() {
            if !all.is_empty() {
                all.push(Item::line());
            }
            all.push(Item::more(tr("Size"), SIZES.iter().enumerate().map(|(n, s)| Item::check(SIZE + n, tr(s.1), a.spot.size == s.0)).collect()));
            all.push(Item::check(LOCK, tr("Keep in place"), a.spot.locked));
            all.push(Item::line());
            all.push(Item::new(REMOVE, tr(a.spec.1)));
        }
        all
    }) else {
        return;
    };
    if all.is_empty() {
        return;
    }
    unsafe {
        let Some(m) = build(&all) else { return };
        // Иначе меню не закроется щелчком мимо него.
        let _ = SetForegroundWindow(h);
        let n = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY, at.x, at.y, None, h, None).0 as usize;
        let _ = DestroyMenu(m);
        match n {
            0 => {}
            REMOVE => {
                crate::BY_USER.store(true, std::sync::atomic::Ordering::Relaxed);
                let _ = PostMessageW(Some(h), BYE, WPARAM(0), LPARAM(0));
            }
            LOCK => {
                with(h, |a| a.spot.locked ^= true);
                settle(h, true);
            }
            n if (SIZE..SIZE + SIZES.len()).contains(&n) => {
                with(h, |a| a.spot.size = SIZES[n - SIZE].0);
                settle(h, true);
            }
            n => {
                ask(h, |w, cx| w.chose(n, cx));
            }
        }
    }
}

// Поле ввода: настоящее, от Windows, иначе не работали бы раскладки, буфер и исправления.

fn bgr(c: Color) -> COLORREF {
    let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
    COLORREF(b(c.b) << 16 | b(c.g) << 8 | b(c.r))
}
fn content(e: HWND) -> String {
    unsafe {
        let mut b = vec![0u16; GetWindowTextLengthW(e).max(0) as usize + 1];
        let n = GetWindowTextW(e, &mut b).max(0) as usize;
        String::from_utf16_lossy(&b[..n])
    }
}
fn close_field() {
    if let Some((w, _, _)) = ENTRY.take() {
        unsafe {
            let _ = DestroyWindow(hwnd(w));
        }
    }
}
fn field(h: HWND, f: Field) {
    close_field();
    unsafe {
        let Ok(hi) = GetModuleHandleW(None) else { return };
        let k = with(h, |a| a.scale(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST))).unwrap_or(1.0);
        let r = place(h);
        let [x, y, w, hh] = f.at.map(|v| (v * k).round() as i32);
        let Ok(win) = CreateWindowExW(WS_EX_TOOLWINDOW, FIELD, w!(""), WS_POPUP | WS_CLIPCHILDREN, r.left + x, r.top + y, w, hh, Some(h), None, Some(hi.into()), None) else { return };
        let size = (f.size * k).round();
        let font = CreateFontW(-size as i32, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, ANTIALIASED_QUALITY, 0, w!("Segoe UI"));
        // Однострочное поле само не ставит текст посередине.
        let line = (size * 1.36).round() as i32;
        let style = WINDOW_STYLE(WS_CHILD.0 | WS_VISIBLE.0 | ES_AUTOHSCROLL as u32);
        LOOK.set((bgr(f.back), bgr(f.ink)));
        let Ok(e) = CreateWindowExW(Default::default(), w!("EDIT"), &HSTRING::from(f.text.as_str()), style, 0, ((hh - line) / 2).max(0), w, line.min(hh), Some(win), None, Some(hi.into()), None)
        else {
            let _ = DestroyWindow(win);
            return;
        };
        SendMessageW(e, WM_SETFONT, Some(WPARAM(font.0 as usize)), Some(LPARAM(0)));
        SendMessageW(e, EM_SETCUEBANNER, Some(WPARAM(1)), Some(LPARAM(HSTRING::from(f.hint.as_str()).as_ptr() as isize)));
        let n = f.text.encode_utf16().count();
        SendMessageW(e, EM_SETSEL, Some(WPARAM(n)), Some(LPARAM(n as isize)));
        let _ = SetWindowSubclass(e, Some(keys), 1, 0);
        ENTRY.set(Some((id(win), id(e), f.id)));
        let _ = ShowWindow(win, SW_SHOW);
        let _ = SetForegroundWindow(win);
        let _ = SetFocus(Some(e));
    }
}
unsafe extern "system" fn keys(e: HWND, m: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
    unsafe {
        let owner = || GetParent(e).ok().and_then(|p| GetWindow(p, GW_OWNER).ok()).unwrap_or_default();
        if let (WM_KEYDOWN, Some((_, _, n))) = (m, ENTRY.get()) {
            match VIRTUAL_KEY(w.0 as u16) {
                VK_RETURN => {
                    let s = content(e);
                    ask(owner(), |w, cx| w.enter(n, &s, cx));
                    return LRESULT(0);
                }
                VK_ESCAPE => {
                    let h = owner();
                    close_field();
                    ask(h, |w, cx| w.left(n, "", cx));
                    return LRESULT(0);
                }
                k @ (VK_UP | VK_DOWN) => {
                    ask(owner(), |w, cx| w.arrow(n, k == VK_DOWN, cx));
                    return LRESULT(0);
                }
                _ => {}
            }
        }
        // Без этого Enter и Esc пищат.
        if m == WM_CHAR && matches!(w.0, 13 | 27) {
            return LRESULT(0);
        }
        DefSubclassProc(e, m, w, l)
    }
}
unsafe extern "system" fn field_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match m {
            WM_CTLCOLOREDIT => {
                let (b, t) = LOOK.get();
                let dc = HDC(w.0 as _);
                SetTextColor(dc, t);
                SetBkColor(dc, b);
                SetDCBrushColor(dc, b);
                return LRESULT(GetStockObject(DC_BRUSH).0 as isize);
            }
            WM_ERASEBKGND => {
                let mut r = RECT::default();
                let _ = GetClientRect(h, &mut r);
                let b = CreateSolidBrush(LOOK.get().0);
                FillRect(HDC(w.0 as _), &r, b);
                let _ = DeleteObject(b.into());
                return LRESULT(1);
            }
            WM_COMMAND if (w.0 >> 16) as u32 == EN_CHANGE => {
                if let Some((_, e, n)) = ENTRY.get().filter(|x| x.0 == id(h)) {
                    let s = content(hwnd(e));
                    ask(GetWindow(h, GW_OWNER).unwrap_or_default(), |w, cx| w.typed(n, &s, cx));
                }
            }
            WM_ACTIVATE if w.0 & 0xffff == WA_INACTIVE as usize => {
                if let Some((_, e, n)) = ENTRY.get().filter(|x| x.0 == id(h)) {
                    let (s, o) = (content(hwnd(e)), GetWindow(h, GW_OWNER).unwrap_or_default());
                    // Закрывать себя посреди этого сообщения нельзя, поэтому окно только прячется.
                    ENTRY.set(None);
                    let _ = ShowWindow(h, SW_HIDE);
                    let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0));
                    ask(o, |w, cx| w.left(n, &s, cx));
                }
            }
            _ => return DefWindowProcW(h, m, w, l),
        }
        LRESULT(0)
    }
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match m {
            WM_TIMER if w.0 == RELOAD => {
                let _ = KillTimer(Some(h), RELOAD);
                if with(h, |a| a.grab.is_none()) == Some(true) {
                    settle(h, false);
                    lower(h);
                }
            }
            WM_TIMER if w.0 == LAG => {
                let _ = KillTimer(Some(h), LAG);
                if with(h, |a| a.grab.is_some() && a.moved) == Some(true) {
                    recut(h, place(h));
                }
            }
            WM_TIMER if w.0 == DESK => {
                let _ = KillTimer(Some(h), DESK);
                lower(h);
            }
            WM_TIMER => {
                ask(h, |a, cx| a.timer(w.0, cx));
            }
            WM_SETTINGCHANGE | WM_DISPLAYCHANGE | WM_DPICHANGED => {
                SetTimer(Some(h), RELOAD, 700, None);
            }
            WM_TIMECHANGE | WM_POWERBROADCAST | FRESH => {
                ask(h, |a, cx| a.fresh(cx));
                return LRESULT(1);
            }
            WM_COPYDATA => {
                let c = &*(l.0 as *const windows::Win32::System::DataExchange::COPYDATASTRUCT);
                if c.dwData != TOLD || c.lpData.is_null() || c.cbData > 1 << 18 {
                    return LRESULT(0);
                }
                let s = String::from_utf8_lossy(std::slice::from_raw_parts(c.lpData as *const u8, c.cbData as usize)).into_owned();
                ask(h, |a, cx| a.told(&s, cx));
                return LRESULT(1);
            }
            crate::GLASS => {
                let was = crate::TURNS.load(std::sync::atomic::Ordering::Relaxed);
                if crate::dress(w, l) {
                    SetTimer(Some(h), RELOAD, 30, None);
                }
                if was != (l.0 & 1 == 1) {
                    ask(h, |a, cx| a.fresh(cx));
                }
            }
            crate::REST => {
                let on = w.0 == 1;
                if with(h, |a| std::mem::replace(&mut a.rests, on) != on) == Some(true) {
                    let _ = ShowWindow(h, if on { SW_HIDE } else { SW_SHOWNOACTIVATE });
                    ask(h, |a, cx| a.rest(on, cx));
                    if !on {
                        settle(h, false);
                        lower(h);
                    }
                }
            }
            DONE => {
                let r = Box::from_raw(l.0 as *mut Box<dyn Any + Send>);
                ask(h, |a, cx| a.got(*r, cx));
            }
            WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
            WM_LBUTTONDOWN => {
                let (x, y) = logical(h, l);
                // Поле ввода теряет клавиатуру, только если нажали мимо него: своё окно клавиатуру не берёт.
                if let Some((f, e, n)) = ENTRY.get().filter(|f| GetWindow(hwnd(f.0), GW_OWNER).is_ok_and(|o| o == h)) {
                    let s = content(hwnd(e));
                    ENTRY.set(None);
                    let _ = DestroyWindow(hwnd(f));
                    ask(h, |a, cx| a.left(n, &s, cx));
                }
                SetCapture(h);
                let own = ask(h, |a, cx| a.press(x, y, cx)).unwrap_or(true);
                with(h, |a| {
                    (a.own, a.moved, a.cut_at) = (own, false, None);
                    a.down = Some(((l.0 & 0xffff) as i16 as i32, (l.0 >> 16 & 0xffff) as i16 as i32));
                    if !own && !a.spot.locked && a.spec.0.is_some() {
                        a.grab = Some(((l.0 & 0xffff) as i16 as i32, (l.0 >> 16 & 0xffff) as i16 as i32));
                    }
                });
            }
            WM_MOUSEMOVE => {
                let at = logical(h, l);
                let (x, y) = ((l.0 & 0xffff) as i16 as i32, (l.0 >> 16 & 0xffff) as i16 as i32);
                if let Some((gx, gy)) = with(h, |a| a.grab).flatten() {
                    // Рука дрожит: пара точек — ещё не движение.
                    if with(h, |a| a.moved || (x - gx).abs() + (y - gy).abs() > 4) != Some(true) {
                        return LRESULT(0);
                    }
                    with(h, |a| a.moved = true);
                    let r = place(h);
                    let r = RECT { left: r.left + x - gx, top: r.top + y - gy, right: r.right + x - gx, bottom: r.bottom + y - gy };
                    // Рука быстрее стекла: окно едет сразу, а то, что под ним, рисуется заново, сколько успеваем.
                    let wait = with(h, |a| a.cut_at.and_then(|(t, long)| long.checked_sub(t.elapsed()))).flatten();
                    if let Some(ms) = wait {
                        let _ = SetWindowPos(h, None, r.left, r.top, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
                        SetTimer(Some(h), LAG, ms.as_millis() as u32 + 1, None);
                    } else {
                        recut(h, r);
                    }
                } else if with(h, |a| a.own) == Some(true) && w.0 & MK_LBUTTON_ != 0 {
                    ask(h, |a, cx| a.drag(at.0, at.1, cx));
                } else {
                    if with(h, |a| !std::mem::replace(&mut a.inside, true)) == Some(true) {
                        let _ = TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 });
                    }
                    ask(h, |a, cx| a.over(Some(at), cx));
                }
            }
            WM_MOUSELEAVE => {
                with(h, |a| a.inside = false);
                ask(h, |a, cx| a.over(None, cx));
            }
            WM_LBUTTONUP => {
                let (x, y) = logical(h, l);
                let own = with(h, |a| std::mem::take(&mut a.own)) == Some(true);
                let near = |d: (i32, i32)| ((l.0 & 0xffff) as i16 as i32 - d.0).abs() + ((l.0 >> 16 & 0xffff) as i16 as i32 - d.1).abs() <= 4;
                let tap = !own && with(h, |a| a.down.take().is_some_and(near) && !a.moved) == Some(true);
                let _ = ReleaseCapture();
                if own {
                    ask(h, |a, cx| a.release(x, y, cx));
                } else if tap {
                    ask(h, |a, cx| a.tap(x, y, cx));
                }
            }
            WM_CAPTURECHANGED => {
                if with(h, |a| a.grab.take().is_some() && a.moved) == Some(true) {
                    settle(h, true);
                }
            }
            WM_MOUSEWHEEL => {
                let mut p = POINT { x: (l.0 & 0xffff) as i16 as i32, y: (l.0 >> 16 & 0xffff) as i16 as i32 };
                let _ = ScreenToClient(h, &mut p);
                let at = logical(h, LPARAM((p.y as isize) << 16 | (p.x as isize & 0xffff)));
                ask(h, |a, cx| a.wheel((w.0 >> 16) as i16 as f32 / 120.0, at.0, at.1, cx));
            }
            WM_RBUTTONUP => {
                let mut p = POINT::default();
                let _ = GetCursorPos(&mut p);
                menu(h, p);
            }
            BYE => {
                let first = ALL.with(|a| a.borrow().first().map(|x| x.0)) == Some(id(h));
                close_field();
                ALL.with(|a| a.borrow_mut().retain(|x| x.0 != id(h)));
                let _ = DestroyWindow(h);
                if first {
                    PostQuitMessage(0);
                }
            }
            // Alt+F4 после меню не должен убрать виджет.
            WM_CLOSE => {}
            _ => return DefWindowProcW(h, m, w, l),
        }
        LRESULT(0)
    }
}
const MK_LBUTTON_: usize = 1;

fn lower(h: HWND) {
    if with(h, |a| a.spec.0.is_some()) == Some(true) {
        above_desktop(h);
    }
}
unsafe extern "system" fn front_changed(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    let all: Vec<isize> = ALL.with(|a| a.borrow().iter().map(|x| x.0).collect());
    for h in all {
        lower(hwnd(h));
        // Порядок окон меняется и после этого события.
        unsafe {
            SetTimer(Some(hwnd(h)), DESK, 200, None);
        }
    }
}
/// Место для нового виджета, где нет других: справа налево, сверху вниз.
pub fn free(a: RECT, (w, h): (i32, i32), first: (i32, i32)) -> (i32, i32) {
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        unsafe {
            let c = class_of(h);
            if matches!(c.as_str(), "SmoothClock" | "SmoothNote" | "SmoothWorld" | "SmoothCalendar" | "SmoothDeskTile") && IsWindowVisible(h).as_bool() {
                (*(l.0 as *mut Vec<RECT>)).push(place(h));
            }
        }
        true.into()
    }
    let mut taken: Vec<RECT> = vec![];
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut taken as *mut _ as isize));
    }
    let clear = |x: i32, y: i32| taken.iter().all(|r| x >= r.right - 8 || x + w <= r.left + 8 || y >= r.bottom - 8 || y + h <= r.top + 8);
    let mut x = a.right - w;
    while x >= a.left {
        let mut y = a.top + 4;
        while y + h <= a.bottom {
            if clear(x, y) {
                return (x, y);
            }
            y += 24;
        }
        x -= 24;
    }
    first
}
fn stand(s: Spec) -> Option<HWND> {
    unsafe {
        let hi = GetModuleHandleW(None).ok()?;
        for (name, f) in [(s.class, proc as unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT), (FIELD, field_proc)] {
            let c = WNDCLASSW { lpfnWndProc: Some(f), hInstance: hi.into(), lpszClassName: name, hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), ..Default::default() };
            RegisterClassW(&c);
        }
        let spot = s.file.map_or(Spot { at: None, size: 100, locked: true }, Spot::load);
        let m = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
        let (a, k) = (monitor(m).rcWork, scale_of(m) * spot.size as f32 / 100.0);
        let size = px(s.widget.size(), k);
        let first = (a.right - size.0 as i32 - (s.first.0 * k) as i32, a.top + (s.first.1 * k) as i32);
        let (x, y) = spot.at.unwrap_or_else(|| if s.file.is_some() { free(a, (size.0 as i32, size.1 as i32), first) } else { first });
        let top = s.file.is_none();
        let style = WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | if top { WS_EX_TOPMOST } else { Default::default() };
        let h = CreateWindowExW(style, s.class, &HSTRING::from(tr(s.title)), WS_POPUP, x, y, size.0 as i32, size.1 as i32, None, None, Some(hi.into()), None).ok()?;
        ALL.with(|l| {
            l.borrow_mut()
                .push((id(h), Some(Host { h, w: s.widget, spec: (s.file, s.remove), spot, wall: None, grab: None, own: false, inside: false, down: None, moved: false, cut_at: None, rests: false })))
        });
        settle(h, false);
        if top {
            let _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
        } else {
            let _ = SetWindowPos(h, Some(HWND_BOTTOM), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
            // Показанное впервые окно может всё-таки оказаться наверху.
            let _ = SetWindowPos(h, Some(HWND_BOTTOM), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            above_desktop(h);
        }
        ask(h, |w, cx| w.start(cx));
        Some(h)
    }
}
pub fn run(s: Spec) {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        if stand(s).is_none() {
            return;
        }
        let hook = SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(front_changed), 0, 0, WINEVENT_OUTOFCONTEXT);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        let _ = UnhookWinEvent(hook);
        let _: Vec<_> = ALL.with(|a| a.borrow_mut().drain(..).filter_map(|x| x.1).map(|a| a.h).collect());
    }
}
