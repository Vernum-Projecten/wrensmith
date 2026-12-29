// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::env::consts::{ARCH, OS};

use gpui_kit::{App, SharedString, Window};

use crate::APP_NAME;
use crate::language::Text;

/// The name is the same in every language.
const GPUI_KIT: &str = "GPUI Kit";
const SECONDS_PER_DAY: i64 = 86_400;

/// What a report of a problem needs to say about the app and the computer.
///
/// It has no field for a name or a folder, so neither can end up in a report.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Facts {
    version: SharedString,
    commit: Option<SharedString>,
    build_date: Option<SharedString>,
    system: SharedString,
    architecture: SharedString,
    pub(super) graphics_card: Option<SharedString>,
    gpui_kit: Option<SharedString>,
}

impl Facts {
    pub(super) fn read(window: &Window, cx: &App) -> Self {
        Self {
            version: env!("CARGO_PKG_VERSION").into(),
            commit: option_env!("WRENSMITH_COMMIT").map(Into::into),
            build_date: option_env!("WRENSMITH_BUILD_TIME").and_then(date),
            system: system(OS, cx.compositor_name()),
            architecture: ARCH.into(),
            graphics_card: graphics_card(window),
            gpui_kit: option_env!("WRENSMITH_GPUI_KIT").map(Into::into),
        }
    }

    /// Returns each name with its value, in the order of the window.
    pub(super) fn rows(&self) -> [(SharedString, SharedString); 7] {
        let known = |value: &Option<SharedString>| {
            value
                .clone()
                .unwrap_or_else(|| Text::new("about.not_known").into())
        };
        [
            (Text::new("about.version").into(), self.version.clone()),
            (Text::new("about.commit").into(), known(&self.commit)),
            (
                Text::new("about.build_date").into(),
                known(&self.build_date),
            ),
            (Text::new("about.system").into(), self.system.clone()),
            (
                Text::new("about.architecture").into(),
                self.architecture.clone(),
            ),
            (
                Text::new("about.graphics_card").into(),
                known(&self.graphics_card),
            ),
            (GPUI_KIT.into(), known(&self.gpui_kit)),
        ]
    }

    /// Returns the facts as text for a report.
    pub(super) fn text(&self) -> String {
        let mut text = APP_NAME.to_owned();
        for (name, value) in self.rows() {
            let line = [("name", name.as_str()), ("value", value.as_str())];
            text.push('\n');
            text.push_str(&Text::new("about.copied_line").with(&line));
        }
        text
    }
}

/// Returns the name of the graphics card, where GPUI can tell it.
pub(super) fn graphics_card(window: &Window) -> Option<SharedString> {
    let name = window.gpu_specs()?.device_name;
    (!name.is_empty()).then(|| name.into())
}

fn system(os: &str, compositor: &str) -> SharedString {
    let name = match os {
        "macos" => "macOS",
        "windows" => "Windows",
        "linux" => "Linux",
        other => other,
    };
    if compositor.is_empty() {
        name.to_owned().into()
    } else {
        format!("{name} ({compositor})").into()
    }
}

/// Turns seconds since 1970 into a date in universal time.
///
/// The steps are `civil_from_days` of
/// <https://howardhinnant.github.io/date_algorithms.html>.
fn date(seconds: &str) -> Option<SharedString> {
    let days = seconds.parse::<i64>().ok()?.div_euclid(SECONDS_PER_DAY);
    let shifted = days.checked_add(719_468)?;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era = (day_of_era - day_of_era.div_euclid(1_460) + day_of_era.div_euclid(36_524)
        - day_of_era.div_euclid(146_096))
    .div_euclid(365);
    let day_of_year =
        day_of_era - (365 * year_of_era + year_of_era.div_euclid(4) - year_of_era.div_euclid(100));
    // Years start in March here, so that the extra day of a leap year is the last one.
    let month_from_march = (5 * day_of_year + 2).div_euclid(153);
    let day = day_of_year - (153 * month_from_march + 2).div_euclid(5) + 1;
    let month = (month_from_march + 2) % 12 + 1;
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    Some(format!("{year:04}-{month:02}-{day:02}").into())
}

#[cfg(test)]
mod tests {
    use super::{Facts, date, system};

    #[test]
    fn dates_match_the_calendar() {
        for (seconds, expected) in [
            ("0", "1970-01-01"),
            ("951782399", "2000-02-28"),
            ("951782400", "2000-02-29"),
            ("951868800", "2000-03-01"),
            ("1798588799", "2026-12-29"),
            ("1798761600", "2027-01-01"),
            ("4107542400", "2100-03-01"),
        ] {
            assert_eq!(date(seconds).as_deref(), Some(expected), "{seconds}");
        }
    }

    #[test]
    fn a_time_that_is_no_number_is_not_known() {
        assert_eq!(date("yesterday"), None);
        assert_eq!(date(""), None);
    }

    #[test]
    fn linux_says_how_it_shows_windows() {
        assert_eq!(system("macos", ""), "macOS");
        assert_eq!(system("linux", "Wayland"), "Linux (Wayland)");
    }

    #[test]
    fn the_text_holds_the_facts_and_nothing_else() {
        let facts = Facts {
            version: "1.2.3".into(),
            commit: Some("0123456789ab".into()),
            build_date: Some("2026-12-29".into()),
            system: "Linux (X11)".into(),
            architecture: "x86_64".into(),
            graphics_card: Some("Example Card 9".into()),
            gpui_kit: Some("1.2.0".into()),
        };
        assert_eq!(
            facts.text(),
            "Wrensmith\nVersion: 1.2.3\nCommit: 0123456789ab\nBuild date: 2026-12-29\n\
             System: Linux (X11)\nArchitecture: x86_64\nGraphics card: Example Card 9\n\
             GPUI Kit: 1.2.0"
        );
    }

    #[test]
    fn what_is_missing_is_said() {
        let text = Facts::default().text();
        for name in ["Commit", "Build date", "Graphics card", "GPUI Kit"] {
            assert!(text.contains(&format!("{name}: Not known")), "{text}");
        }
    }
}
