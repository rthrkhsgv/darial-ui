//! То, что лежит на самом рабочем столе: плитки вместо значков и часы. Каждая часть работает
//! отдельным процессом той же программы: что бы с ней ни случилось, панель этого не заметит.
pub mod calendar;
mod clock;
mod days;
mod desktop;
pub mod draw;
mod globe;
pub mod grid;
mod host;
mod ink;
mod notes;
pub mod say;
mod settings;
mod sheet;
pub mod tiles;
mod win;
mod world;

pub use days::Day;
pub use globe::light;
pub use world::places::{shift, Ahead, Air, Date, Hour, Local};

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Tiles,
    Clock,
    Notes,
    World,
    Calendar,
}
/// С этим кодом часть заканчивает работу, если её убрал сам пользователь.
pub const DISMISSED: i32 = 7;
/// Идёт игра: рисовать незачем.
pub(crate) const REST: u32 = WM_APP + 40;
/// Другое стекло: жидкое ли, и крутится ли планета сама.
pub(crate) const GLASS: u32 = WM_APP + 41;
pub(crate) static TURNS: AtomicBool = AtomicBool::new(false);
/// Десятых градуса в секунду.
pub(crate) static SPEED: AtomicU32 = AtomicU32::new(80);
pub(crate) static BY_USER: AtomicBool = AtomicBool::new(false);

impl Part {
    pub const ALL: [Part; 5] = [Part::Tiles, Part::Clock, Part::Notes, Part::World, Part::Calendar];
    fn class(self) -> PCWSTR {
        match self {
            Part::Tiles => desktop::app::CLASS,
            Part::Clock => clock::CLASS,
            Part::Notes => notes::CLASS,
            Part::World => world::CLASS,
            Part::Calendar => calendar::CLASS,
        }
    }
    fn window(self) -> Option<HWND> {
        unsafe { FindWindowW(self.class(), None).ok() }
    }
    fn bye(self) -> (u32, usize) {
        match self {
            Part::Tiles => (desktop::app::BYE, 0),
            Part::Clock => (WM_COMMAND, clock::BYE),
            Part::Notes => (notes::BYE, 0),
            Part::World | Part::Calendar => (host::BYE, 0),
        }
    }
    /// С каким параметром программа запускает эту часть.
    pub fn arg(self) -> &'static str {
        match self {
            Part::Tiles => "--tiles",
            Part::Clock => "--clock",
            Part::Notes => "--notes",
            Part::World => "--world",
            Part::Calendar => "--calendar",
        }
    }
    /// Попросить закончить, кто бы её ни запустил.
    pub fn stop(self) {
        if let Some(h) = self.window() {
            let (m, w) = self.bye();
            unsafe {
                let _ = PostMessageW(Some(h), m, WPARAM(w), LPARAM(0));
            }
        }
    }
    /// Началась игра на весь экран (`true`) или кончилась.
    pub fn rest(self, on: bool) {
        if let Some(h) = self.window() {
            unsafe {
                let _ = PostMessageW(Some(h), REST, WPARAM(on as usize), LPARAM(0));
            }
        }
    }
    /// Сменилось стекло. `liquid` — насколько затемнено жидкое, `None` — обычное.
    pub fn glass(self, liquid: Option<f32>, turns: bool, speed: f32) {
        if let Some(h) = self.window() {
            let v = liquid.map_or(0, |v| (v * 100.0).round() as usize + 1);
            unsafe {
                let _ = PostMessageW(Some(h), GLASS, WPARAM(v), LPARAM(turns as isize | ((speed * 10.0) as isize) << 1));
            }
        }
    }
    /// Пользовались ли ею раньше, когда она была отдельной программой.
    pub fn known(self) -> bool {
        match self {
            Part::Tiles => desktop::settings::Settings::load().is_some(),
            Part::Clock => settings::known(),
            _ => false,
        }
    }
    /// Работать, пока жив процесс `parent`.
    pub fn run(self, parent: u32) -> i32 {
        // Прежняя отдельная программа уступает место, и вместе с Windows ей больше запускаться незачем.
        self.stop();
        if let (Part::Clock, Some(h)) = (self, self.window()) {
            // Отдельные часы знают только пункт «Выход».
            unsafe {
                let _ = PostMessageW(Some(h), WM_COMMAND, WPARAM(clock::QUIT), LPARAM(0));
            }
        }
        for _ in 0..50 {
            if self.window().is_none() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(60));
        }
        match self {
            Part::Tiles => desktop::settings::forget_autostart(),
            Part::Clock => settings::forget_autostart(),
            _ => {}
        }
        std::thread::spawn(move || unsafe {
            if let Ok(p) = OpenProcess(PROCESS_SYNCHRONIZE, false, parent) {
                WaitForSingleObject(p, INFINITE);
                let _ = CloseHandle(p);
            }
            self.stop();
        });
        match self {
            Part::Tiles => desktop::app::run(),
            Part::Clock => clock::run(),
            Part::Notes => notes::run(),
            Part::World => world::run(),
            Part::Calendar => calendar::run(),
        }
        if BY_USER.load(Relaxed) {
            DISMISSED
        } else {
            0
        }
    }
}

/// Запомнить, какое теперь стекло. `true` — стекло и правда другое.
pub(crate) fn dress(w: WPARAM, l: LPARAM) -> bool {
    TURNS.store(l.0 & 1 == 1, Relaxed);
    SPEED.store((l.0 >> 1) as u32, Relaxed);
    sheet::set_liquid(w.0.checked_sub(1).map(|v| v as f32 / 100.0))
}

/// Надписи, которые лежат в списках, а не стоят прямо в `tr`: по этому перечню проверяются переводы.
pub const WORDS: [&str; 42] = [
    "Tiny",
    "Small",
    "Normal",
    "Large",
    "Huge",
    "Glass",
    "Blue",
    "Green",
    "Violet",
    "Amber",
    "Pink",
    "Undo",
    "Cut",
    "Copy",
    "Paste the photo",
    "Paste",
    "Select all",
    "Never",
    "Every day",
    "On working days",
    "Every week",
    "Every month",
    "Every year",
    "New moon",
    "Waxing crescent",
    "First quarter",
    "Waxing moon",
    "Full moon",
    "Waning moon",
    "Last quarter",
    "Waning crescent",
    "Planet",
    "Remove the planet",
    "Calendar",
    "Remove the calendar",
    "today",
    "tomorrow",
    "yesterday",
    "in {}",
    "{} ago",
    "week {}",
    "Delete",
];

/// Рассказать планете погоду города из настроек. Из памяти в память: хранить на диске можно не всякую погоду.
pub fn tell_town(text: &str) {
    use windows::Win32::System::DataExchange::COPYDATASTRUCT;
    let Some(h) = Part::World.window() else { return };
    let c = COPYDATASTRUCT { dwData: host::TOLD, cbData: text.len() as u32, lpData: text.as_ptr() as *mut _ };
    unsafe {
        let _ = SendMessageTimeoutW(h, WM_COPYDATA, WPARAM(0), LPARAM(&c as *const _ as isize), SMTO_ABORTIFHUNG, 400, None);
    }
}

/// Попросить новую заметку. `false`, если заметки ещё не запущены.
pub fn new_note() -> bool {
    let Some(h) = Part::Notes.window() else { return false };
    unsafe {
        // Писать начнут сразу, значит, заметке нужна клавиатура, а отдать её может только тот, кого нажали.
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        PostMessageW(Some(h), notes::NEW, WPARAM(0), LPARAM(0)).is_ok()
    }
}

/// Спящая копия, которая вернёт обычные значки, если плитки закроют силой.
pub const GUARD: &str = "--tiles-guard";
pub fn guard(pid: u32) {
    desktop::shell::guard(pid)
}

/// Настройки плиток. Они лежат в их собственном файле, потому что меняются и из меню плиток.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub size: u32,
    pub names: bool,
    /// Насколько затемнены, в процентах; `None` — как решит программа.
    pub veil: Option<u32>,
    /// Стекло под значками вообще есть.
    pub backed: bool,
}
impl Look {
    pub fn load() -> Look {
        let s = desktop::settings::Settings::load().unwrap_or_default();
        Look { size: s.size, names: s.names, veil: s.veil, backed: s.backed }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Wish {
    Size(u32),
    Names,
    Tidy,
    Veil(u32),
    Backed,
}
/// Попросить работающие плитки что-то изменить.
pub fn wish(w: Wish) {
    if let Some(h) = Part::Tiles.window() {
        let id = desktop::app::command_of(w);
        unsafe {
            let _ = PostMessageW(Some(h), desktop::app::WISH, WPARAM(id as usize), LPARAM(0));
        }
    }
}
