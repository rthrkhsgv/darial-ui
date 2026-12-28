//! Doing what was asked for.
use crate::app::{App, Tick};
use crate::jobs;
use crate::overlay::{grows_from, panel_owner, Slot};
use crate::state::*;
use crate::surface::{Poke, STEP};
use crate::views::topic;
use crate::win;
use smooth_core::edit::TextBox;
use smooth_core::i18n::tr;
use smooth_core::removal::Remove;
use smooth_core::stash::StashKind;
use smooth_core::store::{OwnEvent, Todo};
use smooth_core::{feeds, quickadd, Rect};
use smooth_platform::{apps, audio, clipboard, media, net, notify, power, taskbar, tray, util, wallpaper, wins};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::RECT;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_SHIFT;

/// Where an action was started.
#[derive(Clone, Copy)]
pub struct At {
    pub monitor: isize,
    pub slot: Slot,
    pub from: Rect,
    pub x: f32,
    pub y: f32,
}

/// Whether an entry of a menu is done at once, without a window or a panel that would want the keyboard.
fn brings_nothing(a: &Act) -> bool {
    matches!(
        a,
        Act::None
            | Act::Pin(_)
            | Act::Unpin(_)
            | Act::StartPin(..)
            | Act::ResetIcon(_)
            | Act::HideApp(_)
            | Act::CloseApp(_)
            | Act::EndTask(_)
            | Act::EndProcess(_)
            | Act::Set(_)
            | Act::RestartExplorer
    )
}

impl App {
    pub fn show_desktop(&mut self) {
        self.close(false);
        self.cancel(Tick::Bare);
        if !taskbar::toggle_desktop() {
            self.say(tr("Show desktop"), tr("That did not work"));
        }
    }
    /// Go to a window, or to the desktop.
    pub fn go_to(&mut self, h: isize) {
        self.cancel(Tick::Bare);
        if h != DESKTOP {
            return wins::activate(h);
        }
        self.windows();
        self.open_before = self.st.wins.iter().filter(|w| !w.minimized).count();
        if self.open_before == 0 {
            return wins::front_desktop();
        }
        if taskbar::toggle_desktop() {
            self.after(Tick::Bare, 700);
        } else {
            self.say(tr("Show desktop"), tr("That did not work"));
        }
    }
    /// Explorer only knows a switch between the desktop and the windows. When it brought windows back instead, once more.
    pub fn bared(&mut self) {
        self.windows();
        if self.st.wins.iter().filter(|w| !w.minimized).count() > self.open_before {
            taskbar::toggle_desktop();
        }
    }
    pub fn act(&mut self, a: Act, at: At) {
        // A menu is gone once something was chosen from it.
        let chosen = at.slot == Slot::Menu;
        if chosen {
            self.close_menu();
        }
        let done = chosen && brings_nothing(&a);
        match a {
            Act::None | Act::Slide(_) => {}
            Act::Open(What::Menu(m)) => {
                let mut x = at.x;
                // A menu of the bar has nothing to do with the panel that is open next to it.
                if let Slot::Bar(i) = at.slot {
                    if self.panel().is_some_and(|p| grows_from(&self.st, p) != Some(i)) {
                        let old = self.screen(at.monitor).and_then(|s| s.island(i));
                        // The keyboard goes back to the same window, only later.
                        let before = self.before;
                        self.close(false);
                        self.before = before;
                        if let Some((old, new)) = old.zip(self.screen(at.monitor).and_then(|s| s.resting_island(&self.st, i))) {
                            x = crate::layout::follow_island(x, old, new);
                        }
                    }
                }
                self.open_menu(What::Menu(m), at.monitor, x, at.y)
            }
            // It must not take the keyboard from whatever the screenshot is for.
            Act::Open(What::Shot) => self.open_soft(What::Shot, at.monitor, at.from),
            Act::Open(w) => {
                let from = matches!(w, What::Windows(_)).then_some(at.from);
                self.open(w, Some(at.monitor), from)
            }
            Act::Toggle(w) => {
                if self.is_open(&w, at.monitor) && !self.soft {
                    self.close(true)
                } else {
                    let from = (self.st.cfg.bar.floating_panels && panel_owner(&w).is_some() || matches!(w, What::Widget(smooth_core::config::Island::Apps))).then_some(at.from);
                    self.open(w, Some(at.monitor), from)
                }
            }
            Act::Close => self.close(true),

            Act::App(id) => self.app(&id, at.monitor),
            Act::Windows(id) => self.open(What::Windows(id), Some(at.monitor), Some(at.from)),
            Act::Launch(id) => self.launch(id, false),
            Act::Admin(id) => self.launch(id, true),
            Act::NewWindow(id) => self.launch(id, false),
            Act::Pin(id) => {
                let mut v = self.st.pins().to_vec();
                if !v.contains(&id) {
                    v.push(id);
                }
                self.set(|c| c.bar.pins = Some(v));
            }
            Act::Unpin(id) => {
                let mut v = self.st.pins().to_vec();
                v.retain(|p| *p != id);
                self.set(|c| c.bar.pins = Some(v));
            }
            Act::StartPin(id, on) => {
                self.shelve(|s| if on { s.add(&id) } else { s.remove(&id) });
            }
            Act::Folder(f) => {
                self.set_field(Some(Field::Search));
                self.st.folder = f;
                self.dirty |= topic::VIEW | topic::EDIT;
            }
            Act::FolderNew(id) => {
                let mut f = String::new();
                self.shelve(|s| f = s.wrap(&id, tr("Folder")));
                self.st.folder = Some(f);
                // It may have been found by searching.
                self.st.drafts.insert(Field::Search, TextBox::default());
                self.edited(Field::Search);
                self.act(Act::Field(Field::Folder), at);
            }
            Act::FolderPut(id, f) => self.shelve(|s| s.put(&id, &f)),
            Act::FolderOut(id) => self.shelve(|s| s.take_out(&id)),
            Act::Dissolve(f) => self.shelve(|s| s.dissolve(&f)),
            Act::Run(exe, args, dir) => {
                self.expect();
                self.close(false);
                util::thread("open", move || {
                    util::run_in(&exe, &args, &dir);
                });
            }
            Act::With(id, path) => {
                let exe = self.st.app(&id).map(|a| a.target.clone()).filter(|t| t.to_lowercase().ends_with(".exe") && !t.to_lowercase().ends_with("\\explorer.exe"));
                match exe {
                    Some(exe) => self.act(Act::Run(exe, format!("\"{path}\""), String::new()), at),
                    None => self.act(Act::Url(path), at),
                }
            }
            Act::Terminal(admin) => {
                self.expect();
                self.close(false);
                util::thread("open", move || {
                    // Not everybody has the new one. After a "no" to the question of Windows nothing else should come.
                    let new = std::env::var_os("LOCALAPPDATA").is_some_and(|d| std::path::Path::new(&d).join(r"Microsoft\WindowsApps\wt.exe").symlink_metadata().is_ok());
                    util::run(if new { "wt.exe" } else { "powershell.exe" }, "", admin);
                });
            }
            Act::RunDialog => {
                self.close(false);
                util::thread("run", || {
                    smooth_platform::taskbar::run_dialog();
                });
            }
            Act::Uninstall(id) => {
                self.expect();
                self.close(false);
                if let Some(a) = self.st.app(&id).cloned() {
                    if matches!(a.remove, Remove::Package(_)) {
                        self.say(&tr("Uninstalling {}").replace("{}", &a.name), "");
                    }
                    jobs::uninstall(&self.link, a);
                }
            }
            Act::HideApp(id) => self.set(|c| c.bar.hidden_apps.push(id)),
            Act::ChooseIcon(id) => {
                self.close(false);
                jobs::choose_icon(&self.link, id);
            }
            Act::ResetIcon(id) => self.set(|c| {
                c.bar.icons.remove(&id);
            }),
            Act::CloseApp(id) => {
                for h in self.windows_of(&id, at.monitor) {
                    wins::close(h);
                }
            }
            Act::EndTask(id) => {
                let mut pids: Vec<u32> = self.st.wins.iter().filter(|w| self.st.owner.get(&w.hwnd) == Some(&id)).map(|w| w.pid).collect();
                pids.sort_unstable();
                pids.dedup();
                let failed = pids.into_iter().filter(|p| !wins::end_task(*p)).count();
                if failed > 0 {
                    self.say(tr("Windows did not allow it"), &self.st.app_name(&id));
                }
            }
            Act::EndProcess(pid) => {
                if !wins::end_task(pid) {
                    self.say(tr("Windows did not allow it"), "");
                }
            }
            Act::Desk(n) => {
                let by = n as i32 - self.st.desks.current as i32;
                self.close(true);
                util::thread("desktop", move || {
                    std::thread::sleep(Duration::from_millis(80));
                    smooth_platform::keys::desktop(by);
                });
            }
            Act::Tiles(w) => {
                use smooth_desk::Wish;
                match w {
                    Wish::Size(s) => self.st.tiles.size = s,
                    Wish::Names => self.st.tiles.names ^= true,
                    Wish::Tidy => {}
                }
                smooth_desk::wish(w);
                self.dirty |= topic::VIEW;
            }
            Act::NewNote => {
                self.close(true);
                if !smooth_desk::new_note() {
                    self.set(|c| c.desktop.notes = true);
                    util::thread("new note", || {
                        for _ in 0..40 {
                            std::thread::sleep(Duration::from_millis(100));
                            if smooth_desk::new_note() {
                                break;
                            }
                        }
                    });
                }
            }
            Act::NewDesk => {
                self.close(true);
                util::thread("desktop", || {
                    std::thread::sleep(Duration::from_millis(80));
                    smooth_platform::keys::new_desktop();
                });
            }
            Act::EndProcesses(exe, pids) => {
                let self_pid = std::process::id();
                let targets: Vec<u32> = pids.into_iter().filter(|p| *p != self_pid).collect();
                let failed = targets.into_iter().filter(|p| !wins::end_task(*p)).count();
                if failed > 0 {
                    self.say(tr("Windows did not allow it"), &self.st.app_name(&exe));
                }
            }
            Act::Window(h) => {
                self.st.chosen = Some(h);
                self.close(false);
                self.go_to(h);
            }
            Act::ShowDesktop => self.show_desktop(),
            Act::CloseWindow(DESKTOP) => {}
            Act::CloseWindow(h) => {
                wins::close(h);
                self.st.wins.retain(|x| x.hwnd != h);
                self.st.switch.retain(|x| *x != h);
                self.switch_all.retain(|x| *x != h);
                self.st.selected = self.st.selected.min(self.st.switch.len().saturating_sub(1));
                self.dirty |= topic::ALL;
                self.after(Tick::Windows, 200);
            }

            Act::Media(c) => {
                if c == media::Cmd::Toggle {
                    // Do not wait for the player to answer.
                    if let Some(t) = &mut self.st.track {
                        (t.position, t.at, t.playing) = (t.now(), Instant::now(), !t.playing);
                        self.dirty |= topic::MEDIA;
                    }
                }
                let _ = self.to.media.send(c);
            }
            Act::Timer(s) => self.timer(s, false),
            Act::Focus => self.timer(self.st.cfg.home.focus_minutes * 60, true),
            Act::TimerPause => {
                if let Some(t) = &mut self.st.timer {
                    match t.paused.take() {
                        Some(left) => t.ends = Instant::now() + left,
                        None => t.paused = Some(t.left()),
                    }
                }
                self.cancel(Tick::Second);
                self.dirty |= topic::TIMER;
            }
            Act::TimerStop => {
                self.st.timer = None;
                self.cancel(Tick::Second);
                self.dirty |= topic::TIMER;
            }

            Act::Tab(t) => {
                self.set_field(None);
                self.st.tab = t;
                self.dirty |= topic::VIEW;
            }
            Act::Paste(id) => self.paste(id),
            Act::StashCopy(id) => self.copy_item(id),
            Act::Sort(s) => self.sort_clips(s),
            Act::Edit(p) => self.draw_on(p),
            Act::StashPin(id) => {
                if let Some(i) = self.st.stash.items.iter_mut().find(|i| i.id == id) {
                    i.pinned ^= true;
                }
                self.forget_pictures(vec![]);
            }
            Act::StashDelete(id) => {
                let gone = self.st.stash.remove(id);
                self.forget_pictures(gone);
            }
            Act::StashClear => {
                let gone = self.st.stash.clear();
                self.forget_pictures(gone);
            }
            Act::TodoDone(i) => {
                if let Some(t) = self.st.todos.get_mut(i) {
                    t.done ^= true;
                }
                self.todos_changed();
            }
            Act::TodoDelete(i) => {
                if i < self.st.todos.len() {
                    self.st.todos.remove(i);
                }
                self.todos_changed();
            }
            Act::Agent(id) => {
                if self.st.toast.as_ref().is_some_and(|t| t.to == To::Thread(id.clone())) {
                    self.st.toast = None;
                    self.dirty |= topic::NOTES;
                }
                if let Some(link) = smooth_platform::agents::root().and_then(|r| smooth_platform::agents::link(&r, &id)) {
                    self.act(Act::Url(link), at);
                }
            }
            Act::NoteOpen(id) => {
                let note = self.st.note(id).cloned();
                self.dismiss(id);
                match note {
                    Some(notify::Note { link: Some(l), .. }) => self.act(Act::Url(l), at),
                    Some(n) if !n.aumid.is_empty() => self.show(&self.st.sender(&n)),
                    _ => {}
                }
            }
            Act::NoteDismiss(id) => self.dismiss(id),
            Act::NotesClear => {
                self.to.notes(notify::Cmd::Clear);
                self.st.notes.clear();
                self.st.toast = None;
                self.dirty |= topic::NOTES;
            }
            Act::CopyCode => {
                if let Some(c) = self.st.code.clone() {
                    if self.copy_code(&c.digits) {
                        self.st.code = Some(Code { copied: true, until: Instant::now() + Duration::from_millis(1800), ..c });
                        self.dirty |= topic::PILL;
                    }
                }
            }

            Act::Day(d) => {
                self.st.day = d;
                self.dirty |= topic::VIEW;
            }
            Act::Month => {
                self.st.month ^= true;
                self.dirty |= topic::VIEW;
            }
            Act::EventDelete(i) => {
                if i < self.st.own.len() {
                    self.st.own.remove(i);
                }
                self.events_changed();
            }
            Act::Field(f) => self.set_field(Some(f)),
            Act::Submit(f) => self.submit(f),
            Act::Result(i) => {
                if let Some(h) = self.st.results.get(i).cloned() {
                    self.act(h.act, at);
                }
            }

            Act::Session(s) => {
                // As in Windows, Shift with Restart leads to the recovery options.
                let shift = win::held(VK_SHIFT);
                self.close(false);
                self.save();
                match s {
                    Session::Lock => util::session::lock(),
                    Session::Sleep => util::session::sleep(),
                    Session::Hibernate => util::session::hibernate(),
                    Session::SignOut => util::session::sign_out(),
                    Session::Restart => util::session::restart(shift),
                    Session::ShutDown => util::session::shut_down(),
                }
            }

            Act::Wifi(on) => {
                self.st.net.wifi = Some(on);
                let _ = self.to.net.send(net::Cmd::WifiPower(on));
                if on {
                    self.after(Tick::Rescan, 0);
                }
                self.dirty |= topic::NET;
            }
            Act::RefreshWifi => self.after(Tick::Rescan, 0),
            Act::Bluetooth(on) => {
                self.st.net.bluetooth = Some(on);
                let _ = self.to.net.send(net::Cmd::BluetoothPower(on));
                self.dirty |= topic::NET;
            }
            Act::BtToggle(addr, connect) => {
                let _ = self.to.net.send(net::Cmd::BtToggle(addr, connect));
            }
            Act::Connect(ssid, ask) => {
                if ask {
                    self.st.drafts.insert(Field::WifiPassword, TextBox::default());
                    self.st.wifi_ask = Some(ssid);
                    self.set_field(Some(Field::WifiPassword));
                    self.dirty |= topic::VIEW;
                } else {
                    self.st.wifi_ask = None;
                    let _ = self.to.net.send(net::Cmd::Connect(ssid, None));
                }
            }
            Act::Disconnect => {
                let _ = self.to.net.send(net::Cmd::Disconnect);
            }
            Act::Output(id) => {
                self.st.sound.device.clone_from(&id);
                let _ = self.to.audio.send(audio::Cmd::Device(id));
                self.dirty |= topic::SOUND;
            }
            Act::Mixer => {
                self.st.mixer ^= true;
                let _ = self.to.audio.send(audio::Cmd::Watch(self.st.mixer));
                self.dirty |= topic::SOUND;
            }
            Act::Layout => {
                smooth_platform::layout::next();
                self.after(Tick::Layout, 80);
            }
            Act::Mute => {
                self.st.sound.muted ^= true;
                let _ = self.to.audio.send(audio::Cmd::ToggleMute);
                self.dirty |= topic::SOUND;
            }
            Act::MuteApp(exe, on) => {
                for s in self.st.sound.sessions.iter_mut().filter(|s| s.exe == exe) {
                    s.muted = on;
                }
                let _ = self.to.audio.send(audio::Cmd::SessionMute(exe, on));
                self.dirty |= topic::SOUND;
            }
            Act::Mode(m) => {
                // Only highlight a choice once Windows confirms it.
                let _ = self.to.power.send(power::Pick::Mode(m));
            }
            Act::Plan(id) => {
                self.st.plans.iter_mut().for_each(|p| p.active = p.id == id);
                let _ = self.to.power.send(power::Pick::Plan(id));
                self.dirty |= topic::POWER;
            }

            Act::Tray(i) => {
                let again = self.tray_click.take().is_some_and(|(k, t)| k == i && t.elapsed() < tray::double_click_time());
                if !again {
                    self.tray_click = Some((i, Instant::now()));
                    self.later(Tick::TrayClick, tray::double_click_time().as_millis() as u64);
                }
                self.tray_icon(i, at, if again { tray::Click::Double } else { tray::Click::Left });
            }
            Act::TrayMenu(i) => self.tray_icon(i, at, tray::Click::Right),

            Act::Wallpaper(p) => util::thread("set wallpaper", move || {
                wallpaper::set(&p);
            }),
            Act::NewsTopic(t) => {
                self.st.news_topic = t;
                self.dirty |= topic::NEWS;
            }
            Act::ScreenDay(d) => {
                self.st.screen_day = d.clamp(-59, 0);
                self.dirty |= topic::VIEW | topic::SCREEN;
            }
            Act::Url(u) => {
                self.expect();
                self.close(false);
                let shot = u.starts_with("ms-screenclip:");
                util::thread("open", move || {
                    if shot {
                        // Our own panel should not be in the picture.
                        std::thread::sleep(Duration::from_millis(350));
                    }
                    util::open(&u);
                });
            }
            Act::Reveal(p) => {
                self.expect();
                self.close(false);
                util::thread("open", move || util::reveal(&p));
            }
            Act::Copy(t) => {
                if self.copy(&t) {
                    self.close(true);
                    self.say(tr("Copied"), &t);
                }
            }
            Act::Town(t) => {
                self.st.drafts.insert(Field::Town, TextBox::default());
                self.set_field(None);
                self.set(|c| c.weather.town = Some(t));
            }
            Act::Team(t) => self.support(t),
            Act::Played(on) => {
                self.st.played = on;
                self.dirty |= topic::GAMES;
            }
            Act::Set(f) => self.set(|c| f(c)),
            Act::Autostart(on) => {
                if let Err(e) = crate::install::set_autostart(on) {
                    self.say(tr("That did not work"), &e.message());
                }
                self.st.autostart = crate::install::autostart();
                self.dirty |= topic::VIEW;
            }
            Act::Claude(to) => {
                let done = if to == Claude::Code { crate::install::claude_setup() } else { crate::install::claude_undo() };
                match &done {
                    Ok(()) if to == Claude::Code => self.say("Claude Code", tr("Connected. The limits appear after its next answer.")),
                    Ok(()) => {}
                    Err(e) => self.say(tr("That did not work"), e),
                }
                if done.is_ok() || to == Claude::Off {
                    self.set(|c| c.ai.claude = to != Claude::Off);
                }
                self.after(Tick::Limits, 0);
                self.st.claude_ready = crate::install::claude_ready();
                self.dirty |= topic::VIEW | topic::LIMITS;
            }
            Act::LookForUpdate => self.look_for_update(),
            Act::Update => {
                if let (Some(r), false) = (self.st.update.newer().cloned(), self.st.update.busy()) {
                    self.st.update.stage = Stage::Fetching(0.0);
                    self.dirty |= topic::UPDATE;
                    crate::update::fetch(&self.link, r, self.run.trial);
                }
            }
            Act::ColorPicker => {
                self.close(false);
                crate::pick::colour(&self.link);
            }
            Act::Quit => self.quit(),
            Act::Cursors(set) => {
                if self.st.cfg.look.cursor == set {
                    if let Err(e) = crate::cursors::apply(set) {
                        self.say(tr("The cursors could not be changed"), &e);
                    }
                }
                self.set(|c| c.look.cursor = set.into());
            }
            Act::BotCheck => {
                self.st.telegram_busy = true;
                self.dirty |= topic::ALL;
                crate::telegram::connect(&self.link, "");
            }
            Act::BotTest => util::thread("telegram", || {
                let _ = crate::telegram::send(tr("This is what a reminder looks like."));
            }),
            Act::BotOff => {
                crate::telegram::disconnect();
                self.st.telegram = Default::default();
                self.dirty |= topic::ALL;
            }
            Act::PandaOff => {
                crate::esports::forget();
                self.st.panda = false;
                self.dirty |= topic::ALL;
            }
            Act::Leave => {
                // It asks, ends this copy and puts everything back.
                if let Err(e) = std::env::current_exe().and_then(|e| std::process::Command::new(e).arg("--uninstall").spawn()) {
                    self.say(tr("Remove Darial UI"), &e.to_string());
                }
            }
            Act::YandexOff => {
                crate::weather::forget();
                self.st.yandex = crate::weather::state();
                self.st.weathers.retain(|w| w.1.from != smooth_core::forecast::Origin::Yandex);
                self.weigh();
                self.dirty |= topic::ALL;
            }
            Act::Backup => {
                let link = self.link.clone();
                let d = smooth_core::date::Date::of(self.st.now);
                let day = format!("{:04}-{:02}-{:02}", d.y, d.m, d.d);
                util::thread("backup", move || {
                    if let Some(r) = crate::backup::save(&day) {
                        link.send(crate::jobs::Msg::Saved(r));
                    }
                });
            }
            Act::Restore => {
                // What is on the screen but not yet in a file is part of the backup too, the next time.
                self.save();
                let link = self.link.clone();
                util::thread("backup", move || {
                    if let Some(r) = crate::backup::choose() {
                        link.send(crate::jobs::Msg::Backup(r));
                    }
                });
            }
            Act::RestartExplorer => util::thread("explorer", || {
                let mut pids: Vec<u32> = taskbar::explorer_bars().into_iter().map(wins::pid).collect();
                pids.dedup();
                for p in pids {
                    wins::end(p);
                }
                // Windows usually starts it again by itself.
                std::thread::sleep(Duration::from_secs(3));
                if taskbar::explorer_bars().is_empty() {
                    util::run("explorer.exe", "", false);
                }
            }),
        }
        if done {
            self.leave_menu();
        }
    }

    fn windows_of(&self, id: &str, monitor: isize) -> Vec<isize> {
        self.st.windows_on(id, monitor).iter().map(|w| w.hwnd).collect()
    }
    /// A click on an app: start it, bring it forward, put it away, or go to its next window.
    fn app(&mut self, id: &str, monitor: isize) {
        let w = self.windows_of(id, monitor);
        let front = w.iter().position(|h| *h == self.st.active);
        let away = front.is_some_and(|i| self.st.wins.iter().any(|x| x.hwnd == w[i] && x.minimized));
        let Some(first) = w.first().copied() else {
            return self.wake(id);
        };
        match front.filter(|_| !away) {
            Some(i) if w.len() == 1 => {
                self.close(false);
                self.poke(id, Poke::Dip);
                wins::minimize(w[i]);
            }
            Some(_) => {
                self.close(false);
                self.poke(id, Poke::Hop(STEP));
                // The one at the very back comes next, so clicking again goes through all of them.
                wins::activate(*w.last().unwrap());
            }
            None => {
                self.close(false);
                self.poke(id, Poke::Hop(STEP));
                wins::activate(first);
            }
        }
    }
    /// A click on something an app said: bring it forward. Unlike a click on its icon, this never puts it away.
    fn show(&mut self, id: &str) {
        // On whatever screen it is.
        let all: Vec<isize> = self.st.wins.iter().filter(|w| self.st.owner.get(&w.hwnd).is_some_and(|o| o == id)).map(|w| w.hwnd).collect();
        let Some(w) = smooth_core::tasks::to_show(&all, self.st.active) else {
            return self.wake(id);
        };
        self.close(false);
        self.poke(id, Poke::Hop(STEP));
        wins::activate(w);
    }
    /// The icon in the notification area of an app that is running without a window. Starting such a
    /// program once more may give a second one that knows nothing of the first.
    fn hiding(&self, id: &str) -> Option<tray::Icon> {
        let apps: Vec<(&str, &str)> = self.st.apps.iter().map(|a| (a.id.as_str(), a.target.as_str())).collect();
        let mine = |t: &&tray::Icon| {
            let pid = tray::owner_pid(t);
            if pid == 0 || wins::is_shell(pid) {
                return false;
            }
            let Some(exe) = util::process_path(pid) else { return false };
            exe.eq_ignore_ascii_case(id) || smooth_core::tasks::match_app("", &exe, &apps).is_some_and(|i| apps[i].0 == id)
        };
        self.st.tray.iter().filter(|t| !t.of_windows()).find(mine).cloned()
    }
    /// Bring back what is hiding, or start it.
    fn wake(&mut self, id: &str) {
        let asks = |t: &tray::Icon| !self.silent.contains(id) && !util::process_path(tray::owner_pid(t)).is_some_and(|e| smooth_core::tasks::click_opens_menu(&e));
        let Some(icon) = self.hiding(id).filter(asks) else { return self.launch(id.to_string(), false) };
        self.expect();
        self.close(false);
        self.starts(id);
        let (x, y) = self.last;
        tray::click(&icon, tray::Click::Left, x, y, RECT { left: x - 12, top: y - 12, right: x + 12, bottom: y + 12 });
        // Not every icon opens a window when it is clicked.
        self.waking = Some(id.to_string());
        self.later(Tick::Waking, 1500);
    }
    /// The icon had its time to answer.
    pub fn woken(&mut self) {
        let Some(id) = self.waking.take() else { return };
        self.windows();
        if !self.st.owner.values().any(|o| *o == id) {
            self.silent.insert(id.clone());
            util::thread("launch", move || {
                apps::launch(&id, false);
            });
        }
    }
    fn launch(&mut self, id: String, admin: bool) {
        self.expect();
        self.close(false);
        self.starts(&id);
        util::thread("launch", move || {
            apps::launch(&id, admin);
        });
    }
    fn timer(&mut self, secs: i64, focus: bool) {
        self.st.timer = Some(Timer { total: secs, ends: Instant::now() + Duration::from_secs(secs.max(1) as u64), paused: None, focus });
        self.cancel(Tick::Second);
        self.dirty |= topic::TIMER;
        if self.panel() == Some(&What::Start) {
            self.close(true);
        }
    }
    fn dismiss(&mut self, id: u32) {
        if id != 0 {
            self.to.notes(notify::Cmd::Remove(id));
            self.st.notes.retain(|n| n.id != id);
        }
        if self.st.toast.as_ref().is_some_and(|t| t.note.id == id) {
            self.st.toast = None;
        }
        self.dirty |= topic::NOTES;
    }
    fn tray_icon(&mut self, i: usize, at: At, c: tray::Click) {
        // Keyboard users can have their pointer on an entirely different monitor.
        if let (Some(t), Some(screen)) = (self.st.tray.get(i).cloned(), self.screen(at.monitor)) {
            let point = |x: f32, y: f32| (screen.m.x + (x * screen.scale).round() as i32, screen.m.y + (y * screen.scale).round() as i32);
            let (x, y) = point(at.x, at.y);
            let ((left, top), (right, bottom)) = (point(at.from.x, at.from.y), point(at.from.right(), at.from.bottom()));
            // Some programs open their menu with the left button too.
            if c == tray::Click::Right || self.shown.panel.is_none() {
                self.begin_tray_menu(screen.input, t.hwnd, tray::owner_pid(&t));
            }
            tray::click(&t, c, x, y, RECT { left, top, right, bottom });
        }
    }
    pub fn copy(&self, t: &str) -> bool {
        // Automatic checks leave the user's clipboard alone.
        if self.run.hands_off {
            return true;
        }
        clipboard::write(self.link_host(), &clipboard::Clip::Text(t.into()))
    }
    fn copy_code(&self, t: &str) -> bool {
        self.run.hands_off || clipboard::write_secret(self.link_host(), t)
    }
    fn todos_changed(&mut self) {
        self.unsaved.todos = true;
        self.after(Tick::Save, 500);
        self.dirty |= topic::LISTS;
    }
    fn events_changed(&mut self) {
        self.unsaved.own = true;
        self.after(Tick::Save, 500);
        self.dirty |= topic::AGENDA;
    }

    fn support(&mut self, t: smooth_core::matches::Team) {
        use smooth_core::config::Island;
        self.st.drafts.insert(Field::Team, TextBox::default());
        self.set_field(None);
        self.st.teams_found.clear();
        self.set(|c| {
            if !c.matches.teams.iter().any(|x| x.id == t.id) {
                c.matches.teams.push(t);
            }
            if !c.bar.order.contains(&Island::Matches) {
                c.bar.order.push(Island::Matches);
            }
        });
    }

    /// Enter in a field, or the button next to it.
    /// Change what is pinned in Start.
    pub fn shelve(&mut self, f: impl FnOnce(&mut smooth_core::shelf::Shelf)) {
        let mut s = crate::views::start::shelf(&self.st);
        let was = s.clone();
        f(&mut s);
        if self.st.folder.as_ref().is_some_and(|f| !s.folders.contains_key(f)) {
            self.st.folder = None;
        }
        if s != was {
            self.set(|c| (c.bar.start_pins, c.bar.start_folders) = (Some(s.pins), s.folders));
        }
        self.dirty |= topic::VIEW;
    }
    pub fn submit(&mut self, f: Field) {
        let text = self.st.draft(f).trim().to_string();
        let clear = |a: &mut App| {
            a.st.drafts.insert(f, TextBox::default());
            a.dirty |= topic::EDIT;
        };
        match f {
            Field::Search | Field::Filter | Field::Clips => {}
            Field::Folder => self.set_field(Some(Field::Search)),
            Field::Todo | Field::Agenda => {
                let today = self.st.today();
                // On another day's page a day has to be named only to mean a different one.
                let page = if f == Field::Agenda { self.st.day } else { today };
                let Some(e) = quickadd::parse(&text, today, page) else { return };
                let day = e.day;
                match (f, e.minutes) {
                    (Field::Todo, None) => {
                        self.st.todos.push(Todo { text: e.title, done: false, day });
                        self.todos_changed();
                    }
                    (_, m) => {
                        self.st.own.push(OwnEvent { title: e.title, start: day.at(m.unwrap_or(0)) });
                        self.events_changed();
                        if f == Field::Todo {
                            self.st.day = day;
                        }
                    }
                }
                clear(self);
            }
            Field::Timer => {
                if let Some(s) = quickadd::duration(&text) {
                    clear(self);
                    self.set_field(None);
                    self.timer(s, false);
                }
            }
            Field::WifiPassword => {
                if let Some(ssid) = self.st.wifi_ask.take() {
                    let _ = self.to.net.send(net::Cmd::Connect(ssid, Some(self.st.draft(f).to_string())));
                }
                clear(self);
                self.set_field(None);
                self.dirty |= topic::VIEW;
            }
            Field::Town => {
                if let Some(t) = self.st.towns.first().cloned() {
                    clear(self);
                    self.set_field(None);
                    self.set(|c| c.weather.town = Some(t));
                }
            }
            Field::Calendar => {
                if let Some(url) = smooth_core::feeds::calendar(&text) {
                    clear(self);
                    self.set_field(None);
                    self.set(|c| {
                        if !c.feeds.calendars.contains(&url) {
                            c.feeds.calendars.push(url)
                        }
                    });
                } else if !text.is_empty() {
                    self.say(tr("Only addresses that start with https:// work"), "");
                }
            }
            Field::Rate => match smooth_core::rates::code(&text).filter(|c| self.st.rates.known(c)) {
                Some(new) => {
                    clear(self);
                    self.set_field(None);
                    self.set(|c| {
                        if !c.rates.codes.contains(&new) {
                            c.rates.codes.push(new)
                        }
                    });
                }
                None if text.is_empty() => {}
                None => self.say(tr("There is no rate for this"), "GBP, JPY, SOL"),
            },
            Field::Team => {
                if let Some(t) = self.st.teams_found.first().cloned() {
                    self.support(t.team);
                }
            }
            Field::News => match smooth_core::news::channel(&text, tr("Other")) {
                Some(new) => {
                    clear(self);
                    self.set_field(None);
                    self.set(|c| {
                        c.news.channels.retain(|x| !x.name.eq_ignore_ascii_case(&new.name));
                        c.news.channels.push(new);
                    });
                }
                None => self.say(tr("This is not the name of a channel"), "@name"),
            },
            Field::Bot => {
                clear(self);
                self.set_field(None);
                self.st.telegram_busy = true;
                crate::telegram::connect(&self.link, &text);
                self.forget_key(text.trim());
            }
            Field::Yandex => {
                clear(self);
                self.set_field(None);
                self.st.yandex_busy = true;
                crate::weather::connect(&self.link, &text, self.st.cfg.weather.town.as_ref());
                self.forget_key(text.trim());
            }
            Field::Panda => {
                clear(self);
                self.set_field(None);
                self.st.panda_busy = true;
                crate::esports::connect(&self.link, &text);
                self.forget_key(text.trim());
            }
            Field::Limits => {
                // Explorer copies paths in quotes.
                let from = text.trim().trim_matches('"').to_string();
                if from.starts_with("http://") {
                    self.say(tr("Only addresses that start with https:// work"), "");
                } else if from.starts_with("https://") || std::path::Path::new(&from).is_file() {
                    clear(self);
                    self.set_field(None);
                    self.set(|c| {
                        if !c.ai.sources.contains(&from) {
                            c.ai.sources.push(from)
                        }
                    });
                } else if !from.is_empty() {
                    self.say(tr("There is no such file"), &from);
                }
            }
            Field::Name | Field::Font | Field::Github => self.set_field(None),
        }
    }
    /// Fields that hold a setting take effect when they are left.
    pub fn commit_field(&mut self) {
        let Some(f) = self.st.field else { return };
        let t = self.st.draft(f).trim().to_string();
        match f {
            Field::Name => self.set(|c| c.general.name = t),
            Field::Font => self.set(|c| c.look.font = t),
            Field::Github => {
                let name = feeds::github_user(&t).to_string();
                self.set(|c| c.feeds.github = name)
            }
            _ => {}
        }
    }

    /// The colour under the pointer, and the click that takes it.
    pub fn picked(&mut self, p: Option<(smooth_core::color::Color, i32, i32, bool)>) {
        self.shown.picker = None;
        self.dirty |= topic::VIEW;
        let Some((c, x, y, taken)) = p else { return };
        let hex = c.hex();
        if taken {
            self.copy(&hex);
            // Our own copies do not come by like those of others.
            if self.st.cfg.feeds.clipboard {
                self.keep(StashKind::Text(hex.clone()));
            }
            self.say(tr("Copied"), &hex);
        } else {
            self.cursor_tip(hex, x, y);
        }
    }

    /// To-dos ticked off before today have done their duty.
    pub fn tidy(&mut self) {
        let today = self.st.today();
        self.st.todos.retain(|t| !(t.done && t.day < today));
        let old = self.st.now - 90 * 86400;
        self.st.own.retain(|e| e.start > old);
    }
}
