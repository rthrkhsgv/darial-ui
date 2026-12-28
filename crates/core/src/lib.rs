//! Everything the shell decides without asking Windows. All of it is unit-tested.
pub mod agents;
pub mod badge;
pub mod bubble;
pub mod calc;
pub mod charge;
pub mod codes;
pub mod config;
pub mod date;
pub mod drag_hover;
pub mod edit;
pub mod feeds;
pub mod forecast;
pub mod i18n;
pub mod ics;
pub mod judge;
pub mod jump;
pub mod layout;
pub mod leagues;
pub mod looks;
pub mod matches;
pub mod news;
pub mod quickadd;
pub mod rates;
pub mod release;
pub mod removal;
pub mod scene;
pub mod search;
pub mod shelf;
pub mod sports;
pub mod stash;
pub mod store;
pub mod tasks;
pub mod toast;
pub mod tray_menu;
pub mod usage;

pub use smooth_shapes::{color, geom, rect, Rect};

/// The one place the product name lives.
pub const APP: &str = "Darial UI";
/// The folder of its data. Without a space: a command of Claude Code runs from there, in any shell.
pub const FOLDER: &str = "DarialUI";
