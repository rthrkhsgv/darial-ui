//! What is playing, from whichever app plays it.
use crate::image::{self, Pixels};
use crate::Post;
use std::sync::mpsc::{channel, Sender};
use std::sync::Arc;
use std::time::Instant;
use windows::core::*;
use windows::Foundation::TypedEventHandler;
use windows::Media::Control::*;
use windows::Storage::Streams::*;

type Session = GlobalSystemMediaTransportControlsSession;
type Manager = GlobalSystemMediaTransportControlsSessionManager;

#[derive(Clone, Debug)]
pub struct Track {
    pub app: String,
    pub title: String,
    pub artist: String,
    pub cover: Option<Arc<Pixels>>,
    pub playing: bool,
    /// Seconds at the moment `at`.
    pub position: f64,
    pub duration: f64,
    pub at: Instant,
    pub can_next: bool,
    pub can_prev: bool,
    pub can_seek: bool,
    /// How many apps offer something to play.
    pub sources: usize,
}
impl Track {
    /// A video in a chat, say: it comes from nobody and leads nowhere. Windows takes it for a player like any other.
    pub fn is_clip(&self) -> bool {
        self.artist.is_empty() && !self.can_next && !self.can_prev
    }
    pub fn now(&self) -> f64 {
        let p = self.position + if self.playing { self.at.elapsed().as_secs_f64() } else { 0.0 };
        if self.duration > 0.0 {
            p.min(self.duration)
        } else {
            p
        }
    }
}
impl PartialEq for Track {
    fn eq(&self, o: &Self) -> bool {
        let same_cover = match (&self.cover, &o.cover) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (a, b) => a.is_none() && b.is_none(),
        };
        same_cover
            && (&self.app, &self.title, &self.artist, self.playing, self.duration, self.can_next, self.can_prev, self.can_seek, self.sources)
                == (&o.app, &o.title, &o.artist, o.playing, o.duration, o.can_next, o.can_prev, o.can_seek, o.sources)
            && (self.now() - o.now()).abs() < 1.5
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cmd {
    /// Sessions came or went; look again.
    Sessions,
    /// Something about the current one changed.
    Changed,
    /// Title or cover changed.
    Song,
    Toggle,
    Next,
    Prev,
    Seek(f64),
    /// Follow another app that has something to play: the next one, or that many further.
    Other(i32),
    Players,
    Preview(u64, Button),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Button {
    Previous,
    Play,
    Pause,
    Next,
}

/// Window previews need only the transport state, even for players that are not current.
#[derive(Clone, Debug, PartialEq)]
pub struct Player {
    pub key: u64,
    pub app: String,
    pub playing: bool,
    pub can_play_pause: bool,
    pub can_prev: bool,
    pub can_next: bool,
}

struct Transport {
    key: u64,
    app: String,
    session: Session,
    token: i64,
}
impl Transport {
    fn new(key: u64, session: Session, tx: &Sender<Cmd>) -> Result<Self> {
        let app = session.SourceAppUserModelId()?.to_string();
        let tx = tx.clone();
        let token = session.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
            let _ = tx.send(Cmd::Players);
            Ok(())
        }))?;
        Ok(Self { key, app, session, token })
    }

    fn state(&self) -> Result<Player> {
        let info = self.session.GetPlaybackInfo()?;
        let c = info.Controls()?;
        let playing = info.PlaybackStatus()? == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing;
        Ok(Player {
            key: self.key,
            app: self.app.clone(),
            playing,
            can_play_pause: c.IsPlayPauseToggleEnabled()? || if playing { c.IsPauseEnabled()? } else { c.IsPlayEnabled()? },
            can_prev: c.IsPreviousEnabled()?,
            can_next: c.IsNextEnabled()?,
        })
    }

    fn press(&self, button: Button) -> Result<()> {
        let s = &self.session;
        let info = s.GetPlaybackInfo()?;
        let c = info.Controls()?;
        let playing = info.PlaybackStatus()? == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing;
        match button {
            Button::Previous if c.IsPreviousEnabled()? => {
                s.TrySkipPreviousAsync()?;
            }
            Button::Next if c.IsNextEnabled()? => {
                s.TrySkipNextAsync()?;
            }
            Button::Pause if playing && c.IsPauseEnabled()? => {
                s.TryPauseAsync()?;
            }
            Button::Play if !playing && c.IsPlayEnabled()? => {
                s.TryPlayAsync()?;
            }
            Button::Play | Button::Pause if playing == (button == Button::Pause) && c.IsPlayPauseToggleEnabled()? => {
                s.TryTogglePlayPauseAsync()?;
            }
            _ => {}
        }
        Ok(())
    }
}
impl Drop for Transport {
    fn drop(&mut self) {
        let _ = self.session.RemovePlaybackInfoChanged(self.token);
    }
}

/// Windows also announces a refresh when only the current player changes. Keep each
/// transport's key and event subscription for the same COM session, even after a reorder.
/// A replacement from the same app must get a fresh key so stale clicks cannot reach it.
fn refresh_transports<S: Eq, T>(transports: &mut Vec<T>, sessions: &[S], session: impl Fn(&T) -> &S, mut connect: impl FnMut(&S) -> Option<T>) {
    let mut previous = std::mem::take(transports);
    *transports = sessions
        .iter()
        .filter_map(|s| match previous.iter().position(|t| session(t) == s) {
            Some(i) => Some(previous.swap_remove(i)),
            None => connect(s),
        })
        .collect();
}

const TICKS: f64 = 1e7;
const COVER_CHUNK: u32 = 64 * 1024;
const COVER_MAX: usize = 20_000_000;

/// Reads a stream in chunks until EOF (`load` returns 0) or `max` bytes are exceeded.
fn read_chunks(max: usize, mut load: impl FnMut(u32) -> Option<u32>, mut read: impl FnMut(&mut [u8]) -> bool) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut buf = vec![0u8; COVER_CHUNK as usize];
    loop {
        let remain = max.checked_sub(out.len())?;
        let want = remain.min(buf.len()) as u32;
        if want == 0 {
            return None;
        }
        let n = load(want)? as usize;
        if n == 0 {
            return (!out.is_empty()).then_some(out);
        }
        if n > want as usize || out.len().saturating_add(n) > max {
            return None;
        }
        if !read(&mut buf[..n]) {
            return None;
        }
        out.extend_from_slice(&buf[..n]);
        if out.len() == max {
            return (load(1)? == 0).then_some(out);
        }
    }
}

fn cover(r: &IRandomAccessStreamReference) -> Option<Pixels> {
    let s = r.OpenReadAsync().ok()?.join().ok()?;
    if matches!(s.Size(), Ok(n) if n > COVER_MAX as u64) {
        return None;
    }
    let rd = DataReader::CreateDataReader(&s.GetInputStreamAt(0).ok()?).ok()?;
    let b = read_chunks(COVER_MAX, |want| rd.LoadAsync(want).ok()?.join().ok(), |dst| rd.ReadBytes(dst).is_ok())?;
    image::decode(&b, 400).ok()
}

struct Watch {
    session: Session,
    tokens: [i64; 3],
}
impl Watch {
    fn new(session: Session, tx: &Sender<Cmd>) -> Result<Watch> {
        let send = |c: Cmd| {
            let tx = tx.clone();
            move || {
                let _ = tx.send(c);
                Ok(())
            }
        };
        let (a, b, c) = (send(Cmd::Song), send(Cmd::Changed), send(Cmd::Changed));
        let tokens = [
            session.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| a()))?,
            session.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| b()))?,
            session.TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| c()))?,
        ];
        Ok(Watch { session, tokens })
    }
}
impl Drop for Watch {
    fn drop(&mut self) {
        let _ = self.session.RemoveMediaPropertiesChanged(self.tokens[0]);
        let _ = self.session.RemovePlaybackInfoChanged(self.tokens[1]);
        let _ = self.session.RemoveTimelinePropertiesChanged(self.tokens[2]);
    }
}

fn read(s: &Session, song: &(String, String, Option<Arc<Pixels>>), sources: usize) -> Result<Track> {
    let i = s.GetPlaybackInfo()?;
    let c = i.Controls()?;
    let t = s.GetTimelineProperties()?;
    let playing = i.PlaybackStatus()? == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing;
    let end = t.EndTime()?.Duration as f64 / TICKS - t.StartTime()?.Duration as f64 / TICKS;
    // The position is as old as its timestamp says.
    let stamp = t.LastUpdatedTime()?.UniversalTime as f64 / TICKS - 11_644_473_600.0;
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
    let age = if playing && stamp > 1e9 { (now - stamp).clamp(0.0, 6.0 * 3600.0) } else { 0.0 };
    Ok(Track {
        app: s.SourceAppUserModelId()?.to_string(),
        title: song.0.clone(),
        artist: song.1.clone(),
        cover: song.2.clone(),
        playing,
        position: (t.Position()?.Duration as f64 / TICKS + age).max(0.0),
        duration: end.max(0.0),
        at: Instant::now(),
        can_next: c.IsNextEnabled()?,
        can_prev: c.IsPreviousEnabled()?,
        can_seek: c.IsPlaybackPositionEnabled()? && end > 0.0,
        sources,
    })
}

fn playing(s: &Session) -> bool {
    s.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()).is_ok_and(|s| s == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing)
}
/// Some apps keep a player open that has nothing in it.
fn titled(s: &Session) -> bool {
    s.TryGetMediaPropertiesAsync().and_then(|a| a.join()).and_then(|p| p.Title()).is_ok_and(|t: windows::core::HSTRING| !t.is_empty())
}
/// `by` players further among those that have something, in either direction and around the end.
fn step(at: usize, by: i32, filled: &[bool]) -> Option<usize> {
    let (n, way) = (filled.len(), by.signum() as i64);
    let mut i = at;
    for _ in 0..by.unsigned_abs() {
        i = (1..n as i64).map(|k| (i as i64 + way * k).rem_euclid(n as i64) as usize).find(|i| filled[*i])?;
    }
    (i != at).then_some(i)
}

/// Like `Track::is_clip`, for one that is not followed yet.
fn is_clip(s: &Session) -> bool {
    let leads = || s.GetPlaybackInfo()?.Controls().and_then(|c| Ok(c.IsNextEnabled()? || c.IsPreviousEnabled()?));
    let artist = || s.TryGetMediaPropertiesAsync()?.join()?.Artist();
    !leads().unwrap_or(false) && artist().is_ok_and(|a: windows::core::HSTRING| a.is_empty())
}

pub fn start(post: Post<Option<Track>>, post_players: Post<Vec<Player>>) -> Sender<Cmd> {
    let (tx, rx) = channel();
    let own = tx.clone();
    crate::util::thread("media", move || {
        let Ok(m) = Manager::RequestAsync().and_then(|a| a.join()) else { return };
        let send = own.clone();
        let _ = m.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| {
            let _ = send.send(Cmd::Sessions);
            Ok(())
        }));
        let send = own.clone();
        let _ = m.SessionsChanged(&TypedEventHandler::new(move |_, _| {
            let _ = send.send(Cmd::Sessions);
            Ok(())
        }));
        let mut watch: Option<Watch> = None;
        // The one the user has chosen, as it is and by name: a program can end it and start another.
        let mut picked: Option<(Session, String)> = None;
        let mut heard = 0;
        let mut loud: Vec<u64> = vec![];
        let mut song = (String::new(), String::new(), None);
        let mut cover_retried = false;
        let mut last: Option<Track> = None;
        let mut cmd = Cmd::Sessions;
        let mut transports = Vec::<Transport>::new();
        let mut players = Vec::new();
        let mut sequence = 0;
        let mut all: Vec<Session> = vec![];
        loop {
            if cmd == Cmd::Sessions {
                all = m.GetSessions().map(|v| v.into_iter().collect()).unwrap_or_default();
                refresh_transports(
                    &mut transports,
                    &all,
                    |t| &t.session,
                    |s| {
                        sequence += 1;
                        Transport::new(sequence, s.clone(), &own).ok()
                    },
                );
            }
            if let Cmd::Preview(key, button) = cmd {
                if let Some(p) = transports.iter().find(|p| p.key == key) {
                    let _ = p.press(button);
                }
            }
            if matches!(cmd, Cmd::Sessions | Cmd::Players) {
                let next: Vec<_> = transports.iter().filter_map(|p| p.state().ok()).collect();
                // What has just been started is what one listens to, unless the chosen one is playing itself.
                let now: Vec<u64> = next.iter().filter(|p| p.playing).map(|p| p.key).collect();
                let chosen = |k: &u64| picked.as_ref().is_some_and(|p| transports.iter().any(|t| t.key == *k && t.session == p.0));
                if now.iter().any(|k| !loud.contains(k)) && !now.iter().any(chosen) {
                    picked = None;
                }
                loud = now;
                if players != next {
                    players = next;
                    post_players(players.clone());
                }
            }
            let name = |s: &Session| s.SourceAppUserModelId().map(|h| h.to_string()).unwrap_or_default();
            if matches!(cmd, Cmd::Sessions | Cmd::Players | Cmd::Song | Cmd::Other(_)) {
                heard = all.iter().filter(|s| titled(s)).count();
            }
            if let Cmd::Other(by) = cmd {
                let at = watch.as_ref().and_then(|w| all.iter().position(|s| *s == w.session)).unwrap_or(0);
                let filled: Vec<bool> = all.iter().map(titled).collect();
                if let Some(s) = step(at, by, &filled).map(|i| &all[i]) {
                    picked = Some((s.clone(), name(s)));
                }
            }
            if matches!(cmd, Cmd::Sessions | Cmd::Other(_) | Cmd::Players) || watch.is_none() {
                let chosen = picked.as_ref().and_then(|p| all.iter().find(|s| **s == p.0).or_else(|| all.iter().find(|s| name(s) == p.1)).cloned()).or_else(|| {
                    // Music that is paused comes before a clip that was just played somewhere.
                    let now = m.GetCurrentSession().ok()?;
                    let music = if !playing(&now) && is_clip(&now) { all.iter().find(|s| !is_clip(s)).cloned() } else { None };
                    Some(music.unwrap_or(now))
                });
                let same = matches!((&watch, &chosen), (Some(w), Some(c)) if w.session == *c);
                if !same {
                    watch = chosen.and_then(|c| Watch::new(c, &own).ok());
                    cover_retried = false;
                    cmd = Cmd::Song;
                }
            }
            if let Some(w) = &watch {
                let s = &w.session;
                let _ = match cmd {
                    Cmd::Toggle => s.TryTogglePlayPauseAsync().map(|_| ()),
                    Cmd::Next => s.TrySkipNextAsync().map(|_| ()),
                    Cmd::Prev => s.TrySkipPreviousAsync().map(|_| ()),
                    Cmd::Seek(t) => s.TryChangePlaybackPositionAsync((t * TICKS) as i64).map(|_| ()),
                    _ => Ok(()),
                };
                if cmd == Cmd::Changed && !cover_retried && !song.0.is_empty() && song.2.is_none() {
                    cover_retried = true;
                    cmd = Cmd::Song;
                }
                if cmd == Cmd::Song {
                    if let Ok(p) = s.TryGetMediaPropertiesAsync().and_then(|a| a.join()) {
                        let title = p.Title().map(|t| t.to_string()).unwrap_or_default();
                        let artist = p.Artist().map(|t| t.to_string()).unwrap_or_default();
                        let new = p.Thumbnail().ok().and_then(|t| cover(&t));
                        if title != song.0 || artist != song.1 || new.is_some() {
                            cover_retried = false;
                        }
                        // Keep the same picture object when nothing changed, so nothing is redrawn.
                        let keep = song.0 == title && song.1 == artist && song.2.as_deref() == new.as_ref();
                        if !keep {
                            song = (title, artist, new.map(Arc::new));
                        }
                    }
                }
            } else {
                song = Default::default();
                cover_retried = false;
            }
            let now = watch.as_ref().and_then(|w| read(&w.session, &song, heard).ok()).filter(|t| !t.title.is_empty());
            // Once it is over there is nothing to come back to.
            let now = now.filter(|t| t.playing || !t.is_clip() || picked.as_ref().is_some_and(|p| p.1 == t.app));
            if now != last {
                last = now.clone();
                post(now);
            }
            cmd = match rx.recv() {
                Ok(c) => c,
                Err(_) => break,
            };
            // Players announce every change several times over.
            while cmd == Cmd::Changed {
                match rx.try_recv() {
                    Ok(c) => cmd = c,
                    Err(_) => break,
                }
            }
        }
    });
    tx
}

#[test]
fn refresh_keeps_transport_keys_only_for_surviving_sessions() {
    // A fake session is (app, instance). Two instances of Spotify have different identities.
    type Id = (&'static str, u32);
    let spotify = ("Spotify", 1);
    let other = ("Other", 1);
    let replacement = ("Spotify", 2);
    let mut transports = vec![(spotify, 1), (other, 2)];
    let mut sequence = 2;
    let mut refresh = |transports: &mut Vec<(Id, u64)>, sessions: &[Id]| {
        refresh_transports(
            transports,
            sessions,
            |t| &t.0,
            |s| {
                sequence += 1;
                Some((*s, sequence))
            },
        );
    };
    refresh(&mut transports, &[other, spotify]);
    assert_eq!(transports, [(other, 2), (spotify, 1)]);
    refresh(&mut transports, &[replacement, other]);
    assert_eq!(transports, [(replacement, 3), (other, 2)]);
    refresh(&mut transports, &[]);
    assert!(transports.is_empty());
    refresh(&mut transports, &[replacement]);
    assert_eq!(transports, [(replacement, 4)]);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stream_of(chunks: &'static [&'static [u8]], max: usize) -> Option<Vec<u8>> {
        let mut idx = 0usize;
        let mut pos = 0usize;
        let pending = std::cell::Cell::new(&[][..]);
        read_chunks(
            max,
            |want| {
                while idx < chunks.len() && pos >= chunks[idx].len() {
                    idx += 1;
                    pos = 0;
                }
                if idx >= chunks.len() {
                    return Some(0);
                }
                let take = (chunks[idx].len() - pos).min(want as usize);
                pending.set(&chunks[idx][pos..pos + take]);
                pos += take;
                Some(take as u32)
            },
            |dst| {
                let data = pending.get();
                if dst.len() != data.len() {
                    return false;
                }
                dst.copy_from_slice(data);
                true
            },
        )
    }

    #[test]
    fn read_chunks_handles_chunked_empty_and_oversized_streams() {
        assert_eq!(stream_of(&[b"ab", b"cde", b"", b"f"], 10), Some(b"abcdef".to_vec()));
        assert_eq!(stream_of(&[b"abcd"], 4), Some(b"abcd".to_vec()));
        assert_eq!(stream_of(&[b"abc", b"de"], 4), None);
        assert_eq!(stream_of(&[], 10), None);
        assert_eq!(stream_of(&[b""], 10), None);
        assert_eq!(read_chunks(10, |_| Some(11), |_| true), None);
        assert_eq!(read_chunks(10, |_| Some(2), |_| false), None);
    }
}

#[cfg(test)]
mod clips {
    use super::*;
    #[test]
    fn the_wheel_goes_round_and_skips_empty_players() {
        let all = [true, false, true, true];
        assert_eq!([step(0, 1, &all), step(2, 1, &all), step(3, 1, &all)], [Some(2), Some(3), Some(0)]);
        assert_eq!([step(0, -1, &all), step(2, -1, &all), step(0, 2, &all)], [Some(3), Some(0), Some(3)]);
        // Nowhere to go.
        assert_eq!([step(0, 1, &[true]), step(0, 1, &[true, false]), step(0, 1, &[])], [None; 3]);
    }
    #[test]
    fn a_clip_comes_from_nobody_and_leads_nowhere() {
        let track = |artist: &str, can_next: bool| Track {
            app: "x".into(),
            title: "x".into(),
            artist: artist.into(),
            cover: None,
            playing: false,
            position: 0.0,
            duration: 0.0,
            at: Instant::now(),
            can_next,
            can_prev: false,
            can_seek: false,
            sources: 1,
        };
        assert!(track("", false).is_clip());
        assert!(!track("Somebody", false).is_clip(), "a radio station has no next");
        assert!(!track("", true).is_clip(), "a file in a playlist can have no artist");
    }
}
