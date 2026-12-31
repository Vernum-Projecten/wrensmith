// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::env;
use std::ffi::OsString;
use std::time::Duration;

use ashpd::desktop::settings::Settings;
use async_io::Timer;
use futures_lite::future::{block_on, or};
use icu_datetime::fieldsets::T;
use icu_datetime::input::Time;
use icu_datetime::{DateTimeFormatterPreferences, NoCalendarFormatter};
use icu_locale_core::Locale;
use icu_locale_core::preferences::extensions::unicode::keywords::HourCycle;

use super::Wishes;

/// How long the desktop may take to answer.
const LIMIT: Duration = Duration::from_secs(1);

pub(super) fn without_the_desktop() -> Wishes {
    said_by(|name| env::var_os(name))
}

pub(super) fn everything() -> Wishes {
    let mut wishes = without_the_desktop();
    if is_gnome(&env::var("XDG_CURRENT_DESKTOP").unwrap_or_default()) {
        wishes.clock = clock_of_gnome().or(wishes.clock);
    }
    wishes
}

/// Reads the format for times, from the first of three variables that has a value.
///
/// <https://pubs.opengroup.org/onlinepubs/9799919799/basedefs/V1_chap08.html>
fn said_by(variable: impl Fn(&str) -> Option<OsString>) -> Wishes {
    let locale = ["LC_ALL", "LC_TIME", "LANG"]
        .into_iter()
        .find_map(|name| variable(name).filter(|value| !value.is_empty()))
        .and_then(|value| locale(value.to_str()?));
    Wishes {
        region: locale.as_ref().and_then(|locale| locale.id.region),
        // Its own language knows the clock of a region better than the language of the app does.
        clock: locale.as_ref().and_then(usual_clock),
        calendar: None,
    }
}

/// Reads a name such as `nl_NL.UTF-8` or `ca_ES@valencia`. `C` stands for no region.
fn locale(name: &str) -> Option<Locale> {
    let name = name.split(['.', '@']).next()?;
    Locale::try_from_str(&name.replace('_', "-")).ok()
}

/// Looks how a region writes five past two in the afternoon.
fn usual_clock(locale: &Locale) -> Option<HourCycle> {
    let mut asked = DateTimeFormatterPreferences::from(locale);
    asked.numbering_system = DateTimeFormatterPreferences::from(&super::DIGITS).numbering_system;
    let time = Time::try_new(14, 5, 0, 0).ok()?;
    let form = NoCalendarFormatter::try_new(asked, T::hm()).ok()?;
    Some(if form.format(&time).to_string().contains("14") {
        HourCycle::H23
    } else {
        HourCycle::H12
    })
}

/// Says whether this is the desktop of GNOME. Ubuntu calls it `ubuntu:GNOME`.
///
/// The portal can give the values of GNOME on another desktop too, where nobody chose them.
fn is_gnome(desktop: &str) -> bool {
    desktop
        .split(':')
        .any(|name| name.eq_ignore_ascii_case("GNOME"))
}

/// Asks the desktop for the clock that the person chose, by the way that GPUI asks for its settings.
fn clock_of_gnome() -> Option<HourCycle> {
    let ask = async {
        let settings = Settings::new().await?;
        let clock = settings.read::<String>("org.gnome.desktop.interface", "clock-format");
        clock.await.map(Some)
    };
    let too_late = async {
        Timer::after(LIMIT).await;
        Ok::<_, ashpd::Error>(None)
    };
    match block_on(or(ask, too_late)) {
        Ok(Some(clock)) => clock_named(&clock),
        Ok(None) => {
            tracing::debug!("the desktop did not say in time how it writes a time");
            None
        }
        Err(error) => {
            tracing::debug!(%error, "the desktop does not say how it writes a time");
            None
        }
    }
}

/// <https://gitlab.gnome.org/GNOME/gsettings-desktop-schemas>
fn clock_named(name: &str) -> Option<HourCycle> {
    match name {
        "24h" => Some(HourCycle::H23),
        "12h" => Some(HourCycle::H12),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_variables_count_in_their_order() {
        let wishes = |all: &str, time: &str, lang: &str| {
            said_by(|name| {
                Some(match name {
                    "LC_ALL" => all.into(),
                    "LC_TIME" => time.into(),
                    _ => lang.into(),
                })
            })
        };
        for (all, time, lang, like) in [
            ("", "nl_NL.UTF-8", "en_US.UTF-8", "en-NL-u-hc-h23"),
            ("en_US", "nl_NL.UTF-8", "nl_NL", "en-US-u-hc-h12"),
            ("", "", "pt_BR.UTF-8", "en-BR-u-hc-h23"),
            ("", "", "ca_ES@valencia", "en-ES-u-hc-h23"),
            ("", "ar_EG.UTF-8", "", "en-EG-u-hc-h12"),
        ] {
            assert_eq!(
                Some(wishes(all, time, lang)),
                Wishes::like(like),
                "{time} {lang}"
            );
        }
        for nothing in ["C", "C.UTF-8", "POSIX", ""] {
            assert_eq!(wishes("", nothing, "").region, None, "{nothing}");
        }
        assert_eq!(said_by(|_| None), Wishes::default());
    }

    /// The bus takes the call and never answers.
    #[expect(
        clippy::disallowed_types,
        reason = "a test starts itself a second time, with a bus of its own"
    )]
    #[test]
    fn a_desktop_that_says_nothing_costs_a_second() {
        let folder = tempfile::tempdir().expect("a folder");
        let bus = folder.path().join("bus");
        let _silent = std::os::unix::net::UnixListener::bind(&bus).expect("a bus");
        let me = std::env::current_exe().expect("this program");
        let output = std::process::Command::new(me)
            .args(["--exact", "wishes::linux::tests::one_question"])
            .args(["--ignored", "--nocapture"])
            .env(
                "DBUS_SESSION_BUS_ADDRESS",
                format!("unix:path={}", bus.display()),
            )
            .env("XDG_CURRENT_DESKTOP", "GNOME")
            .env("LC_ALL", "nl_NL.UTF-8")
            .output()
            .expect("a question");
        let said = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success() && said.contains("1 passed"),
            "{output:?}"
        );
    }

    #[test]
    #[ignore = "the other test starts it"]
    fn one_question() {
        let begun = std::time::Instant::now();
        let wishes = everything();
        let took = begun.elapsed();
        assert_eq!(Some(wishes), Wishes::like("en-NL-u-hc-h23"));
        // It waits a second. The rest is for a busy computer.
        let expected = Duration::from_secs(1)..Duration::from_secs(4);
        assert!(expected.contains(&took), "{took:?}");
    }

    #[test]
    fn only_gnome_is_asked_for_its_clock() {
        for (desktop, expected) in [
            ("GNOME", true),
            ("ubuntu:GNOME", true),
            ("KDE", false),
            ("X-GNOMEish", false),
            ("", false),
        ] {
            assert_eq!(is_gnome(desktop), expected, "{desktop}");
        }
        assert_eq!(clock_named("24h"), Some(HourCycle::H23));
        assert_eq!(clock_named("12h"), Some(HourCycle::H12));
        assert_eq!(clock_named("other"), None);
    }
}
