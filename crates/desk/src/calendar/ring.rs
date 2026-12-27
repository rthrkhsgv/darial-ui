//! Карточка, которая появляется поверх всего, когда пришло время, и звонок.
use super::store::{Item, Kind};
use super::{colour, named, picture};
use crate::days::Day;
use crate::host::{self, Cx, Spec, Widget};
use crate::ink::{bar, dot, sign, Ink, Weight};
use crate::say::{clock, plural, tr};
use crate::sheet::Frost;
use smooth_shapes::color::Color;
use std::cell::RefCell;
use std::rc::Rc;
use tiny_skia::Pixmap;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const CLASS: PCWSTR = w!("SmoothRing");
const W: f32 = 352.0;
const H: f32 = 158.0;
const M: f32 = 14.0;
const QUIET: usize = 1;

pub enum Answer {
    Done(Day),
    Later(i64),
}
thread_local!(static ANSWERS: RefCell<Vec<(u64, Answer)>> = const { RefCell::new(vec![]) });
pub fn answers() -> Vec<(u64, Answer)> {
    ANSWERS.with(|a| std::mem::take(&mut *a.borrow_mut()))
}
fn answer(id: u64, a: Answer) {
    ANSWERS.with(|l| l.borrow_mut().push((id, a)));
    unsafe {
        if let Ok(h) = FindWindowW(super::CLASS, None) {
            let _ = PostMessageW(Some(h), host::FRESH, WPARAM(0), LPARAM(0));
        }
    }
}

struct Ring {
    ink: Rc<Ink>,
    frost: Option<Frost>,
    id: u64,
    kind: Kind,
    title: String,
    note: String,
    day: Day,
    loud: bool,
    over: Option<usize>,
}
pub fn spec(i: &Item, day: Day, late: bool, n: usize) -> Option<(Spec, String)> {
    let title = if i.title.is_empty() { named(i.kind).to_string() } else { i.title.clone() };
    let mut note = match i.time {
        Some(t) => clock(t as u32 / 60, t as u32 % 60),
        None => named(i.kind).to_string(),
    };
    if let Some(a) = i.age(day) {
        note = format!("{} · {}", named(i.kind), plural(a as u64, "year old", "years old"));
    } else if late {
        note = format!("{note} · {}", tr("missed"));
    }
    let text = format!("⏰ {title}\n{note}");
    let r = Ring { ink: host::ink()?, frost: None, id: i.id, kind: i.kind, title, note, day, loud: i.kind == Kind::Alarm && !late, over: None };
    let s = Spec { class: CLASS, title: "Calendar", file: None, remove: "", first: (10.0, 60.0 + n as f32 * (H - 12.0)), widget: Box::new(r) };
    Some((s, text))
}
fn play(file: &str, again: bool) {
    let dir = std::env::var("WINDIR").unwrap_or("C:\\Windows".into());
    let f = HSTRING::from(format!(r"{dir}\Media\{file}"));
    unsafe {
        let _ = PlaySoundW(&f, None, SND_FILENAME | SND_ASYNC | SND_NODEFAULT | if again { SND_LOOP } else { SND_FLAGS(0) });
    }
}
fn hush() {
    unsafe {
        let _ = PlaySoundW(None, None, SND_FLAGS(0));
    }
}
fn button(n: usize) -> [f32; 4] {
    let w = (W - M * 2.0 - 16.0 * 2.0 - 10.0) / 2.0;
    [M + 16.0 + n as f32 * (w + 10.0), H - M - 52.0, w, 34.0]
}
impl Ring {
    fn spot(&self, x: f32, y: f32) -> Option<usize> {
        (0..2).find(|n| {
            let r = button(*n);
            x >= r[0] && y >= r[1] && x < r[0] + r[2] && y < r[1] + r[3]
        })
    }
}
impl Widget for Ring {
    fn size(&self) -> (f32, f32) {
        (W, H)
    }
    fn glass(&mut self, f: Frost) {
        // Под карточкой может быть что угодно, поэтому она почти непрозрачная.
        self.frost = Some(f.thick());
    }
    fn draw(&mut self) -> Pixmap {
        let Some(f) = &self.frost else { return Pixmap::new(1, 1).expect("одна точка") };
        let (k, c, i) = (f.k, f.palette, &self.ink);
        let mut p = Pixmap::new((W * k).round() as u32, (H * k).round() as u32).expect("размер больше нуля");
        f.pane(&mut p, [M * k, M * k, (W - M * 2.0) * k, (H - M * 2.0) * k], 24.0 * k, None);
        let col = colour(self.kind);
        dot(&mut p, (M + 38.0) * k, (M + 36.0) * k, 20.0 * k, col.alpha(0.20));
        sign(&mut p, picture(self.kind), (M + 38.0) * k, (M + 36.0) * k, 24.0 * k, col);
        let room = (W - M * 2.0 - 90.0) * k;
        i.put(&mut p, &i.clip(&self.title, Weight::Bold, 16.0 * k, room), Weight::Bold, (M + 70.0) * k, (M + 34.0) * k, 16.0 * k, c.text);
        i.put(&mut p, &i.clip(&self.note, Weight::Text, 12.5 * k, room), Weight::Text, (M + 70.0) * k, (M + 53.0) * k, 12.5 * k, c.dim);
        for (n, t) in [tr("In 10 minutes"), tr("Done")].into_iter().enumerate() {
            let r = button(n).map(|v| v * k);
            let on = self.over == Some(n);
            let back = if n == 1 { col.alpha(if on { 0.95 } else { 0.80 }) } else { c.text.alpha(if on { 0.18 } else { 0.10 }) };
            bar(&mut p, r, 12.0 * k, back);
            let size = i.fit(t, Weight::Bold, 13.0 * k, r[2] - 12.0 * k);
            i.mid(&mut p, t, Weight::Bold, r[0] + r[2] / 2.0, r[1] + 21.8 * k, size, if n == 1 { Color::BLACK.alpha(0.85) } else { c.text });
        }
        p
    }
    fn start(&mut self, cx: &mut Cx) {
        crate::win::light_up();
        if self.loud {
            play("Alarm01.wav", true);
            // Никого нет дома: через три минуты карточка остаётся молча.
            cx.timer(QUIET, Some(180_000));
        } else {
            play("Windows Notify Calendar.wav", false);
        }
    }
    fn timer(&mut self, _: usize, cx: &mut Cx) {
        hush();
        cx.timer(QUIET, None);
    }
    fn press(&mut self, _: f32, _: f32, _: &mut Cx) -> bool {
        true
    }
    fn release(&mut self, x: f32, y: f32, cx: &mut Cx) {
        let Some(n) = self.spot(x, y) else { return };
        if self.loud {
            hush();
        }
        answer(self.id, if n == 0 { Answer::Later(10) } else { Answer::Done(self.day) });
        cx.close();
    }
    fn over(&mut self, at: Option<(f32, f32)>, cx: &mut Cx) {
        let new = at.and_then(|(x, y)| self.spot(x, y));
        if new != self.over {
            self.over = new;
            cx.redraw();
        }
    }
}
