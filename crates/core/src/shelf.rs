//! What is pinned in Start, with folders: dropping one app on another puts both into one.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Folder {
    pub name: String,
    pub apps: Vec<String>,
}
/// A folder is pinned under this and its number. No app is called like that.
const MARK: &str = "folder:";
pub fn is_folder(id: &str) -> bool {
    id.starts_with(MARK)
}

/// Where something is let go.
#[derive(Clone, Debug, PartialEq)]
pub enum Aim {
    /// On top of this one.
    Onto(String),
    /// Beside this one: after it, or before.
    Beside(String, bool),
    /// At the end, where nothing is.
    End,
    /// Out of the open folder.
    Out,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shelf {
    pub pins: Vec<String>,
    pub folders: BTreeMap<String, Folder>,
}
impl Shelf {
    pub fn new(pins: Vec<String>, folders: &BTreeMap<String, Folder>) -> Shelf {
        let mut s = Shelf { pins, folders: folders.clone() };
        s.tidy();
        s
    }
    /// The settings can be written by hand: every app is in one place, every folder is pinned and has something in it.
    fn tidy(&mut self) {
        let mut seen = std::collections::HashSet::new();
        self.folders.retain(|k, _| is_folder(k));
        for f in self.folders.values_mut() {
            f.apps.retain(|a| !is_folder(a) && seen.insert(a.clone()));
        }
        self.folders.retain(|_, f| !f.apps.is_empty());
        let folders = &self.folders;
        self.pins.retain(|p| if is_folder(p) { folders.contains_key(p) && seen.insert(p.clone()) } else { seen.insert(p.clone()) });
        for k in self.folders.keys() {
            if !self.pins.contains(k) {
                self.pins.push(k.clone());
            }
        }
    }
    pub fn holds(&self, app: &str) -> bool {
        self.pins.iter().any(|p| p == app) || self.home(app).is_some()
    }
    /// The folder an app is in.
    pub fn home(&self, app: &str) -> Option<&str> {
        self.folders.iter().find(|f| f.1.apps.iter().any(|a| a == app)).map(|f| f.0.as_str())
    }
    /// What is shown: the pins, or what is in the open folder.
    pub fn list(&self, open: Option<&str>) -> &[String] {
        match open.and_then(|f| self.folders.get(f)) {
            Some(f) => &f.apps,
            None => &self.pins,
        }
    }
    /// Take an app away from wherever it is. A folder that is left empty goes.
    pub fn remove(&mut self, app: &str) {
        self.pins.retain(|p| p != app);
        for f in self.folders.values_mut() {
            f.apps.retain(|a| a != app);
        }
        self.tidy();
    }
    pub fn add(&mut self, app: &str) {
        if !self.holds(app) {
            self.pins.push(app.into());
        }
    }
    /// A new folder in the place of an app, with it inside.
    pub fn wrap(&mut self, app: &str, name: &str) -> String {
        let n = self.folders.keys().filter_map(|k| k[MARK.len()..].parse::<u32>().ok()).max().map_or(1, |n| n.saturating_add(1));
        let id = format!("{MARK}{n}");
        // Out of another folder, it goes beside that one.
        let at = match self.home(app).map(str::to_string) {
            Some(h) => self.pins.iter().position(|p| *p == h).map(|i| i + 1),
            None => self.pins.iter().position(|p| p == app),
        };
        let at = at.unwrap_or(self.pins.len());
        self.pins.insert(at, id.clone());
        self.pins.retain(|p| p != app);
        for f in self.folders.values_mut() {
            f.apps.retain(|a| a != app);
        }
        self.folders.insert(id.clone(), Folder { name: name.into(), apps: vec![app.into()] });
        self.tidy();
        id
    }
    pub fn put(&mut self, app: &str, folder: &str) {
        if is_folder(app) || !self.folders.contains_key(folder) || self.home(app) == Some(folder) {
            return;
        }
        // Not `remove`: the folder it comes from may be gone afterwards, this one must not.
        self.pins.retain(|p| p != app);
        for f in self.folders.values_mut() {
            f.apps.retain(|a| a != app);
        }
        if let Some(f) = self.folders.get_mut(folder) {
            f.apps.push(app.into());
        }
        self.tidy();
    }
    /// Out of its folder, to the place beside it.
    pub fn take_out(&mut self, app: &str) {
        let Some(home) = self.home(app).map(str::to_string) else { return };
        let at = self.pins.iter().position(|p| *p == home).map_or(self.pins.len(), |i| i + 1);
        self.pins.insert(at, app.into());
        if let Some(f) = self.folders.get_mut(&home) {
            f.apps.retain(|a| a != app);
        }
        self.tidy();
    }
    /// The apps of a folder take its place.
    pub fn dissolve(&mut self, folder: &str) {
        let (Some(at), Some(f)) = (self.pins.iter().position(|p| p == folder), self.folders.remove(folder)) else { return };
        self.pins.splice(at..=at, f.apps);
        self.tidy();
    }
    /// Let go of something that was dragged, while `open` is the folder that is shown.
    pub fn drop(&mut self, what: &str, aim: &Aim, open: Option<&str>, name: &str) {
        let open = open.filter(|f| self.folders.contains_key(*f));
        match (aim, open) {
            (Aim::Out, Some(_)) => self.take_out(what),
            (Aim::Out, None) => {}
            (Aim::Onto(t), _) if t == what || is_folder(what) => {}
            (Aim::Onto(t), _) if is_folder(t) => self.put(what, t),
            (Aim::Onto(t), None) => {
                let f = self.wrap(t, name);
                self.put(what, &f);
            }
            (Aim::Onto(_), Some(_)) => {}
            (Aim::End, Some(f)) => self.put(what, f),
            (Aim::End, None) => {
                self.pins.retain(|p| p != what);
                self.loose(what);
                self.pins.push(what.into());
                self.tidy();
            }
            (Aim::Beside(t, after), _) if t != what => {
                if is_folder(what) && open.is_some() {
                    return;
                }
                self.pins.retain(|p| p != what);
                if self.home(what) != open || open.is_none() {
                    self.loose(what);
                }
                let list = match open.and_then(|f| self.folders.get_mut(f)) {
                    Some(f) => &mut f.apps,
                    None => &mut self.pins,
                };
                list.retain(|p| p != what);
                let at = list.iter().position(|p| p == t).map_or(list.len(), |i| i + *after as usize);
                list.insert(at, what.into());
                self.tidy();
            }
            (Aim::Beside(..), _) => {}
        }
    }
    fn loose(&mut self, what: &str) {
        for f in self.folders.values_mut() {
            f.apps.retain(|a| a != what);
        }
    }
}

/// What the pointer means over a grid of `cols` columns with square-ish cells, `y` counted from its first row.
pub fn aim(list: &[String], cell: (f32, f32), cols: usize, (x, y): (f32, f32), what: &str, open: bool) -> Option<Aim> {
    if y < 0.0 {
        return open.then_some(Aim::Out);
    }
    if x < 0.0 || x >= cell.0 * cols as f32 {
        return None;
    }
    let (col, row) = ((x / cell.0) as usize, (y / cell.1) as usize);
    if row >= list.len().div_ceil(cols).max(1) {
        return None;
    }
    let Some(t) = list.get(row * cols + col) else { return Some(Aim::End) };
    if t == what {
        return None;
    }
    let part = x / cell.0 - col as f32;
    // Folders do not go into folders.
    let mixes = !open && !is_folder(what);
    Some(if mixes && (0.26..0.74).contains(&part) { Aim::Onto(t.clone()) } else { Aim::Beside(t.clone(), part > 0.5) })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn shelf(pins: &[&str]) -> Shelf {
        Shelf::new(pins.iter().map(|p| p.to_string()).collect(), &BTreeMap::new())
    }
    #[test]
    fn two_apps_make_a_folder() {
        let mut s = shelf(&["a", "b", "c", "d"]);
        s.drop("a", &Aim::Onto("c".into()), None, "Folder");
        assert_eq!(s.pins, ["b", "folder:1", "d"]);
        assert_eq!(s.folders["folder:1"], Folder { name: "Folder".into(), apps: vec!["c".into(), "a".into()] });
        s.drop("d", &Aim::Onto("folder:1".into()), None, "");
        assert_eq!((s.pins.clone(), s.list(Some("folder:1")).to_vec()), (vec!["b".into(), "folder:1".into()], vec!["c".to_string(), "a".into(), "d".into()]));
        // From the list of all apps, without having been pinned before.
        s.drop("new", &Aim::Onto("b".into()), None, "Other");
        assert_eq!(s.pins, ["folder:2", "folder:1"]);
        // Into each other they do not go.
        let before = s.clone();
        s.drop("folder:1", &Aim::Onto("folder:2".into()), None, "");
        s.drop("a", &Aim::Onto("a".into()), None, "");
        assert_eq!(s, before);
    }
    #[test]
    fn apps_move_within_and_out_of_a_folder() {
        let mut s = shelf(&["a", "b", "c", "d"]);
        let f = s.wrap("b", "F");
        s.put("c", &f);
        s.put("d", &f);
        s.drop("d", &Aim::Beside("b".into(), false), Some(&f), "");
        assert_eq!(s.folders[&f].apps, ["d", "b", "c"]);
        s.drop("a", &Aim::Beside("b".into(), true), Some(&f), "");
        assert_eq!((s.pins.clone(), s.folders[&f].apps.clone()), (vec![f.clone()], vec!["d".to_string(), "b".into(), "a".into(), "c".into()]));
        s.drop("b", &Aim::Out, Some(&f), "");
        assert_eq!(s.pins, [f.as_str(), "b"]);
        s.drop("d", &Aim::Beside("b".into(), true), None, "");
        assert_eq!((s.pins.clone(), s.folders[&f].apps.clone()), (vec![f.clone(), "b".into(), "d".into()], vec!["a".to_string(), "c".into()]));
        s.dissolve(&f);
        assert_eq!((s.pins.clone(), s.folders.len()), (["a", "c", "b", "d"].map(String::from).to_vec(), 0));
    }
    #[test]
    fn an_empty_folder_goes() {
        let mut s = shelf(&["a", "b"]);
        let f = s.wrap("a", "F");
        assert!(s.holds("a") && s.home("a") == Some(&f) && s.home("b").is_none());
        s.take_out("a");
        assert_eq!((s.pins.clone(), s.folders.len()), (vec!["a".to_string(), "b".into()], 0));
        let f = s.wrap("a", "F");
        s.remove("a");
        assert!(!s.holds("a") && !s.pins.contains(&f));
    }
    #[test]
    fn mends_what_was_written_by_hand() {
        let folders = BTreeMap::from([
            ("folder:7".to_string(), Folder { name: "x".into(), apps: vec!["a".into(), "a".into(), "folder:7".into()] }),
            ("folder:8".to_string(), Folder::default()),
            ("odd".to_string(), Folder { name: "y".into(), apps: vec!["z".into()] }),
        ]);
        let mut s = Shelf::new(["a", "b", "b", "folder:8", "folder:9"].map(String::from).to_vec(), &folders);
        assert_eq!((s.pins.clone(), s.folders["folder:7"].apps.clone()), (vec!["b".to_string(), "folder:7".into()], vec!["a".to_string()]));
        assert_eq!(s.wrap("b", ""), "folder:8");
    }
    #[test]
    fn the_middle_of_an_app_makes_a_folder_and_its_edges_a_place() {
        let list: Vec<String> = ["a", "b", "folder:1", "d"].map(String::from).to_vec();
        let at = |x: f32, y: f32, what: &str, open: bool| aim(&list, (100.0, 90.0), 3, (x, y), what, open);
        assert_eq!(at(150.0, 40.0, "a", false), Some(Aim::Onto("b".into())));
        assert_eq!(at(110.0, 40.0, "a", false), Some(Aim::Beside("b".into(), false)));
        assert_eq!(at(190.0, 40.0, "a", false), Some(Aim::Beside("b".into(), true)));
        assert_eq!(at(150.0, 40.0, "folder:1", false), Some(Aim::Beside("b".into(), false)));
        assert_eq!(at(150.0, 40.0, "a", true), Some(Aim::Beside("b".into(), false)));
        assert_eq!((at(50.0, 40.0, "a", false), at(250.0, 100.0, "a", false)), (None, Some(Aim::End)));
        assert_eq!((at(50.0, -5.0, "a", true), at(50.0, -5.0, "a", false), at(50.0, 190.0, "a", false), at(-1.0, 5.0, "a", false)), (Some(Aim::Out), None, None, None));
        assert_eq!(aim(&[], (100.0, 90.0), 3, (10.0, 10.0), "a", false), Some(Aim::End));
    }
}
