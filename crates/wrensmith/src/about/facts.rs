// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use gpui_kit::SharedString;
use jiff::Timestamp;

use crate::APP_NAME;
use crate::language::Text;

/// These names are the same in every language.
const BEVY: &str = "Bevy";
const GPUI_KIT: &str = "GPUI Kit";

/// What a report of a problem needs to say about the app and the computer.
///
/// It has no field for a name or a folder, so neither can end up in a report.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Facts {
    version: SharedString,
    commit: Option<SharedString>,
    /// The day on which the app was made.
    day: Option<SharedString>,
    bevy: Option<SharedString>,
    gpui_kit: Option<SharedString>,
    /// Nothing until it was read.
    pub(super) system: Option<SharedString>,
    pub(super) graphics_card: Option<SharedString>,
}

impl Facts {
    /// Returns what the app knows about itself. The computer comes later.
    pub(super) fn of_the_app() -> Self {
        Self {
            version: env!("CARGO_PKG_VERSION").into(),
            commit: option_env!("WRENSMITH_COMMIT").map(Into::into),
            day: option_env!("WRENSMITH_BUILD_TIME").and_then(day),
            bevy: option_env!("WRENSMITH_BEVY").map(Into::into),
            gpui_kit: option_env!("WRENSMITH_GPUI_KIT").map(Into::into),
            system: None,
            graphics_card: None,
        }
    }

    /// Returns each name with its value, in the order of the window.
    pub(super) fn rows(&self) -> [(SharedString, SharedString); 6] {
        let known = |value: &Option<SharedString>| {
            value
                .clone()
                .unwrap_or_else(|| Text::new("about.not_known").into())
        };
        let version = match &self.day {
            Some(day) => {
                let values = [("version", self.version.as_str()), ("day", day.as_str())];
                Text::new("about.version_of").with(&values)
            }
            None => self.version.clone(),
        };
        [
            (Text::new("about.version").into(), version),
            (Text::new("about.commit").into(), known(&self.commit)),
            (BEVY.into(), known(&self.bevy)),
            (GPUI_KIT.into(), known(&self.gpui_kit)),
            (Text::new("about.system").into(), known(&self.system)),
            (
                Text::new("about.graphics_card").into(),
                known(&self.graphics_card),
            ),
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

/// Turns seconds since 1970 into a day in universal time, as every language writes it.
fn day(seconds: &str) -> Option<SharedString> {
    let moment = Timestamp::from_second(seconds.parse().ok()?).ok()?;
    let text = moment.to_string();
    text.split_once('T').map(|(day, _)| day.to_owned().into())
}

#[cfg(test)]
mod tests {
    use super::{Facts, day};

    #[test]
    fn a_day_is_read_from_the_seconds() {
        for (seconds, expected) in [
            ("0", Some("1970-01-01")),
            ("1798588799", Some("2026-12-29")),
            ("1798761600", Some("2027-01-01")),
            ("yesterday", None),
            ("", None),
        ] {
            assert_eq!(day(seconds).as_deref(), expected, "{seconds}");
        }
    }

    #[test]
    fn the_text_holds_the_facts_and_nothing_else() {
        let facts = Facts {
            version: "1.2.3".into(),
            commit: Some("0123456".into()),
            day: Some("2026-12-29".into()),
            bevy: Some("0.20.1".into()),
            gpui_kit: Some("1.2.0".into()),
            system: Some("Ubuntu 26.04, X11, x86-64".into()),
            graphics_card: Some("Example Card 9, Vulkan".into()),
        };
        assert_eq!(
            facts.text(),
            "Wrensmith\nVersion: 1.2.3, 2026-12-29\nCommit: 0123456\nBevy: 0.20.1\n\
             GPUI Kit: 1.2.0\nSystem: Ubuntu 26.04, X11, x86-64\n\
             Graphics card: Example Card 9, Vulkan"
        );
    }

    #[test]
    fn what_is_missing_is_said() {
        let text = Facts::default().text();
        for name in ["Commit", "Bevy", "GPUI Kit", "System", "Graphics card"] {
            assert!(text.contains(&format!("{name}: Not known")), "{text}");
        }
    }
}
