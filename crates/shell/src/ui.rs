//! The controls. A view is a function that draws itself and says what can be clicked;
//! anything that has to move is declared here and carried out by the compositor.
use crate::state::*;
use smooth_compose::{Align, Bitmap, Painter, TextStyle};
use smooth_core::badge::{disc, Disc};
use smooth_core::color::{rgb, Color, Palette};
use smooth_core::feeds::Sky;
use smooth_core::{rect, Rect};
use std::rc::Rc;

pub mod g {
    //! Glyphs of Segoe Fluent Icons.
    pub const SETTINGS: char = '\u{E713}';
    pub const SEARCH: char = '\u{E721}';
    pub const REFRESH: char = '\u{E72C}';
    pub const WIFI: [char; 5] = ['\u{EB5E}', '\u{E872}', '\u{E873}', '\u{E874}', '\u{E701}'];
    pub const ETHERNET: char = '\u{E839}';
    pub const OFFLINE: char = '\u{F384}';
    pub const BLUETOOTH: char = '\u{E702}';
    pub const VOLUME: [char; 4] = ['\u{E992}', '\u{E993}', '\u{E994}', '\u{E995}'];
    pub const MUTE: char = '\u{E74F}';
    pub const POWER: char = '\u{E7E8}';
    pub const LOCK: char = '\u{E72E}';
    pub const MOON: char = '\u{E708}';
    pub const HIBERNATE: char = '\u{E917}';
    pub const RESTART: char = '\u{E777}';
    pub const SIGN_OUT: char = '\u{F3B1}';
    pub const PLAY: char = '\u{F5B0}';
    pub const PAUSE: char = '\u{F8AE}';
    pub const NEXT: char = '\u{F8AD}';
    pub const PREV: char = '\u{F8AC}';
    pub const BELL: char = '\u{EA8F}';
    pub const CALENDAR: char = '\u{E787}';
    pub const ADD: char = '\u{E710}';
    pub const DOWNLOAD: char = '\u{E896}';
    pub const DELETE: char = '\u{E74D}';
    pub const PIN: char = '\u{E718}';
    pub const UNPIN: char = '\u{E77A}';
    pub const CLOSE: char = '\u{E711}';
    pub const CHECK: char = '\u{E73E}';
    pub const RIGHT: char = '\u{E76C}';
    pub const LEFT: char = '\u{E76B}';
    pub const DOWN: char = '\u{E70D}';
    pub const UP: char = '\u{E70E}';
    pub const BACK: char = '\u{E72B}';
    pub const FOLDER: char = '\u{E8B7}';
    pub const FILE: char = '\u{E8A5}';
    pub const GLOBE: char = '\u{E774}';
    pub const CALC: char = '\u{E8EF}';
    pub const COPY: char = '\u{E8C8}';
    pub const PASTE: char = '\u{E77F}';
    pub const CAMERA: char = '\u{E722}';
    pub const MIC: char = '\u{E720}';
    pub const SUN: char = '\u{E706}';
    pub const NIGHT: char = '\u{F08C}';
    pub const TIMER: char = '\u{E916}';
    pub const CLOCK: char = '\u{E823}';
    pub const CPU: char = '\u{E950}';
    pub const GPU: char = '\u{F211}';
    pub const MEMORY: char = '\u{EEA0}';
    pub const DISK: char = '\u{EDA2}';
    pub const NETWORK: char = '\u{E968}';
    pub const HEADPHONES: char = '\u{E7F6}';
    pub const SPEAKER: char = '\u{E7F5}';
    pub const KEYBOARD: char = '\u{E765}';
    pub const MOUSE: char = '\u{E962}';
    pub const PERSON: char = '\u{E77B}';
    pub const BRUSH: char = '\u{E771}';
    pub const APPS: char = '\u{E71D}';
    pub const INFO: char = '\u{E946}';
    pub const LINK: char = '\u{E71B}';
    pub const SHIELD: char = '\u{EA18}';
    pub const PICTURE: char = '\u{E8B9}';
    pub const TEXT: char = '\u{E8D2}';
    pub const MORE: char = '\u{E712}';
    pub const LEAF: char = '\u{EC0A}';
    pub const SPEED: char = '\u{EC4A}';
    pub const CODE: char = '\u{E943}';
    pub const HOME: char = '\u{E80F}';
    pub const HIDE: char = '\u{ED1A}';
    pub const WINDOW: char = '\u{E8A7}';
    pub const FOCUS: char = '\u{F272}';
    pub const TODO: char = '\u{E9D5}';
    pub const STASH: char = '\u{F0E3}';
    pub const BOLT: char = '\u{E945}';
    pub const SCREEN: char = '\u{E7F4}';
    pub const PLACE: char = '\u{E707}';
    pub const CAST: char = '\u{EC15}';
    pub const PICKER: char = '\u{EF3C}';
    pub const ACCESS: char = '\u{E776}';
    pub const EDIT: char = '\u{E70F}';
    pub const KEY: char = '\u{E8D7}';
    pub const STOP: char = '\u{E71A}';
    pub const BATTERY: [char; 11] = ['\u{E850}', '\u{E851}', '\u{E852}', '\u{E853}', '\u{E854}', '\u{E855}', '\u{E856}', '\u{E857}', '\u{E858}', '\u{E859}', '\u{E83F}'];
    pub const NEWS: char = '\u{E789}';
    pub const MONEY: char = '\u{E8C7}';
    pub const TROPHY: char = '\u{E734}';
    pub const PLANE: char = '\u{E709}';
    pub const HOTSPOT: char = '\u{E704}';
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Button,
    Toggle(bool),
    Radio(bool),
    Slider,
    Field,
}

#[derive(Clone)]
pub struct Spot {
    pub r: Rect,
    pub act: Act,
    /// Right click.
    pub alt: Act,
    /// For screen readers.
    pub label: String,
    /// What it shows at the moment, also for them; may change while the button is held.
    pub detail: String,
    pub role: Role,
    /// Corner radius of the hover highlight; `None`: no highlight.
    pub glow: Option<f32>,
    /// A slider's value.
    pub value: f32,
    /// Shown in a bubble while hovering.
    pub tip: Option<String>,
    /// Can be dragged along the bar.
    pub drag: Option<String>,
    /// Something of the stash that can be dragged into other programs.
    pub take: Option<u64>,
    /// The sprite that gives way when this is pressed.
    pub pic: Option<String>,
}

/// A picture that keeps its identity between redraws, so it can glide to its new place.
#[derive(Clone)]
pub struct Sprite {
    pub key: String,
    pub r: Rect,
    pub draw: Drawn,
    /// On its upper right corner.
    pub badge: Option<Badge>,
    /// Grows when the pointer comes near.
    pub magnify: bool,
}
/// What an app wants to say on its icon.
#[derive(Clone)]
pub enum Badge {
    /// Painted by the program itself.
    Picture(Rc<Bitmap>),
    /// The same, taken apart: the white on it, and what is known about it.
    Disc(Rc<Bitmap>, Rc<Disc>),
    /// To be painted by us; empty for a plain dot.
    Number(String),
}
impl PartialEq for Badge {
    fn eq(&self, o: &Self) -> bool {
        match (self, o) {
            (Badge::Picture(a), Badge::Picture(b)) | (Badge::Disc(a, _), Badge::Disc(b, _)) => Rc::ptr_eq(a, b),
            (Badge::Number(a), Badge::Number(b)) => a == b,
            _ => false,
        }
    }
}
impl Badge {
    /// `bgra` is premultiplied.
    pub fn picture(w: u32, h: u32, bgra: &[u8]) -> Badge {
        match disc(w as usize, h as usize, bgra) {
            Some(d) => Badge::Disc(Bitmap::new(w, h, d.ink.iter().flat_map(|a| [*a; 4]).collect()), d.into()),
            None => Badge::Picture(Bitmap::new(w, h, bgra.to_vec())),
        }
    }
}
#[derive(Clone)]
pub enum Drawn {
    Icon(Rc<Bitmap>, f32),
    /// Name to take a letter from while there is no icon.
    Letter(String),
    Dot(Color),
    /// The mark of Start.
    Mark,
}
impl PartialEq for Drawn {
    fn eq(&self, o: &Self) -> bool {
        match (self, o) {
            (Drawn::Icon(a, x), Drawn::Icon(b, y)) => Rc::ptr_eq(a, b) && x == y,
            (Drawn::Letter(a), Drawn::Letter(b)) => a == b,
            (Drawn::Dot(a), Drawn::Dot(b)) => a == b,
            (Drawn::Mark, Drawn::Mark) => true,
            _ => false,
        }
    }
}

/// Everything a view declares besides what it paints.
#[derive(Default, Clone)]
pub struct Out {
    pub spots: Vec<Spot>,
    /// Where the scrolled part goes and how tall it is.
    pub body: Option<(Rect, f32)>,
    pub caret: Option<Rect>,
    /// The selection frame; it glides between places.
    pub ring: Option<(Rect, f32)>,
    /// That frame is a filled slab behind the text, not an outline.
    pub pill: bool,
    pub sprites: Vec<Sprite>,
    pub wave: Option<(Rect, Color)>,
    /// The weather as a moving picture behind everything: the sky, whether it is day, the wind in km/h.
    pub scene: Option<(Rect, Sky, bool, f32)>,
    pub thumbs: Vec<(isize, Rect)>,
    /// The card of the music, over which the wheel changes the player.
    pub music: Option<Rect>,
    /// Text too long for its place: it scrolls by.
    pub marquee: Option<(Rect, String, TextStyle)>,
    /// Text fields: where the text starts, how wide it is, its size.
    pub edits: Vec<(Field, Rect, f32)>,
}

impl Out {
    /// The same for a view that was drawn `k` times as large.
    pub fn zoomed(mut self, k: f32) -> Out {
        let z = |r: Rect| rect(r.x * k, r.y * k, r.w * k, r.h * k);
        for s in &mut self.spots {
            (s.r, s.glow) = (z(s.r), s.glow.map(|g| g * k));
        }
        self.sprites.iter_mut().for_each(|s| s.r = z(s.r));
        self.thumbs.iter_mut().for_each(|t| t.1 = z(t.1));
        self.edits.iter_mut().for_each(|e| (e.1, e.2) = (z(e.1), e.2 * k));
        self.body = self.body.map(|(r, h)| (z(r), h * k));
        self.music = self.music.map(z);
        self.caret = self.caret.map(z);
        self.ring = self.ring.map(|(r, q)| (z(r), q * k));
        self.wave = self.wave.map(|(r, c)| (z(r), c));
        self.scene = self.scene.map(|(r, s, d, w)| (z(r), s, d, w));
        self.marquee = self.marquee.map(|(r, t, s)| (z(r), t, TextStyle { size: s.size * k, ..s }));
        self
    }
}

pub struct Ui<'a, 'p> {
    pub p: &'a mut Painter<'p>,
    pub st: &'a State,
    pub c: Palette,
    pub out: Out,
    pub ctx: Ctx,
}

/// How bright the `i`th of the three waves of a speaker is.
fn wave(volume: f32, i: usize) -> f32 {
    (volume * 3.0 - i as f32).clamp(0.0, 1.0)
}
/// Room for `Ui::wifi` and `Ui::sound`.
pub const SIGN_W: f32 = 20.0;
/// Room for `Ui::battery`.
pub const BATTERY_W: f32 = 28.0;

/// What depends on the screen the view is on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ctx {
    /// How many app buttons fit in the bar.
    pub apps: usize,
    pub monitor: isize,
    pub w: f32,
    pub h: f32,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Primary,
    Normal,
    Quiet,
}

impl<'a, 'p> Ui<'a, 'p> {
    pub fn new(p: &'a mut Painter<'p>, st: &'a State, ctx: Ctx) -> Self {
        Ui { p, st, c: st.pal, out: Out::default(), ctx }
    }
    pub fn style(size: f32, weight: u16, color: Color, align: Align) -> TextStyle {
        TextStyle { size, weight, align, color, wrap: false }
    }
    pub fn text(&self, s: &str, r: Rect, size: f32, weight: u16, color: Color) {
        self.p.text(s, r, Self::style(size, weight, color, Align::Left));
    }
    pub fn center(&self, s: &str, r: Rect, size: f32, weight: u16, color: Color) {
        self.p.text(s, r, Self::style(size, weight, color, Align::Center));
    }
    pub fn right(&self, s: &str, r: Rect, size: f32, weight: u16, color: Color) {
        self.p.text(s, r, Self::style(size, weight, color, Align::Right));
    }
    /// Wrapped text. Returns its height.
    pub fn para(&self, s: &str, r: Rect, size: f32, color: Color) -> f32 {
        let h = self.p.shared().measure(s, size, 400, Some(r.w)).1;
        self.p.text(s, rect(r.x, r.y, r.w, h.min(r.h) + 1.0), TextStyle { size, weight: 400, align: Align::Left, color, wrap: true });
        h
    }
    pub fn card(&self, r: Rect) {
        self.p.fill(r, 16.0, self.c.card);
    }
    /// Make an area clickable.
    pub fn spot(&mut self, r: Rect, label: &str, glow: f32, act: Act) -> &mut Spot {
        self.out.spots.push(Spot {
            r,
            act,
            alt: Act::None,
            label: label.into(),
            detail: String::new(),
            role: Role::Button,
            glow: Some(glow),
            value: 0.0,
            tip: None,
            drag: None,
            take: None,
            pic: None,
        });
        self.out.spots.last_mut().unwrap()
    }
    /// A battery, filled as far as it is charged. The signs of Windows are too thin to be read on the bar.
    pub fn battery(&self, r: Rect, b: &smooth_platform::power::Battery) {
        let c = self.c;
        let a = r.center(BATTERY_W, 13.0);
        let shell = rect(a.x, a.y, a.w - 3.0, a.h);
        let edge = c.text.alpha(c.text.a * 0.62);
        self.p.stroke(shell, 4.2, 1.4, edge);
        self.p.fill(rect(shell.right() + 1.0, a.cy() - 2.4, 2.0, 4.8), 1.0, edge);
        let room = shell.inset(2.6, 2.6);
        let level = match () {
            _ if b.plugged => c.good,
            _ if b.percent <= 10 => c.bad,
            _ if b.percent <= 20 || b.saver => c.warn,
            _ => c.text,
        };
        if b.percent > 0 {
            self.p.fill(rect(room.x, room.y, (room.w * b.percent.min(100) as f32 / 100.0).max(2.5), room.h), 2.0, level);
        }
        if b.plugged {
            let (x, y) = (shell.cx(), shell.cy());
            let bolt = [(1.5, -7.0), (-4.0, 1.0), (-0.5, 1.0), (-1.5, 7.0), (4.0, -1.0), (0.5, -1.0)].map(|p| (x + p.0, y + p.1));
            // A gap around it, so that it stands off the charge.
            self.p.lines(&bolt, true, 3.0, c.solid);
            self.p.lines(&bolt, true, 0.5, c.text);
        }
    }
    fn cloud(&self, x: f32, y: f32, k: f32, col: Color) {
        for (dx, dy, r) in [(-3.7, 1.7, 3.2), (0.5, -1.0, 4.6), (4.7, 1.6, 3.3)] {
            self.p.circle(x + dx * k, y + dy * k, r * k, col);
        }
        self.p.fill(rect(x - 6.9 * k, y + 0.9 * k, 14.9 * k, 4.0 * k), 2.0 * k, col);
    }
    fn sun(&self, x: f32, y: f32, k: f32) {
        let col = rgb(0xffc53d);
        self.p.circle(x, y, 4.3 * k, col);
        for i in 0..8 {
            let (s, c) = (i as f32 * std::f32::consts::TAU / 8.0).sin_cos();
            self.p.lines(&[(x + s * 6.6 * k, y + c * 6.6 * k), (x + s * 8.5 * k, y + c * 8.5 * k)], false, 1.7 * k, col);
        }
    }
    fn moon(&self, x: f32, y: f32, k: f32) {
        // Along the outer edge and back along the inner one.
        let on = |cx: f32, cy: f32, r: f32, a: f32| (x + (cx + r * a.cos()) * k, y + (cy + r * a.sin()) * k);
        let outer = (0..=20).map(|i| on(0.0, 0.0, 6.6, 0.35 + i as f32 / 20.0 * 4.02));
        let inner = (0..=16).map(|i| on(2.9, -2.6, 5.3, 4.02 - i as f32 / 16.0 * 3.32));
        let all: Vec<_> = outer.chain(inner).collect();
        self.p.lines(&all, true, 0.8 * k, if self.c.dark { rgb(0xd5defa) } else { rgb(0x7f8fc4) });
    }
    /// What the weather is like.
    pub fn sky(&self, r: Rect, s: Sky, day: bool) {
        let dark = self.c.dark;
        let k = r.w.min(r.h) / 20.0;
        let (x, y) = (r.cx(), r.cy());
        let front = if dark { rgb(0xe3eaf5) } else { rgb(0x8fa2bc) };
        let back = if dark { rgb(0x8d9cb5) } else { rgb(0xb9c6d8) };
        let water = if dark { rgb(0x62b0ff) } else { rgb(0x2b7de0) };
        let drop = |dx: f32, long: f32| self.p.lines(&[(x + dx * k, y + 4.6 * k), (x + (dx - long * 0.35) * k, y + (4.6 + long) * k)], false, 1.7 * k, water);
        match s {
            Sky::Clear if day => self.sun(x, y, k),
            Sky::Clear => self.moon(x, y, k * 1.12),
            Sky::Partly => {
                if day {
                    self.sun(x + 3.4 * k, y - 3.3 * k, k * 0.78);
                } else {
                    self.moon(x + 4.0 * k, y - 3.6 * k, k * 0.80);
                }
                self.cloud(x - 1.5 * k, y + 2.9 * k, k * 0.88, front);
            }
            Sky::Cloudy => {
                self.cloud(x + 3.2 * k, y - 3.0 * k, k * 0.68, back);
                self.cloud(x - 1.0 * k, y + 1.8 * k, k * 0.98, front);
            }
            Sky::Fog => {
                for (dy, a, b) in [(-5.4, -4.6, 5.6), (-1.8, -7.6, 3.4), (1.8, -4.0, 7.6), (5.4, -6.4, 4.0)] {
                    self.p.lines(&[(x + a * k, y + dy * k), (x + b * k, y + dy * k)], false, 1.9 * k, front);
                }
            }
            Sky::Rain => {
                self.cloud(x, y - 2.9 * k, k * 0.96, front);
                [-4.0, 0.6, 5.0].into_iter().zip([3.0, 4.2, 3.0]).for_each(|(d, l)| drop(d, l));
            }
            Sky::Snow => {
                self.cloud(x, y - 2.9 * k, k * 0.96, front);
                for (dx, dy) in [(-4.2, 5.2), (0.2, 7.6), (4.4, 5.2)] {
                    self.p.circle(x + dx * k, y + dy * k, 1.35 * k, if dark { Color::WHITE } else { water });
                }
            }
            Sky::Storm => {
                self.cloud(x, y - 2.9 * k, k * 0.96, front);
                let bolt = [(1.6, 1.4), (-2.4, 5.6), (0.0, 5.6), (-1.2, 9.2), (3.0, 4.4), (0.7, 4.4)].map(|p| (x + p.0 * k, y + p.1 * k));
                self.p.lines(&bolt, true, 0.8 * k, rgb(0xffc53d));
                drop(-4.4, 3.0);
                drop(6.0, 3.0);
            }
        }
    }
    /// Waves above a dot, as many lit as the signal is strong. `online`: the network leads to the internet.
    pub fn wifi(&self, r: Rect, bars: Option<u8>, online: bool) {
        let c = self.c;
        // Opaque, or it would show where shapes overlap.
        let grey = c.solid.mix(c.text, 0.62);
        let (x, y) = (r.cx(), r.cy() + 5.6);
        for (i, q) in [4.6, 8.3, 12.0].into_iter().enumerate() {
            let lit = bars.is_some_and(|b| b as usize >= i + 2);
            let col = match () {
                _ if !lit => c.faint.alpha(c.faint.a * 0.7),
                _ if online => c.accent,
                _ => grey,
            };
            self.p.arc(x, y, q, 2.1, -0.118, 0.118, col);
        }
        self.p.circle(x, y, 1.9, if online && bars.is_some() { c.text } else { grey });
        if bars.is_none() {
            let line = [(r.cx() - 7.0, r.cy() - 6.5), (r.cx() + 7.0, r.cy() + 6.5)];
            self.p.lines(&line, false, 5.0, c.solid);
            self.p.lines(&line, false, 2.0, c.bad);
        } else if !online {
            let (x, y) = (r.cx() + 7.5, r.cy() + 4.6);
            self.p.circle(x, y, 4.4, c.solid);
            self.p.circle(x, y, 2.8, c.warn);
        }
    }
    /// A speaker whose waves come up one after the other with the volume.
    pub fn sound(&self, r: Rect, volume: f32, muted: bool) {
        let c = self.c;
        let (x, y) = (r.cx() - 10.0, r.cy());
        let cone = [(1.0, -2.3), (3.6, -2.3), (7.2, -5.3), (7.2, 5.3), (3.6, 2.3), (1.0, 2.3)].map(|p| (x + p.0, y + p.1));
        self.p.lines(&cone, true, 1.8, if muted { c.solid.mix(c.text, 0.62) } else { c.text });
        if muted {
            for d in [-3.0, 3.0] {
                self.p.lines(&[(x + 12.0, y - d), (x + 18.0, y + d)], false, 2.1, c.bad);
            }
            return;
        }
        for (i, q) in [3.6, 7.2, 10.8].into_iter().enumerate() {
            let (from, to) = (0.25 - 0.115, 0.25 + 0.115);
            self.p.arc(x + 8.0, y, q, 2.0, from, to, c.faint.alpha(c.faint.a * 0.7));
            let lit = wave(volume, i);
            if lit > 0.0 {
                self.p.arc(x + 8.0, y, q, 2.0, from, to, c.accent.alpha(c.accent.a * lit));
            }
        }
    }
    pub fn icon_button(&mut self, r: Rect, glyph: char, label: &str, act: Act) -> &mut Spot {
        self.p.icon(glyph, r, 15.0, self.c.dim);
        self.spot(r, label, r.h / 2.0, act)
    }
    pub fn button(&mut self, r: Rect, glyph: Option<char>, label: &str, kind: Kind, act: Act) -> &mut Spot {
        let (bg, fg) = match kind {
            Kind::Primary => (self.c.accent, self.c.on_accent),
            Kind::Normal => (self.c.track, self.c.text),
            Kind::Quiet => (Color::BLACK.alpha(0.0), self.c.dim),
        };
        let q = (r.h / 2.0).min(14.0);
        self.p.fill(r, q, bg);
        match glyph {
            Some(gl) if label.is_empty() => self.p.icon(gl, r, 14.0, fg),
            Some(gl) => {
                let w = self.p.measure(label, 13.0, 600) + 22.0;
                let mut row = r.center(w.min(r.w - 12.0), r.h);
                self.p.icon(gl, row.cut_left(16.0), 14.0, fg);
                row.cut_left(6.0);
                self.text(label, row, 13.0, 600, fg);
            }
            None => self.center(label, r.inset(8.0, 0.0), 13.0, 600, fg),
        }
        self.spot(r, label, q, act)
    }
    /// The whole row is interactive. Padding positions only the switch itself.
    pub fn toggle(&mut self, r: Rect, pad: f32, radius: f32, on: bool, label: &str, act: Act) {
        self.draw_toggle(r, pad, on);
        self.spot(r, label, radius, act).role = Role::Toggle(on);
    }
    fn draw_toggle(&self, r: Rect, pad: f32, on: bool) {
        let t = rect(r.right() - pad - 42.0, r.cy() - 12.0, 42.0, 24.0);
        self.p.fill(t, 12.0, if on { self.c.accent } else { self.c.track });
        let x = if on { t.right() - 12.0 } else { t.x + 12.0 };
        self.p.circle(x, t.cy(), 8.5, if on { self.c.on_accent } else { self.c.dim });
    }
    /// A thick slider with an icon inside.
    pub fn slider(&mut self, r: Rect, value: f32, glyph: Option<char>, label: &str, slide: Slide) {
        let v = value.clamp(0.0, 1.0);
        let q = r.h / 2.0;
        self.p.fill(r, q, self.c.track);
        let fill = rect(r.x, r.y, (r.h + (r.w - r.h) * v).max(r.h), r.h);
        self.p.fill(fill, q, self.c.accent);
        if let Some(gl) = glyph {
            self.p.icon(gl, rect(r.x, r.y, r.h, r.h), (r.h * 0.44).min(17.0), self.c.on_accent);
        }
        let s = self.spot(r, label, q, Act::Slide(slide));
        s.role = Role::Slider;
        s.glow = None;
        s.value = v;
    }
    pub fn segments(&mut self, r: Rect, items: &[(String, bool, Act)]) {
        self.p.fill(r, 12.0, self.c.well);
        let inner = r.inset(3.0, 3.0);
        let mut cells = inner.columns(items.len(), 3.0);
        // Equal parts look calmest. Where a word would be cut, each part is as wide as its word needs.
        let need: Vec<f32> = items.iter().map(|i| self.p.measure(&i.0, 12.5, 600) + 10.0).collect();
        if need.iter().zip(&cells).any(|(n, c)| *n > c.w) {
            let gaps = 3.0 * (items.len().max(1) - 1) as f32;
            let spare = (inner.w - gaps - need.iter().sum::<f32>()) / items.len().max(1) as f32;
            let mut x = inner.x;
            for (c, n) in cells.iter_mut().zip(&need) {
                *c = rect(x, inner.y, (n + spare).max(20.0), inner.h);
                x += c.w + 3.0;
            }
        }
        for ((label, on, act), cell) in items.iter().zip(cells) {
            if *on {
                self.p.fill(cell, 9.5, self.c.raised);
            }
            self.center(label, cell.inset(4.0, 0.0), 12.5, if *on { 600 } else { 400 }, if *on { self.c.text } else { self.c.dim });
            let s = self.spot(cell, label, 9.5, act.clone());
            s.role = Role::Radio(*on);
        }
    }
    pub fn field(&mut self, r: Rect, f: Field, placeholder: &str, glyph: Option<char>, size: f32) {
        let on = self.st.field == Some(f);
        self.p.fill(r, (r.h / 2.0).min(14.0), if on { self.c.raised } else { self.c.well });
        let mut a = r.inset(14.0, 0.0);
        if let Some(gl) = glyph {
            self.p.icon(gl, a.cut_left(18.0), 15.0, self.c.dim);
            a.cut_left(8.0);
        }
        let s = self.spot(r, placeholder, 14.0, Act::Field(f));
        s.role = Role::Field;
        s.glow = None;
        self.edit(a, f, placeholder, size);
    }
    /// The text of a field, its selection, inline IME composition and caret.
    pub fn edit(&mut self, a: Rect, f: Field, placeholder: &str, size: f32) {
        let empty = Default::default();
        let t = self.st.drafts.get(&f).unwrap_or(&empty);
        let on = self.st.field == Some(f);
        let secret = f == Field::WifiPassword;
        let mask = |s: String| if secret { "•".repeat(s.chars().count()) } else { s };
        let shown = mask(if on { t.display_text() } else { t.text.clone() });
        if shown.is_empty() {
            self.text(placeholder, a, size, 400, self.c.faint);
        }
        let x = |at: usize| {
            let prefix: String = shown.chars().take(at).collect();
            self.p.measure(&prefix, size, 400)
        };
        let caret = x(if on { t.display_caret() } else { t.caret });
        let preedit = on.then(|| t.preedit_range()).flatten().map(|(l, r)| (x(l), x(r)));
        let marked = if preedit.is_some() {
            None
        } else {
            let m = t.selection();
            (m.0 != m.1).then(|| (x(m.0), x(m.1)))
        };
        // Keep the caret in view.
        let shift = (caret - a.w + 4.0).max(0.0);
        self.out.edits.push((f, rect(a.x - shift, a.y, a.w + shift, a.h), size));
        self.p.clip(a.inset(-1.0, 0.0));
        if let Some((l, r)) = marked.filter(|_| on) {
            self.p.fill(rect(a.x + l - shift, a.cy() - size * 0.75, r - l, size * 1.5), 4.0, self.c.accent.alpha(0.35));
        }
        if !shown.is_empty() {
            self.text(&shown, rect(a.x - shift, a.y, a.w + shift + 1000.0, a.h), size, 400, self.c.text);
        }
        if let Some((l, r)) = preedit {
            let y = a.cy() + size * 0.65;
            self.p.fill(rect(a.x + l - shift, y, (r - l).max(2.0), 1.5), 0.75, self.c.accent.alpha(0.85));
        }
        self.p.unclip();
        if on {
            self.out.caret = Some(rect(a.x + caret - shift, a.cy() - size * 0.7, 1.6, size * 1.4));
        }
    }
    /// Draw an app or file picture, or its first letter until it arrives.
    pub fn picture(&self, i: &IconRef, r: Rect) {
        // Out of sight there is no need to load anything either.
        if !self.p.sees(r) {
            return;
        }
        match i {
            IconRef::Glyph(gl) => self.p.icon(*gl, r, r.h * 0.56, self.c.text),
            IconRef::App(k) | IconRef::File(k) => match self.st.icon(k) {
                Some(b) => self.p.image_fit(&b, r, 1.0),
                None => letter(self.p, &self.c, &self.st.app_name(k), r),
            },
        }
    }
    /// The title of a notification, and the website it comes from. A website writes the title itself, but not its address, so
    /// a long title never pushes that out.
    pub fn headline(&self, title: &str, site: Option<&str>, r: Rect, size: f32) {
        let Some(site) = site else { return self.text(title, r, size, 600, self.c.text) };
        let wide = |s: &str| self.p.measure(s, 11.5, 400).ceil() + 2.0;
        let w = wide(site).min(r.w * 0.5);
        let mut site = site.to_string();
        // The end of an address tells whose it is.
        while wide(&site) > w && !site.contains(' ') && site.chars().count() > 2 {
            site = format!("…{}", site.chars().skip(2).collect::<String>());
        }
        let t = (self.p.measure(title, size, 600).ceil() + 2.0).min(r.w - w - 8.0);
        self.text(title, rect(r.x, r.y, t, r.h), size, 600, self.c.text);
        self.text(&site, rect(r.x + t + 8.0, r.y + 1.0, w, r.h), 11.5, 400, self.c.dim);
    }
    /// Who a notification is from: their picture with the app in the corner, or just the app.
    pub fn sender(&self, n: &smooth_platform::notify::Note, r: Rect) {
        let app = if n.aumid.is_empty() { IconRef::Glyph(g::BELL) } else { IconRef::App(self.st.sender(n)) };
        match n.face.as_ref().filter(|_| self.p.sees(r)).and_then(|f| Some((self.st.icon(&format!("{}{}", crate::icons::FACE, f.path))?, f.round))) {
            Some((b, round)) => {
                self.p.image(&b, r, if round { r.h / 2.0 } else { r.h * 0.26 }, 1.0);
                if !n.aumid.is_empty() {
                    let s = (r.h * 0.5).round();
                    self.picture(&app, rect(r.right() - s + 3.0, r.bottom() - s + 3.0, s, s));
                }
            }
            None => self.picture(&app, r),
        }
    }
    pub fn empty(&self, r: Rect, glyph: char, title: &str, sub: &str) {
        let a = r.center(r.w - 40.0, 78.0);
        self.p.icon(glyph, rect(a.x, a.y, a.w, 26.0), 22.0, self.c.faint);
        self.center(title, rect(a.x, a.y + 32.0, a.w, 20.0), 13.0, 600, self.c.dim);
        self.center(sub, rect(a.x, a.y + 52.0, a.w, 18.0), 12.0, 400, self.c.faint);
    }
}

pub fn letter(p: &Painter, c: &Palette, name: &str, r: Rect) {
    p.fill(r, r.h * 0.26, c.track);
    let l: String = name.chars().next().unwrap_or('?').to_uppercase().collect();
    p.text(&l, r, Ui::style(r.h * 0.5, 600, c.dim, Align::Center));
}

/// The red other programs use for theirs, dark enough for white letters.
const BADGE: Color = smooth_core::color::rgb(0xD92D3A);

impl Sprite {
    /// Where its badge goes: over the upper right corner and a little beyond, large enough to read a number, small enough to
    /// leave the icon recognisable.
    pub fn badge_at(&self) -> Option<Rect> {
        let r = self.r;
        let n = (r.w * 0.6).round();
        let (w, h) = match self.badge.as_ref()? {
            Badge::Number(t) if t.is_empty() => (n * 0.7, n * 0.7),
            // Longer ones reach further over the icon.
            Badge::Number(t) => (n * [1.0, 1.0, 1.25, 1.6][t.len().min(3)], n),
            _ => (n, n),
        };
        Some(rect(r.right() + (r.w * 0.22).round() - w, r.y - (r.w * 0.18).round(), w, h))
    }
}

pub fn draw_sprite(p: &Painter, c: &Palette, s: &Sprite, r: Rect) {
    match &s.draw {
        Drawn::Icon(b, o) => p.image_fit(b, r, *o),
        Drawn::Letter(n) => letter(p, c, n, r),
        Drawn::Dot(col) => p.fill(r, r.h / 2.0, *col),
        // Four drops around a point.
        Drawn::Mark => {
            for (dx, dy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                let s = r.h * 0.285;
                let q = rect(r.cx() + if dx < 0.0 { -s - 1.0 } else { 1.0 }, r.cy() + if dy < 0.0 { -s - 1.0 } else { 1.0 }, s, s);
                p.fill(q, s * 0.38, if dx * dy > 0.0 { c.accent } else { c.accent.mix(c.text, 0.55) });
            }
        }
    }
}

pub fn draw_badge(p: &Painter, b: &Badge, r: Rect) {
    match b {
        Badge::Picture(b) => p.image_fit(b, r, 1.0),
        Badge::Disc(b, d) => {
            let [red, green, blue] = d.color.map(u32::from);
            p.fill(r, r.h / 2.0, smooth_core::color::rgb(red << 16 | green << 8 | blue));
            let k = r.w / d.size;
            p.image_fit(b, rect(r.cx() - d.middle.0 * k, r.cy() - d.middle.1 * k, b.w as f32 * k, b.h as f32 * k), 1.0);
        }
        Badge::Number(t) => {
            p.fill(r, r.h / 2.0, BADGE);
            p.text_in_the_middle(t, r, r.h * 0.7, 700, Color::WHITE);
        }
    }
}

/// `1,5 GB` style, short.
pub fn bytes(n: u64) -> String {
    let n = n as f64;
    let (v, u) = match n {
        n if n >= 1e12 => (n / 1099511627776.0, "TB"),
        n if n >= 1e9 => (n / 1073741824.0, "GB"),
        n if n >= 1e6 => (n / 1048576.0, "MB"),
        _ => (n / 1024.0, "KB"),
    };
    let s = if v >= 100.0 || u == "KB" { format!("{v:.0}") } else { tenths(v) };
    format!("{s} {}", smooth_core::i18n::tr(u))
}
/// With a digit after the point, unless that is a zero: `1.5`, but `80`.
pub fn tenths(v: f64) -> String {
    let s = format!("{v:.1}");
    match s.strip_suffix(".0") {
        Some(whole) => whole.into(),
        None if smooth_core::i18n::decimal_comma() => s.replace('.', ","),
        None => s,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn waves_follow_the_volume() {
        let lit = |v: f32| [0, 1, 2].map(|i| wave(v, i));
        assert_eq!((lit(0.0), lit(1.0)), ([0.0; 3], [1.0; 3]));
        // Every step of the volume is to be seen.
        let sum = |v: f32| lit(v).iter().sum::<f32>();
        assert!((1..=50).all(|n| sum(n as f32 / 50.0) > sum((n - 1) as f32 / 50.0)));
        assert!(lit(0.5)[0] == 1.0 && lit(0.5)[1] > 0.0 && lit(0.5)[2] == 0.0);
    }
}
