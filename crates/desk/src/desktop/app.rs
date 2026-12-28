//! Плитки: по окну на каждую, все сразу над обоями и под остальными окнами.
use super::band;
use super::hand::{Source, Target, BACK};
use super::settings::Settings;
use super::shell::{self, Id, Item};
use crate::draw::{behind, Fit};
use crate::grid::{Grid, Place, Screen};
use crate::say::tr;
use crate::tiles::{self, Art, Fonts, Glass, Scale, State};
use crate::win::*;
use image::RgbaImage;
use smooth_shapes::color::{accent, rgb, Color};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Sender};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Ole::*;
use windows::Win32::System::SystemServices::*;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub const CLASS: PCWSTR = w!("SmoothDeskHost");
const TILE: PCWSTR = w!("SmoothDeskTile");
pub const CLASS_BAND: PCWSTR = w!("SmoothDeskBand");

const ANIM: usize = 1;
const RELOAD: usize = 2;
const REREAD: usize = 3;
const DESK: usize = 4;
const KEEP: usize = 5;
const SAVE: usize = 6;
// 7 занимает рамка.
const NAMING: usize = 8;
const MENU_THERE: usize = 9;
const CLEAR: usize = 10;
/// Вместо числа попыток: меню Проводника уже открылось.
const OPEN: u8 = u8::MAX;

const ART: u32 = WM_APP + 1;
const CHANGED: u32 = WM_APP + 2;
pub const BYE: u32 = WM_APP + 3;
/// Просьба из настроек программы: номер пункта меню.
pub const WISH: u32 = WM_APP + 4;

/// Свои пункты меню; всё, что меньше, принадлежит оболочке.
const OURS: u32 = 0x7000;
const NAMES: u32 = OURS + 1;
const TIDY: u32 = OURS + 2;
const BACKED: u32 = OURS + 3;
/// Дальше идут проценты.
const VEIL: u32 = 0x10000;
const QUIT: u32 = OURS + 4;
const SIZES: [(u32, u32, &str); 4] = [(OURS + 10, 80, "Small"), (OURS + 11, 100, "Normal"), (OURS + 12, 125, "Large"), (OURS + 13, 150, "Huge")];

struct Icon {
    win: HWND,
    item: Item,
    art: Art,
    place: Place,
    glass: Option<Glass>,
    st: State,
    /// Куда стремится подсветка.
    aim: f32,
}
struct Display {
    rect: RECT,
    scale: Scale,
    wall: Option<(RgbaImage, Fit, [u8; 3])>,
    accent: Color,
}
struct Drag {
    from: POINT,
    /// Номера плиток и где стояли их окна.
    list: Vec<(usize, i32, i32)>,
    moved: bool,
    /// Нажали на одну из нескольких выделенных: без движения останется только она.
    single: Option<usize>,
}
pub struct App {
    host: HWND,
    set: Settings,
    fonts: Fonts,
    desk: IShellFolder,
    displays: Vec<Display>,
    grid: Grid,
    icons: Vec<Icon>,
    drag: Option<Drag>,
    loader: Sender<(String, bool)>,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    /// Меню оболочки рисует часть пунктов само и ждёт наших сообщений.
    static MENU: RefCell<Option<IContextMenu2>> = const { RefCell::new(None) };
    /// Плитка, для которой у Проводника попросили меню, и сколько раз уже смотрели, открылось ли.
    static ASKED: Cell<Option<(isize, u8)>> = const { Cell::new(None) };
    /// Где на пустом месте нажали правую кнопку и когда.
    static CLICKED: Cell<Option<(POINT, std::time::Instant)>> = const { Cell::new(None) };
    /// Чем залито поле для имени.
    static FIELD: Cell<Option<HBRUSH>> = const { Cell::new(None) };
    /// Сколько раз подряд не открылось.
    static REFUSED: Cell<u8> = const { Cell::new(0) };
    /// Вещь, которой могут сейчас давать имя, и сколько раз ещё спросить об этом Проводник.
    static FRESH: RefCell<Option<(String, u8)>> = const { RefCell::new(None) };
    static RENAME: Cell<Option<(isize, usize)>> = const { Cell::new(None) };
    static BUSY: Cell<bool> = const { Cell::new(false) };
}
/// Сообщения приходят и изнутри вызовов Windows, поэтому второй заход просто пропускается.
pub fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok()?.as_mut().map(f))
}
fn cursor() -> POINT {
    let mut p = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut p);
    }
    p
}
fn held(k: VIRTUAL_KEY) -> bool {
    unsafe { GetKeyState(k.0 as i32) < 0 }
}

fn fonts() -> Fonts {
    let dir = PathBuf::from(std::env::var_os("WINDIR").unwrap_or("C:\\Windows".into())).join("Fonts");
    let mut f = Fonts(vec![]);
    // У переменного шрифта Windows 11 есть вид для мелких надписей. Китайские имена и значки берутся из запасных.
    for (n, i) in [("SegUIVar.ttf", 0), ("segoeui.ttf", 0), ("arial.ttf", 0), ("tahoma.ttf", 0), ("msyh.ttc", 0), ("simsun.ttc", 0), ("seguisym.ttf", 0)] {
        if let Ok(b) = std::fs::read(dir.join(n)) {
            f.add(b, i);
        }
    }
    f
}

impl App {
    /// Экраны, масштаб, обои.
    fn look_around(&mut self) {
        unsafe extern "system" fn each(m: HMONITOR, _: HDC, _: *mut RECT, l: LPARAM) -> BOOL {
            unsafe { (*(l.0 as *mut Vec<HMONITOR>)).push(m) };
            true.into()
        }
        let mut all: Vec<HMONITOR> = vec![];
        unsafe {
            let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut all as *mut _ as isize));
        }
        // Главный экран первый, дальше слева направо.
        all.sort_by_key(|m| {
            let i = monitor(*m);
            (i.dwFlags & MONITORINFOF_PRIMARY == 0, i.rcMonitor.left, i.rcMonitor.top)
        });
        let mut screens = vec![];
        self.displays.clear();
        for m in all {
            let (i, scale) = (monitor(m), Scale::new(scale_of(m), self.set.size as f32 / 100.0));
            let k = scale.tile;
            let (w, edge) = (i.rcWork, (8.0 * k) as i32);
            let cell = tiles::size(scale);
            screens.push(Screen { area: (w.left + edge, w.top + edge, w.right - w.left - 2 * edge, w.bottom - w.top - 2 * edge), cell: (cell.0 as i32, cell.1 as i32) });
            let (path, fit, back) = wallpaper_of(i.rcMonitor);
            let image = path.as_ref().and_then(|p| open(p).or_else(|| open(&PathBuf::from(std::env::var_os("APPDATA")?).join(r"Microsoft\Windows\Themes\TranscodedWallpaper").to_string_lossy())));
            let image = image.map(|i| {
                // Под размытием не видно, что обои уменьшены, а памяти уходит вчетверо меньше.
                let big = i.width().max(i.height()) > 1600 && !matches!(fit, Fit::Center | Fit::Tile);
                if big {
                    image::imageops::thumbnail(&i, 1600, (1600 * i.height() / i.width().max(1)).max(1))
                } else {
                    i
                }
            });
            let image = image.or_else(|| path.is_none().then(|| RgbaImage::from_pixel(1, 1, image::Rgba([back[0], back[1], back[2], 255]))));
            let hue = image.as_ref().and_then(|i| accent(i)).unwrap_or(rgb(0x7aa2f7));
            self.displays.push(Display { rect: i.rcMonitor, scale, wall: image.map(|i| (i, fit, back)), accent: hue });
        }
        self.grid = Grid(screens);
    }

    /// Прочесть, что лежит на рабочем столе, и расставить.
    fn read(&mut self, first: bool) {
        let items = shell::list(&self.desk);
        let mut had: HashMap<String, Icon> = self.icons.drain(..).map(|i| (i.item.key.clone(), i)).collect();
        let old = if first { shell::old_places(&self.desk, &items) } else { vec![None; items.len()] };
        let mut taken = HashSet::new();
        let mut later = vec![];
        // Созданное из меню пустого места встаёт туда, где меню открывали.
        let mut here = (!first).then(|| CLICKED.take()).flatten().filter(|c| c.1.elapsed().as_secs() < 90).map(|c| c.0);
        if let Some(p) = here.filter(|_| items.iter().all(|i| had.contains_key(&i.key))) {
            // Пока ничего не появилось.
            CLICKED.set(Some((p, std::time::Instant::now())));
        }
        for (item, old) in items.into_iter().zip(old) {
            let fresh = if had.contains_key(&item.key) { None } else { here.take() };
            if fresh.is_some() {
                self.set.places.remove(&item.key);
            }
            let known = self.set.places.get(&item.key).copied();
            let old = old.or(fresh.map(|p| (p.x, p.y)));
            let icon = match had.remove(&item.key) {
                Some(mut i) => {
                    i.glass = i.glass.filter(|_| i.item.name == item.name);
                    i.item = item;
                    i
                }
                None => {
                    let Some(win) = window(TILE) else { continue };
                    let t: IDropTarget = Target { win: win.0 as isize, to: RefCell::new(None) }.into();
                    unsafe {
                        let _ = RegisterDragDrop(win, &t);
                    }
                    Icon { win, item, art: Art::Empty, place: Place { screen: 0, col: 0, row: 0 }, glass: None, st: State::default(), aim: 0.0 }
                }
            };
            let _ = self.loader.send((icon.item.key.clone(), icon.item.folder));
            match known.filter(|p| self.grid.valid(*p) && !taken.contains(p)) {
                Some(p) => {
                    taken.insert(p);
                    self.icons.push(Icon { place: p, ..icon });
                }
                None => later.push((icon, known, old)),
            }
        }
        for (mut icon, known, old) in later {
            icon.place = match (known, old) {
                (Some(p), _) => self.grid.free(p, &taken),
                (None, Some((x, y))) => self.grid.free(self.grid.near(x, y), &taken),
                _ => self.grid.next(&taken),
            };
            taken.insert(icon.place);
            // Место с отключённого экрана не забывается: он может вернуться.
            if known.is_none() {
                self.set.places.insert(icon.item.key.clone(), icon.place);
            }
            self.icons.push(icon);
        }
        for i in had.into_values() {
            unsafe {
                let _ = RevokeDragDrop(i.win);
                let _ = DestroyWindow(i.win);
            }
        }
        for n in 0..self.icons.len() {
            self.stand(n);
        }
    }

    /// Другое стекло под каждой плиткой.
    fn redress(&mut self) {
        self.icons.iter_mut().for_each(|i| i.glass = None);
        (0..self.icons.len()).for_each(|n| self.stand(n));
    }
    /// Поставить окно на его место и нарисовать.
    fn stand(&mut self, n: usize) {
        let i = &self.icons[n];
        let (x, y) = self.grid.corner(i.place);
        let Some(d) = self.displays.get(i.place.screen) else { return };
        let (w, h) = tiles::size(d.scale);
        let r = place(i.win);
        let moved = (r.left, r.top) != (x, y) || (r.right - r.left, r.bottom - r.top) != (w as i32, h as i32);
        if moved || i.glass.is_none() {
            let screen = ((d.rect.right - d.rect.left).max(1) as u32, (d.rect.bottom - d.rect.top).max(1) as u32);
            let b = d.wall.as_ref().map(|(i, fit, back)| behind(i, *fit, *back, screen, (x - d.rect.left, y - d.rect.top), (w, h)));
            let glass = Glass::new(d.scale, b.as_ref(), d.accent, self.set.backed.then_some(self.set.veil));
            self.icons[n].glass = Some(glass);
        }
        let win = self.icons[n].win;
        unsafe {
            let _ = SetWindowPos(win, None, x, y, w as i32, h as i32, SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER);
        }
        self.paint(n);
        unsafe {
            if !IsWindowVisible(win).as_bool() {
                let _ = SetWindowPos(win, Some(HWND_BOTTOM), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
            }
        }
    }
    fn paint(&mut self, n: usize) {
        let names = self.set.names;
        let Some(i) = self.icons.get(n) else { return };
        if let Some(g) = &i.glass {
            put(i.win, &g.show(&self.fonts, &i.art, &i.item.name, State { label: names, ..i.st }));
        }
    }
    fn index(&self, h: HWND) -> Option<usize> {
        self.icons.iter().position(|i| i.win == h)
    }
    pub fn scale(&self) -> f32 {
        self.displays.first().map_or(1.0, |d| d.scale.tile)
    }
    pub fn accent(&self) -> Color {
        self.displays.first().map_or(rgb(0x7aa2f7), |d| d.accent)
    }
    /// Самая верхняя из плиток.
    pub fn top(&self) -> Option<HWND> {
        let mut h = unsafe { GetTopWindow(None) }.ok()?;
        while self.index(h).is_none() {
            h = unsafe { GetWindow(h, GW_HWNDNEXT) }.ok()?;
        }
        Some(h)
    }
    pub fn within(&self, r: RECT) -> Vec<usize> {
        band::hits(r, self.icons.iter().map(|i| i.win))
    }
    pub fn selected(&self) -> Vec<usize> {
        (0..self.icons.len()).filter(|n| self.icons[*n].st.selected).collect()
    }
    pub fn select(&mut self, want: impl Fn(usize) -> bool) {
        for n in 0..self.icons.len() {
            if self.icons[n].st.selected != want(n) {
                self.icons[n].st.selected = want(n);
                self.paint(n);
            }
        }
    }
    fn target(&mut self, t: Option<usize>) {
        for n in 0..self.icons.len() {
            if self.icons[n].st.target != (t == Some(n)) {
                self.icons[n].st.target = t == Some(n);
                self.paint(n);
            }
        }
    }
    fn aim(&mut self, n: usize, to: f32) {
        if self.icons[n].aim != to {
            self.icons[n].aim = to;
            if moves() {
                unsafe {
                    SetTimer(Some(self.host), ANIM, 15, None);
                }
            } else {
                self.icons[n].st.hover = to;
                self.paint(n);
            }
        }
    }
    fn animate(&mut self) {
        let mut busy = false;
        for n in 0..self.icons.len() {
            let i = &mut self.icons[n];
            let d = i.aim - i.st.hover;
            if d == 0.0 {
                continue;
            }
            i.st.hover = if d.abs() < 0.04 { i.aim } else { i.st.hover + d * 0.28 };
            busy |= i.st.hover != i.aim;
            self.paint(n);
        }
        if !busy {
            unsafe {
                let _ = KillTimer(Some(self.host), ANIM);
            }
        }
    }
    /// Плитка под точкой, кроме тех, что в руке.
    fn under(&self, p: POINT, except: &[usize]) -> Option<usize> {
        (0..self.icons.len()).filter(|n| !except.contains(n)).find(|n| {
            let r = place(self.icons[*n].win);
            let scale = self.displays.get(self.icons[*n].place.screen).map_or(Scale::new(1.0, 1.0), |d| d.scale);
            let (k, side) = (scale.tile, scale.side() as i32);
            p.x >= r.left + side && p.x < r.right - side && p.y >= r.top + (8.0 * k) as i32 && p.y < r.top + (82.0 * k) as i32
        })
    }
    fn ids(&self, list: &[usize]) -> Vec<Id> {
        list.iter().filter_map(|n| self.icons.get(*n)).map(|i| i.item.id.clone()).collect()
    }
    fn save_soon(&self) {
        unsafe {
            SetTimer(Some(self.host), SAVE, 600, None);
        }
    }
    /// Плитки из руки ложатся в ближайшие ячейки; кто стоял там раньше, остаётся.
    fn lay(&mut self, list: &[usize], at: &[(i32, i32)]) {
        let mut taken: HashSet<Place> = (0..self.icons.len()).filter(|n| !list.contains(n)).map(|n| self.icons[n].place).collect();
        for (n, (x, y)) in list.iter().zip(at) {
            let p = self.grid.free(self.grid.near(*x, *y), &taken);
            taken.insert(p);
            self.icons[*n].place = p;
            let key = self.icons[*n].item.key.clone();
            self.set.places.insert(key, p);
            self.stand(*n);
        }
        self.save_soon();
    }
    fn tidy(&mut self) {
        let mut taken = HashSet::new();
        let mut order: Vec<usize> = (0..self.icons.len()).collect();
        order.sort_by_cached_key(|n| {
            let i = &self.icons[*n].item;
            (!i.key.starts_with("::"), !i.folder, i.name.to_lowercase())
        });
        for n in order {
            let p = self.grid.next(&taken);
            taken.insert(p);
            self.icons[n].place = p;
            self.set.places.insert(self.icons[n].item.key.clone(), p);
            self.stand(n);
        }
        self.save_soon();
    }
}

pub fn window(class: PCWSTR) -> Option<HWND> {
    unsafe {
        let hi = GetModuleHandleW(None).ok()?;
        CreateWindowExW(WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, class, w!(""), WS_POPUP, 0, 0, 10, 10, None, None, Some(hi.into()), None).ok()
    }
}

/// Плитки лежат сразу над рабочим столом и под всеми окнами. Win+D поднимает рабочий стол наверх,
/// и тогда они поднимаются вместе с ним.
fn order() {
    let Some(all) = with(|a| a.icons.iter().map(|i| i.win).collect::<Vec<_>>()) else { return };
    unsafe {
        let (mut h, mut before, mut desktop) = (GetTopWindow(None).unwrap_or_default(), None, false);
        // Видели ли уже свою плитку и не лежит ли она поверх чужого окна или под рабочим столом.
        let (mut seen, mut wrong) = (false, false);
        for _ in 0..4000 {
            if h.is_invalid() {
                break;
            }
            if all.contains(&h) {
                seen = true;
                wrong |= desktop;
            } else if !desktop {
                if is_desktop(h) {
                    desktop = true;
                } else {
                    let ours = matches!(class_of(h).as_str(), "SmoothClock" | "SmoothNote" | "SmoothNoteText" | "SmoothNotes" | "SmoothWorld" | "SmoothCalendar" | "SmoothDeskHost" | "SmoothDeskBand");
                    wrong |= seen && !ours && IsWindowVisible(h).as_bool();
                    before = Some(h);
                }
            }
            h = GetWindow(h, GW_HWNDNEXT).unwrap_or_default();
        }
        if !wrong {
            return;
        }
        let after = if desktop { before.unwrap_or(HWND_TOP) } else { HWND_BOTTOM };
        for w in all {
            let _ = SetWindowPos(w, Some(after), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER);
        }
    }
}
unsafe extern "system" fn front_changed(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    order();
    if let Some(h) = with(|a| a.host) {
        band::front(h);
        // Порядок окон меняется и после этого события.
        unsafe {
            SetTimer(Some(h), DESK, 200, None);
        }
    }
}

// Перетаскивание.

fn press(h: HWND) {
    let host = with(|a| {
        let n = a.index(h)?;
        let was = a.icons[n].st.selected;
        let many = a.selected().len() > 1;
        if held(VK_CONTROL) {
            a.icons[n].st.selected = !was;
        } else if !was {
            a.select(|i| i == n);
        }
        a.icons[n].st.down = true;
        a.paint(n);
        let mut list = a.selected();
        if !list.contains(&n) {
            list = vec![];
        }
        // Первая — та, за которую взялись.
        list.sort_by_key(|i| *i != n);
        let list = list.into_iter().map(|i| (i, place(a.icons[i].win))).map(|(i, r)| (i, r.left, r.top)).collect();
        a.drag = Some(Drag { from: cursor(), list, moved: false, single: (was && many && !held(VK_CONTROL)).then_some(n) });
        Some(a.host)
    })
    .flatten();
    if let Some(host) = host {
        unsafe {
            let _ = SetForegroundWindow(host);
            SetCapture(h);
        }
    }
}
fn moving(h: HWND) {
    let at = cursor();
    let away = with(|a| {
        let k = a.displays.first().map_or(1.0, |d| d.scale.tile);
        let d = a.drag.as_mut()?;
        let (dx, dy) = (at.x - d.from.x, at.y - d.from.y);
        if d.list.is_empty() || !d.moved && ((dx * dx + dy * dy) as f32) < (6.0 * k) * (6.0 * k) {
            return None;
        }
        let start = !std::mem::replace(&mut d.moved, true);
        let list = d.list.clone();
        let ours: Vec<usize> = list.iter().map(|l| l.0).collect();
        for (n, x, y) in &list {
            // В руке плитка видна поверх всего.
            let top = start.then_some(HWND_TOPMOST);
            let how = SWP_NOSIZE | SWP_NOACTIVATE | if start { Default::default() } else { SWP_NOZORDER };
            unsafe {
                let _ = SetWindowPos(a.icons[*n].win, top, x + dx, y + dy, 0, 0, how);
            }
        }
        let t = a.under(at, &ours).filter(|n| a.icons[*n].item.takes);
        a.target(t);
        Some(ours)
    })
    .flatten();
    let Some(ours) = away else { return };
    if shell::desktop_under(at) {
        return;
    }
    // Указатель над чужим окном: дальше перетаскиванием занимается сама Windows.
    let from = with(|a| a.drag.take().map(|d| d.from)).flatten();
    with(|a| {
        a.target(None);
        for n in &ours {
            (a.icons[*n].st.down, a.icons[*n].st.faint) = (false, true);
        }
    });
    settle(&ours);
    unsafe {
        let _ = ReleaseCapture();
    }
    let _ = h;
    BACK.set(false);
    BUSY.set(true);
    if let Some((data, host)) = data(&ours) {
        unsafe {
            let s: IDropSource = Source.into();
            let _ = SHDoDragDrop(Some(host), &data, &s, DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK);
        }
    }
    BUSY.set(false);
    with(|a| {
        for n in &ours {
            if let Some(i) = a.icons.get_mut(*n) {
                i.st.faint = false;
            }
            a.paint(*n);
        }
    });
    if let (true, Some(from)) = (BACK.get(), from) {
        let at = cursor();
        land(&ours, at, (at.x - from.x, at.y - from.y));
    }
}
/// Вернуть окна в общий слой и на их места.
fn settle(list: &[usize]) {
    with(|a| {
        for n in list {
            unsafe {
                let _ = SetWindowPos(a.icons[*n].win, Some(HWND_NOTOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                let _ = SetWindowPos(a.icons[*n].win, Some(HWND_BOTTOM), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
            a.stand(*n);
        }
    });
    order();
}
fn data(list: &[usize]) -> Option<(IDataObject, HWND)> {
    let (desk, ids, host) = with(|a| (a.desk.clone(), a.ids(list), a.host))?;
    let p: Vec<*const ITEMIDLIST> = ids.iter().map(|i| i.get()).collect();
    if p.is_empty() {
        return None;
    }
    unsafe { desk.GetUIObjectOf(host, &p, None).ok().map(|d| (d, host)) }
}
/// Отпустили над рабочим столом: на папку, корзину или программу либо просто на новое место.
fn land(list: &[usize], at: POINT, by: (i32, i32)) {
    let onto = with(|a| a.under(at, list).filter(|n| a.icons[*n].item.takes).and_then(|n| a.icons.get(n)).map(|i| (a.desk.clone(), i.item.clone(), a.host))).flatten();
    if let Some((desk, item, host)) = onto {
        if let Some((data, _)) = data(list) {
            BUSY.set(true);
            unsafe {
                if let Some(t) = shell::drop_target(&desk, host, &item) {
                    let all = DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK;
                    let mut e = all;
                    let at = POINTL { x: at.x, y: at.y };
                    let r = t.DragEnter(&data, MK_LBUTTON, at, &mut e);
                    if r.is_ok() {
                        e = all;
                        let _ = t.DragOver(MK_LBUTTON, at, &mut e);
                        if e == DROPEFFECT_NONE {
                            let _ = t.DragLeave();
                        } else {
                            e = all;
                            let _ = t.Drop(&data, MK_LBUTTON, at, &mut e);
                        }
                    }
                }
            }
            BUSY.set(false);
        }
        return;
    }
    with(|a| {
        let at: Vec<(i32, i32)> = list.iter().map(|n| a.grid.corner(a.icons[*n].place)).map(|(x, y)| (x + by.0, y + by.1)).collect();
        a.lay(list, &at);
    });
}
/// Кнопку отпустили или мышь отобрали.
fn drop_it(done: bool) {
    let Some(Some(d)) = with(|a| {
        for n in 0..a.icons.len() {
            if std::mem::take(&mut a.icons[n].st.down) {
                a.paint(n);
            }
        }
        a.target(None);
        a.drag.take()
    }) else {
        return;
    };
    let list: Vec<usize> = d.list.iter().map(|l| l.0).collect();
    if !d.moved {
        if let (true, Some(n)) = (done, d.single) {
            with(|a| a.select(|i| i == n));
        }
        return;
    }
    settle(&list);
    if done {
        let at = cursor();
        land(&list, at, (at.x - d.from.x, at.y - d.from.y));
    }
}
pub fn target_of(win: isize) -> Option<IDropTarget> {
    let (desk, item, host) = with(|a| {
        let n = a.index(HWND(win as _))?;
        let takes = a.icons[n].item.takes;
        a.target(takes.then_some(n));
        Some((a.desk.clone(), takes.then(|| a.icons[n].item.clone()), a.host))
    })
    .flatten()?;
    unsafe {
        match item {
            Some(i) => shell::drop_target(&desk, host, &i),
            // Обычный файл ничего не принимает, значит, бросают просто на рабочий стол.
            None => desk.CreateViewObject(host).ok(),
        }
    }
}
pub fn target_left(_: isize) {
    with(|a| a.target(None));
}

// Меню и команды.

fn shell_menu(list: &[usize]) -> Option<(IContextMenu, HWND, Vec<Id>)> {
    let (desk, ids, host) = with(|a| (a.desk.clone(), a.ids(list), a.host))?;
    let p: Vec<*const ITEMIDLIST> = ids.iter().map(|i| i.get()).collect();
    if p.is_empty() {
        return None;
    }
    unsafe { desk.GetUIObjectOf(host, &p, None).ok().map(|m| (m, host, ids)) }
}
fn invoke(m: &IContextMenu, host: HWND, verb: PCSTR, wide: PCWSTR) {
    let mut mask = SEE_MASK_UNICODE | CMIC_MASK_PTINVOKE;
    if held(VK_SHIFT) {
        mask |= CMIC_MASK_SHIFT_DOWN;
    }
    if held(VK_CONTROL) {
        mask |= CMIC_MASK_CONTROL_DOWN;
    }
    let i = CMINVOKECOMMANDINFOEX {
        cbSize: size_of::<CMINVOKECOMMANDINFOEX>() as u32,
        fMask: mask,
        hwnd: host,
        lpVerb: verb,
        lpVerbW: wide,
        nShow: SW_SHOWNORMAL.0,
        ptInvoke: cursor(),
        ..Default::default()
    };
    BUSY.set(true);
    unsafe {
        let _ = m.InvokeCommand(&i as *const _ as _);
    }
    BUSY.set(false);
}
fn command(name: PCSTR, wide: PCWSTR) {
    let list = with(|a| a.selected()).unwrap_or_default();
    if let Some((m, host, _ids)) = shell_menu(&list) {
        unsafe {
            // Некоторые команды узнаются, только когда меню уже собрано.
            if let Ok(h) = CreatePopupMenu() {
                let _ = m.QueryContextMenu(h, 0, 1, OURS - 1, CMF_NORMAL);
                invoke(&m, host, name, wide);
                let _ = DestroyMenu(h);
            }
        }
    }
}
fn paste() {
    let Some((desk, host)) = with(|a| (a.desk.clone(), a.host)) else { return };
    unsafe {
        if let (Ok(m), Ok(h)) = (desk.CreateViewObject::<IContextMenu>(host), CreatePopupMenu()) {
            let _ = m.QueryContextMenu(h, 0, 1, OURS - 1, CMF_NORMAL);
            invoke(&m, host, s!("paste"), w!("paste"));
            let _ = DestroyMenu(h);
        }
    }
}
/// Меню Проводника; с Shift, или если он его не открыл, наше, в прежнем виде.
fn ask_menu(h: HWND) {
    let Some(Some((ids, key, host))) = with(|a| {
        let n = a.index(h)?;
        if !a.icons[n].st.selected {
            a.select(|i| i == n);
        }
        Some((a.ids(&a.selected()), a.icons[n].item.key.clone(), a.host))
    }) else {
        return;
    };
    if held(VK_SHIFT) || REFUSED.get() >= 2 || !shell::menu(&ids, cursor()) {
        return menu(h);
    }
    ASKED.set(Some((h.0 as isize, 0)));
    unsafe {
        SetTimer(Some(host), MENU_THERE, 60, None);
        // «Переименовать» в этом меню открывает поле в списке, которого не видно.
        FRESH.set(Some((key, 200)));
        SetTimer(Some(host), NAMING, 150, None);
    }
}
fn menu(h: HWND) {
    let Some(Some((list, size, names, backed))) = with(|a| {
        let n = a.index(h)?;
        if !a.icons[n].st.selected {
            a.select(|i| i == n);
        }
        Some((a.selected(), a.set.size, a.set.names, a.set.backed))
    }) else {
        return;
    };
    let shell = shell_menu(&list);
    let Some(host) = with(|a| a.host) else { return };
    unsafe {
        let (Ok(m), Ok(own), Ok(sizes)) = (CreatePopupMenu(), CreatePopupMenu(), CreatePopupMenu()) else { return };
        if let Some((c, ..)) = &shell {
            let more = if held(VK_SHIFT) { CMF_EXTENDEDVERBS } else { 0 };
            let _ = c.QueryContextMenu(m, 0, 1, OURS - 1, CMF_NORMAL | CMF_CANRENAME | more);
        }
        let check = |on: bool| MF_STRING | if on { MF_CHECKED } else { MF_UNCHECKED };
        for (id, s, name) in SIZES {
            let _ = AppendMenuW(sizes, check(s == size), id as usize, &HSTRING::from(tr(name)));
        }
        let _ = AppendMenuW(own, MF_POPUP, sizes.0 as usize, &HSTRING::from(tr("Size")));
        let _ = AppendMenuW(own, check(names), NAMES as usize, &HSTRING::from(tr("Always show names")));
        let _ = AppendMenuW(own, check(backed), BACKED as usize, &HSTRING::from(tr("Glass under the icons")));
        let _ = AppendMenuW(own, MF_STRING, TIDY as usize, &HSTRING::from(tr("Tidy up")));
        let _ = AppendMenuW(own, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(own, MF_STRING, QUIT as usize, &HSTRING::from(tr("Back to the ordinary icons")));
        let _ = AppendMenuW(m, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(m, MF_POPUP, own.0 as usize, &HSTRING::from(tr("Tiles of the desktop")));
        MENU.set(shell.as_ref().and_then(|s| s.0.cast().ok()));
        let _ = SetForegroundWindow(host);
        let p = cursor();
        BUSY.set(true);
        let id = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON, p.x, p.y, None, host, None).0 as u32;
        BUSY.set(false);
        MENU.set(None);
        if let (true, Some((c, host, _))) = ((1..OURS).contains(&id), &shell) {
            let mut verb = [0u16; 64];
            let _ = c.GetCommandString(id as usize - 1, GCS_VERBW, None, PSTR(verb.as_mut_ptr() as _), verb.len() as u32);
            let verb = String::from_utf16_lossy(&verb[..verb.iter().position(|c| *c == 0).unwrap_or(0)]);
            if verb.eq_ignore_ascii_case("rename") {
                rename();
            } else {
                let n = id as usize - 1;
                invoke(c, *host, PCSTR(n as _), PCWSTR(n as _));
            }
        }
        let _ = DestroyMenu(m);
        choose(id);
    }
}
fn choose(id: u32) {
    match id {
        QUIT => {
            crate::BY_USER.store(true, std::sync::atomic::Ordering::Relaxed);
            leave()
        }
        TIDY => {
            with(|a| a.tidy());
        }
        NAMES => {
            with(|a| {
                a.set.names ^= true;
                (0..a.icons.len()).for_each(|n| a.paint(n));
                a.save_soon();
            });
        }
        BACKED => {
            with(|a| {
                a.set.backed ^= true;
                a.save_soon();
                a.redress();
            });
        }
        VEIL.. => {
            with(|a| {
                a.set.veil = Some((id - VEIL).min(95));
                a.save_soon();
                a.redress();
            });
        }
        _ => {
            if let Some(s) = SIZES.iter().find(|s| s.0 == id) {
                with(|a| {
                    a.set.size = s.1;
                    a.save_soon();
                });
                reload();
            }
        }
    }
}
fn leave() {
    with(|a| {
        a.set.save();
        for i in a.icons.drain(..) {
            unsafe {
                let _ = RevokeDragDrop(i.win);
                let _ = DestroyWindow(i.win);
            }
        }
    });
    shell::windows_icons(true);
    unsafe { PostQuitMessage(0) }
}
/// Сменились обои, экраны, масштаб или размер.
fn reload() {
    with(|a| {
        a.look_around();
        a.icons.iter_mut().for_each(|i| i.glass = None);
        a.read(false);
    });
    order();
}
fn open_selected() {
    if let Some((host, ids)) = with(|a| (a.host, a.ids(&a.selected()))) {
        ids.iter().for_each(|i| shell::launch(host, i));
    }
}

// Новое имя.

const FIELD_COLOR: u32 = 0x2a2624;
/// Цвет, каким его ждёт Windows.
fn bgr(c: Color) -> u32 {
    let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
    b(c.b) << 16 | b(c.g) << 8 | b(c.r)
}

fn rename() {
    let Some(Some((n, host, r, k, text))) = with(|a| {
        let n = *a.selected().first()?;
        let i = &a.icons[n];
        let k = a.displays.get(i.place.screen)?.scale;
        i.item.rename.then_some(())?;
        Some((n, a.host, place(i.win), k, shell::name_of(&a.desk, i.item.id.get(), SHGDNF(SHGDN_INFOLDER.0 | SHGDN_FOREDITING.0))?))
    }) else {
        return;
    };
    unsafe {
        let (w, h) = (r.right - r.left + (40.0 * k.text) as i32, (23.0 * k.text) as i32);
        let y = r.top + (84.0 * k.tile) as i32;
        let style = WINDOW_STYLE(WS_POPUP.0 | (ES_AUTOHSCROLL | ES_CENTER) as u32);
        let Ok(e) = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW, w!("EDIT"), &HSTRING::from(&text), style, r.left - (20.0 * k.text) as i32, y, w, h, Some(host), None, None, None) else { return };
        let font = CreateFontW((-13.0 * k.text) as i32, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, w!("Segoe UI"));
        SendMessageW(e, WM_SETFONT, Some(WPARAM(font.0 as usize)), Some(LPARAM(1)));
        // Расширение обычно оставляют прежним, поэтому выделяется только имя.
        let end = text.rfind('.').filter(|i| *i > 0).map_or(-1, |i| text[..i].encode_utf16().count() as isize);
        const EM_SETSEL: u32 = 0xB1;
        SendMessageW(e, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(end)));
        use windows::Win32::Graphics::Dwm::*;
        let round = DWMWCP_ROUNDSMALL;
        let edge = with(|a| a.accent()).map_or(0x808080, |c| bgr(c));
        let _ = DwmSetWindowAttribute(e, DWMWA_WINDOW_CORNER_PREFERENCE, &round as *const _ as _, 4);
        let _ = DwmSetWindowAttribute(e, DWMWA_BORDER_COLOR, &edge as *const _ as _, 4);
        let _ = ShowWindow(e, SW_SHOWNA);
        RENAME.set(Some((e.0 as isize, n)));
        let _ = SetForegroundWindow(e);
        let _ = SetFocus(Some(e));
    }
}
fn renamed(keep: bool) {
    let Some((e, n)) = RENAME.take() else { return };
    let e = HWND(e as _);
    unsafe {
        let mut b = [0u16; 512];
        let len = GetWindowTextW(e, &mut b);
        let text = String::from_utf16_lossy(&b[..len.max(0) as usize]).trim().to_string();
        let font = HFONT(SendMessageW(e, WM_GETFONT, None, None).0 as _);
        let _ = DestroyWindow(e);
        let _ = DeleteObject(font.into());
        if !keep || text.is_empty() {
            return;
        }
        let Some(Some((host, key, at))) = with(|a| a.icons.get(n).map(|i| (a.host, i.item.key.clone(), i.place))) else { return };
        BUSY.set(true);
        let done = shell::set_name(host, &key, &text);
        BUSY.set(false);
        if let Ok(new) = done {
            // Плитка остаётся на своём месте и под новым именем.
            with(|a| {
                a.set.places.remove(&key);
                a.set.places.insert(new, at);
                a.save_soon();
            });
        }
        SetTimer(Some(host), REREAD, 50, None);
    }
}

fn step(dx: i32, dy: i32) {
    with(|a| {
        let from = a.selected().first().copied();
        let next = match from {
            None => (0..a.icons.len()).min_by_key(|n| (a.icons[*n].place.screen, a.icons[*n].place.col, a.icons[*n].place.row)),
            Some(f) => {
                let p = a.icons[f].place;
                (0..a.icons.len())
                    .filter(|n| a.icons[*n].place.screen == p.screen)
                    .filter_map(|n| {
                        let q = a.icons[n].place;
                        let (x, y) = (q.col - p.col, q.row - p.row);
                        let (along, across) = (x * dx + y * dy, (x * dy).abs() + (y * dx).abs());
                        (along > 0).then_some((along + across * 3, n))
                    })
                    .min()
                    .map(|v| v.1)
            }
        };
        if let Some(n) = next {
            a.select(|i| i == n);
        }
    });
}
fn key(k: VIRTUAL_KEY) {
    let ctrl = held(VK_CONTROL);
    match k {
        VK_RETURN => open_selected(),
        VK_DELETE => command(s!("delete"), w!("delete")),
        VK_F2 => rename(),
        VK_F5 => reload(),
        VK_ESCAPE => {
            with(|a| a.select(|_| false));
        }
        VK_A if ctrl => {
            with(|a| a.select(|_| true));
        }
        VK_C if ctrl => command(s!("copy"), w!("copy")),
        VK_X if ctrl => command(s!("cut"), w!("cut")),
        VK_V if ctrl => paste(),
        VK_LEFT => step(-1, 0),
        VK_RIGHT => step(1, 0),
        VK_UP => step(0, -1),
        VK_DOWN => step(0, 1),
        _ => {}
    }
}

unsafe extern "system" fn tile(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match m {
            WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
            WM_MOUSEMOVE => {
                if with(|a| a.drag.is_some()) == Some(true) {
                    moving(h);
                } else {
                    with(|a| a.index(h).map(|n| a.aim(n, 1.0)));
                    let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
                    let _ = TrackMouseEvent(&mut t);
                }
            }
            WM_MOUSELEAVE => {
                with(|a| a.index(h).map(|n| a.aim(n, 0.0)));
            }
            WM_LBUTTONDOWN => press(h),
            WM_LBUTTONUP => {
                drop_it(true);
                let _ = ReleaseCapture();
            }
            WM_CAPTURECHANGED => drop_it(false),
            WM_LBUTTONDBLCLK => {
                drop_it(false);
                open_selected();
            }
            WM_RBUTTONUP => ask_menu(h),
            WM_CLOSE => {}
            _ => return DefWindowProcW(h, m, w, l),
        }
    }
    LRESULT(0)
}
unsafe extern "system" fn host(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if matches!(m, WM_INITMENUPOPUP | WM_DRAWITEM | WM_MEASUREITEM | WM_MENUCHAR) {
            if let Some(c) = MENU.with_borrow(|c| c.clone()) {
                let mut r = LRESULT(0);
                let done = match c.cast::<IContextMenu3>() {
                    Ok(c) => c.HandleMenuMsg2(m, w, l, Some(&mut r)).is_ok(),
                    Err(_) => c.HandleMenuMsg(m, w, l).is_ok(),
                };
                if done {
                    return if m == WM_MENUCHAR { r } else { LRESULT((m != WM_INITMENUPOPUP) as isize) };
                }
            }
        }
        match m {
            WM_TIMER => match w.0 {
                ANIM => {
                    with(|a| a.animate());
                }
                KEEP => {
                    shell::windows_icons(false);
                    band::front(h);
                    // Порядок окон меняют и без нас; пока что-то в руке, плитка и должна быть сверху.
                    if with(|a| a.drag.is_none()) == Some(true) {
                        order();
                    }
                }
                SAVE => {
                    let _ = KillTimer(Some(h), SAVE);
                    with(|a| a.set.save());
                }
                band::TIMER => band::follow(h),
                DESK => {
                    let _ = KillTimer(Some(h), DESK);
                    order();
                }
                // Пока что-то тащат или открыто меню, номера плиток не должны меняться.
                RELOAD | REREAD if BUSY.get() || RENAME.get().is_some() || band::busy() || with(|a| a.drag.is_some()) != Some(false) => {}
                RELOAD => {
                    let _ = KillTimer(Some(h), RELOAD);
                    reload();
                }
                REREAD => {
                    let _ = KillTimer(Some(h), REREAD);
                    let new = with(|a| {
                        let had: HashSet<String> = a.icons.iter().map(|i| i.item.key.clone()).collect();
                        a.read(false);
                        a.save_soon();
                        let mut new = a.icons.iter().map(|i| &i.item.key).filter(|k| !had.contains(*k));
                        // Одна новая вещь: возможно, её только что создали и хотят назвать.
                        new.next().cloned().filter(|_| new.next().is_none())
                    });
                    order();
                    if let Some(key) = new.flatten() {
                        FRESH.set(Some((key, 12)));
                        SetTimer(Some(h), NAMING, 80, None);
                    }
                }
                MENU_THERE => {
                    let Some((tile, times)) = ASKED.take() else {
                        let _ = KillTimer(Some(h), MENU_THERE);
                        return LRESULT(0);
                    };
                    if shell::menu_open() {
                        REFUSED.set(0);
                        ASKED.set(Some((tile, OPEN)));
                    } else if times == OPEN {
                        // Закрылось: если выбрали «Переименовать», поле появится сразу.
                        let _ = KillTimer(Some(h), MENU_THERE);
                        FRESH.with_borrow_mut(|f| f.iter_mut().for_each(|f| f.1 = f.1.min(8)));
                    } else if times < 15 {
                        ASKED.set(Some((tile, times + 1)));
                    } else {
                        let _ = KillTimer(Some(h), MENU_THERE);
                        REFUSED.set(REFUSED.get() + 1);
                        FRESH.set(None);
                        menu(HWND(tile as _));
                    }
                }
                // Пока меню открыто или вещи дают имя, выделение ещё нужно Проводнику.
                CLEAR => {
                    if band::ahead() && ASKED.get().is_none() && FRESH.with_borrow(|f| f.is_none()) && !shell::menu_open() {
                        shell::unselect();
                    }
                }
                NAMING => {
                    let Some((key, left)) = FRESH.take() else {
                        let _ = KillTimer(Some(h), NAMING);
                        return LRESULT(0);
                    };
                    if shell::take_naming() {
                        let _ = KillTimer(Some(h), NAMING);
                        with(|a| {
                            let n = a.icons.iter().position(|i| i.item.key == key);
                            a.select(|i| Some(i) == n);
                        });
                        band::keyboard(h);
                        rename();
                    } else if left > 0 {
                        FRESH.set(Some((key, left - 1)));
                    } else {
                        let _ = KillTimer(Some(h), NAMING);
                    }
                }
                _ => {}
            },
            ART => {
                let b = Box::from_raw(l.0 as *mut (String, Art));
                with(|a| {
                    if let Some(n) = a.icons.iter().position(|i| i.item.key == b.0) {
                        a.icons[n].art = b.1;
                        a.paint(n);
                    }
                });
            }
            CHANGED => {
                SetTimer(Some(h), REREAD, 300, None);
            }
            // Обои, масштаб, экраны: Windows присылает несколько подряд, хватит одного раза.
            WM_SETTINGCHANGE | WM_DISPLAYCHANGE | WM_DPICHANGED => {
                SetTimer(Some(h), RELOAD, 700, None);
            }
            WM_ACTIVATE => {
                if w.0 & 0xffff == WA_INACTIVE as usize && !BUSY.get() && RENAME.get().is_none() {
                    with(|a| {
                        if a.drag.is_none() {
                            a.select(|_| false)
                        }
                    });
                }
            }
            WM_KEYDOWN => key(VIRTUAL_KEY(w.0 as u16)),
            WM_COMMAND if (w.0 >> 16) as u32 == EN_KILLFOCUS => renamed(true),
            // Поле для имени: тёмное, как плитки.
            WM_CTLCOLOREDIT => {
                let dc = HDC(w.0 as _);
                SetTextColor(dc, COLORREF(0xf2f2f2));
                SetBkColor(dc, COLORREF(FIELD_COLOR));
                let b = FIELD.get().unwrap_or_else(|| CreateSolidBrush(COLORREF(FIELD_COLOR)));
                FIELD.set(Some(b));
                return LRESULT(b.0 as isize);
            }
            WM_CLOSE => {}
            BYE => leave(),
            WISH => choose(w.0 as u32),
            crate::GLASS => {
                if crate::dress(w, l) {
                    with(|a| a.redress());
                }
            }
            band::START => band::start(h, l),
            // Меню откроется, когда кнопку отпустят.
            band::RIGHT if band::on_wallpaper(l) => {
                ASKED.set(None);
                FRESH.set(None);
                let half = with(|a| a.scale() * 48.0).unwrap_or(0.0) as i32;
                CLICKED.set(Some((POINT { x: l.0 as i32 - half, y: (l.0 >> 32) as i32 - half }, std::time::Instant::now())));
                shell::unselect();
            }
            WM_ENDSESSION => {
                with(|a| a.set.save());
            }
            _ => return DefWindowProcW(h, m, w, l),
        }
    }
    LRESULT(0)
}

pub fn command_of(w: crate::Wish) -> u32 {
    match w {
        crate::Wish::Names => NAMES,
        crate::Wish::Tidy => TIDY,
        crate::Wish::Backed => BACKED,
        crate::Wish::Veil(v) => VEIL + v,
        crate::Wish::Size(s) => SIZES.iter().min_by_key(|x| x.1.abs_diff(s)).map_or(0, |x| x.0),
    }
}

/// Значки читает отдельный поток: один сетевой ярлык не должен остановить всё.
fn loader(host: HWND) -> Sender<(String, bool)> {
    let (tx, rx) = channel::<(String, bool)>();
    let to = host.0 as isize;
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        while let Ok((key, folder)) = rx.recv() {
            let a = shell::art(&key, folder, 256);
            let b = Box::into_raw(Box::new((key, a)));
            if PostMessageW(Some(HWND(to as _)), ART, WPARAM(0), LPARAM(b as isize)).is_err() {
                drop(Box::from_raw(b));
            }
        }
    });
    tx
}

pub fn run() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _once = CreateMutexW(None, false, w!("SmoothDesktopIsRunning"));
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return;
        }
        let _ = OleInitialize(None);
        let (Ok(hi), Ok(desk)) = (GetModuleHandleW(None), shell::folder()) else { return };
        for (name, f) in [(CLASS, host as unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT), (TILE, tile), (CLASS_BAND, band::window)] {
            let c = WNDCLASSW { style: CS_DBLCLKS, lpfnWndProc: Some(f), hInstance: hi.into(), lpszClassName: name, hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), ..Default::default() };
            RegisterClassW(&c);
        }
        // Невидимое окно держит клавиатуру, пока на рабочем столе что-то выделено.
        let Ok(h) = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_LAYERED, CLASS, &HSTRING::from(tr("Tiles of the desktop")), WS_POPUP, -32000, -32000, 1, 1, None, None, Some(hi.into()), None) else {
            return;
        };
        let _ = SetLayeredWindowAttributes(h, COLORREF(0), 0, LWA_ALPHA);
        let _ = ShowWindow(h, SW_SHOWNA);
        let f = fonts();
        if f.0.is_empty() {
            MessageBoxW(None, &HSTRING::from(tr("There is no typeface to write with.")), &HSTRING::from(tr("Tiles of the desktop")), MB_ICONERROR);
            return;
        }
        let set = Settings::load();
        let first = set.is_none();
        APP.set(Some(App { host: h, set: set.unwrap_or_default(), fonts: f, desk, displays: vec![], grid: Grid(vec![]), icons: vec![], drag: None, loader: loader(h) }));
        shell::start_guard();
        let to = h.0 as isize;
        shell::watch(move || {
            let _ = PostMessageW(Some(HWND(to as _)), CHANGED, WPARAM(0), LPARAM(0));
        });
        with(|a| {
            a.look_around();
            a.read(first);
            a.set.save();
        });
        shell::windows_icons(false);
        order();
        band::front(h);
        SetTimer(Some(h), KEEP, 4000, None);
        SetTimer(Some(h), CLEAR, 700, None);
        SetTimer(Some(h), DESK, 500, None);

        let mut watch = vec![];
        for (id, deep) in [(CSIDL_DESKTOP, false), (CSIDL_DESKTOPDIRECTORY, false), (CSIDL_COMMON_DESKTOPDIRECTORY, false), (CSIDL_BITBUCKET, true)] {
            if let Ok(p) = SHGetSpecialFolderLocation(None, id as i32) {
                let e = SHChangeNotifyEntry { pidl: p, fRecursive: deep.into() };
                let what = SHCNE_CREATE | SHCNE_DELETE | SHCNE_MKDIR | SHCNE_RMDIR | SHCNE_RENAMEITEM | SHCNE_RENAMEFOLDER | SHCNE_UPDATEITEM | SHCNE_UPDATEDIR | SHCNE_ATTRIBUTES | SHCNE_ASSOCCHANGED;
                watch.push(SHChangeNotifyRegister(h, SHCNRF_ShellLevel | SHCNRF_InterruptLevel, what.0 as i32, CHANGED, 1, &e));
                CoTaskMemFree(Some(p as _));
            }
        }
        let hook = SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(front_changed), 0, 0, WINEVENT_OUTOFCONTEXT);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).0 > 0 {
            if m.message == WM_KEYDOWN && RENAME.get().is_some_and(|r| r.0 == m.hwnd.0 as isize) {
                match VIRTUAL_KEY(m.wParam.0 as u16) {
                    VK_RETURN => {
                        renamed(true);
                        continue;
                    }
                    VK_ESCAPE => {
                        renamed(false);
                        continue;
                    }
                    _ => {}
                }
            }
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        band::end();
        let _ = UnhookWinEvent(hook);
        for w in watch {
            let _ = SHChangeNotifyDeregister(w);
        }
        let _ = DestroyWindow(h);
        APP.set(None);
    }
}
