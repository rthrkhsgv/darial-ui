//! What the parts on the desktop get from the program: the language, the net, the typeface, the town.
use smooth_core::config::{Config, Glass, Units};
use smooth_core::date::Date;
use smooth_core::i18n;
use smooth_platform::{util, web};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

fn date(y: i32, m: u8, d: u8) -> Date {
    Date { y, m, d }
}
/// The file of an installed typeface. Windows lists them by their names.
fn font_file(family: &str) -> Option<std::path::PathBuf> {
    const LIST: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Fonts";
    if family.trim().is_empty() {
        return None;
    }
    let dir = std::path::PathBuf::from(std::env::var_os("WINDIR")?).join("Fonts");
    for root in [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER] {
        for tail in ["", " Regular", " Variable", " Medium"] {
            for kind in ["TrueType", "OpenType"] {
                if let Some(f) = util::reg_text(root, LIST, &format!("{family}{tail} ({kind})")) {
                    // Fonts of one user are listed with the whole path; `join` then takes that one.
                    return Some(dir.join(f)).filter(|f| f.exists() && f.extension().is_some_and(|e| !e.eq_ignore_ascii_case("ttc")));
                }
            }
        }
    }
    None
}

/// Has to happen before a part starts, in its own process.
pub fn help() {
    let cfg = Config::load(&crate::app::file("config.toml"));
    let sys = util::system_look();
    i18n::set_language(i18n::resolve(&cfg.general.language, sys.language));
    smooth_desk::say::help(smooth_desk::say::Help {
        tr: i18n::tr,
        code: i18n::language_code,
        month_year: |y, m| i18n::month_year(date(y, m, 1)),
        long_date: |y, m, d| i18n::long_date(date(y, m, d)),
        weekday_short: i18n::weekday_short,
        plural: i18n::plural,
        span: i18n::span,
        get: |url| web::get(url).ok(),
        weather: crate::weather::cities,
        town: || {
            crate::win::call(crate::win::Call::Weather);
        },
        tell: crate::telegram::send,
        digest: cfg.feeds.digest,
        world: || {
            crate::win::call(crate::win::Call::World);
        },
        turn: || {
            crate::win::call(crate::win::Call::Turn);
        },
        liquid: (cfg.look.glass == Glass::Liquid && sys.transparency).then_some(cfg.look.veil),
        turns: cfg.desktop.world_turns,
        speed: cfg.desktop.world_speed,
        font: font_file(&cfg.look.font),
        half: !sys.h24,
        fahrenheit: cfg.weather.units == Units::Fahrenheit,
        home: cfg.weather.town.map(|t| (t.name, t.lat as f32, t.lon as f32)),
    });
}
