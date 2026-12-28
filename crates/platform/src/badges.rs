//! The numbers of Store apps. They do not talk to the taskbar about them: Windows keeps them in the list of its notifications.
use crate::notify::{database, stamp};
use crate::sqlite::Db;
use crate::Post;
use smooth_core::looks::Looks;
use smooth_core::toast::badge;
use std::collections::HashMap;
use std::ffi::CStr;
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::time::Duration;

/// What to write on the badge, by app. Nothing for one without a number. The ids are in small letters.
pub type Numbers = HashMap<String, String>;

fn read(db: &Db) -> Option<Numbers> {
    const ALL: &CStr = c"SELECT h.PrimaryId, n.Payload FROM Notification n JOIN NotificationHandler h ON h.RecordId = n.HandlerId WHERE n.Type = 'badge' ORDER BY n.ArrivalTime";
    let rows = db.rows(ALL, 0)?;
    let mut out = Numbers::new();
    for [app, xml] in rows.into_iter().filter_map(|r| <[String; 2]>::try_from(r).ok()) {
        // The last one counts, also when it takes the number away.
        match badge(&xml) {
            Some(b) => out.insert(app.to_lowercase(), b),
            None => out.remove(&app.to_lowercase()),
        };
    }
    Some(out)
}

/// Goes on until what it returns is dropped.
pub fn start(post: Post<Numbers>) -> Sender<()> {
    let (tx, rx) = channel();
    crate::util::thread("badges", move || {
        let mut last = Numbers::new();
        let mut looks = Looks::default();
        loop {
            // Off in the settings of Windows: none, until it is on again.
            let wanted = crate::tray::wanted();
            if !wanted {
                looks = Looks::default();
            }
            let now = if !wanted {
                Some(Numbers::new())
            } else if looks.due(stamp()) {
                database().and_then(|p| read(&Db::open(&p)?))
            } else {
                None
            };
            // When it cannot be read just now, what was there stays.
            if let Some(now) = now.filter(|n| *n != last) {
                last.clone_from(&now);
                post(now);
            }
            if rx.recv_timeout(Duration::from_millis(1500)) == Err(RecvTimeoutError::Disconnected) {
                break;
            }
        }
    });
    tx
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn a_list_that_looks_different_is_refused() {
        assert!(read(&Db::open(Path::new(":memory:")).unwrap()).is_none());
    }
    #[test]
    #[ignore = "reads the list of this computer"]
    fn the_real_list_can_be_read() {
        let p = database().unwrap();
        println!("{:?}", read(&Db::open(&p).unwrap()).unwrap());
    }
}
