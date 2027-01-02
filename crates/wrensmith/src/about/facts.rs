// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use gpui_kit::SharedString;
use jiff::Timestamp;

use super::computer::Computer;
use crate::APP_NAME;
use crate::language::Text;
use crate::updates;

/// These names are the same in every language.
const BEVY: &str = "Bevy";
const GPUI_KIT: &str = "GPUI Kit";

/// What a report of a problem needs to say about the app and the computer.
///
/// It has no field for a name or a folder, so neither can end up in a report.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Facts {
    pub(super) version: SharedString,
    commit: Option<SharedString>,
    /// Whether the source had changes that are in no commit.
    is_changed: bool,
    /// The day on which the app was made.
    day: Option<Timestamp>,
    bevy: Option<SharedString>,
    gpui_kit: Option<SharedString>,
    /// Nothing until it was read.
    system: Option<SharedString>,
    pub(super) graphics_card: Option<SharedString>,
}

impl Facts {
    /// Returns what the app knows about itself. The computer comes later.
    pub(super) fn of_the_app() -> Self {
        Self {
            version: updates::this_version(),
            commit: option_env!("WRENSMITH_COMMIT").map(Into::into),
            is_changed: option_env!("WRENSMITH_CHANGED").is_some(),
            day: option_env!("WRENSMITH_BUILD_TIME").and_then(moment),
            bevy: option_env!("WRENSMITH_BEVY").map(Into::into),
            gpui_kit: option_env!("WRENSMITH_GPUI_KIT").map(Into::into),
            system: None,
            graphics_card: None,
        }
    }

    /// Takes over what the system told. Without a card, the one of the window stays.
    pub(super) fn take(&mut self, computer: Computer) {
        self.system = Some(computer.system);
        if computer.graphics_card.is_some() {
            self.graphics_card = computer.graphics_card;
        }
    }

    /// Returns each name with its value, in the order of the window. The caller writes the day.
    pub(super) fn rows(
        &self,
        write: impl FnOnce(Timestamp) -> String,
    ) -> [(SharedString, SharedString); 6] {
        let known = |value: &Option<SharedString>| {
            value
                .clone()
                .unwrap_or_else(|| Text::new("about.not_known").into())
        };
        let version = match self.day.map(write) {
            Some(day) => {
                let values = [("version", self.version.as_str()), ("day", day.as_str())];
                Text::new("about.version_of").with(&values)
            }
            None => self.version.clone(),
        };
        let mut commit = known(&self.commit);
        if self.is_changed {
            commit = Text::new("about.changed").with(&[("commit", commit.as_str())]);
        }
        [
            (Text::new("about.version").into(), version),
            (Text::new("about.commit").into(), commit),
            (BEVY.into(), known(&self.bevy)),
            (GPUI_KIT.into(), known(&self.gpui_kit)),
            (Text::new("about.system").into(), known(&self.system)),
            (
                Text::new("about.graphics_card").into(),
                known(&self.graphics_card),
            ),
        ]
    }

    /// Returns the facts as text for a report. It has the day in the form that every language knows.
    pub(super) fn text(&self) -> String {
        let mut text = APP_NAME.to_owned();
        for (name, value) in self.rows(plain_day) {
            let line = [("name", name.as_str()), ("value", value.as_str())];
            text.push('\n');
            text.push_str(&Text::new("about.copied_line").with(&line));
        }
        text
    }
}

/// Reads seconds since 1970.
fn moment(seconds: &str) -> Option<Timestamp> {
    Timestamp::from_second(seconds.parse().ok()?).ok()
}

/// Writes a day in universal time, such as 2026-12-30.
fn plain_day(moment: Timestamp) -> String {
    moment.strftime("%Y-%m-%d").to_string()
}

#[cfg(test)]
mod tests {
    use super::{Computer, Facts, moment, plain_day};

    #[test]
    fn a_day_is_read_from_the_seconds() {
        for (seconds, expected) in [
            ("0", Some("1970-01-01")),
            ("1798588799", Some("2026-12-29")),
            ("1798761600", Some("2027-01-01")),
            ("yesterday", None),
            ("", None),
        ] {
            let day = moment(seconds).map(plain_day);
            assert_eq!(day.as_deref(), expected, "{seconds}");
        }
    }

    #[test]
    fn the_text_holds_the_facts_and_nothing_else() {
        let facts = Facts {
            version: "1.2.3".into(),
            commit: Some("0123456".into()),
            is_changed: false,
            day: moment("1798588799"),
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
    fn changes_that_are_in_no_commit_are_said() {
        let facts = Facts {
            commit: Some("0123456".into()),
            is_changed: true,
            ..Facts::default()
        };
        let text = facts.text();
        assert!(
            text.contains("Commit: 0123456, with later changes\n"),
            "{text}"
        );
    }

    #[test]
    fn what_the_system_tells_is_shown() {
        let mut facts = Facts {
            graphics_card: Some("The card of the window".into()),
            ..Facts::default()
        };
        let mut computer = Computer {
            system: "macOS 27.2".into(),
            graphics_card: None,
        };
        facts.take(computer.clone());
        let text = facts.text();
        assert!(text.contains("System: macOS 27.2\n"), "{text}");
        assert!(text.ends_with("card: The card of the window"), "{text}");

        computer.graphics_card = Some("Another card".into());
        facts.take(computer);
        assert!(facts.text().ends_with("card: Another card"));
    }

    #[test]
    fn what_is_missing_is_said() {
        let text = Facts::default().text();
        for name in ["Commit", "Bevy", "GPUI Kit", "System", "Graphics card"] {
            assert!(text.contains(&format!("{name}: Not known")), "{text}");
        }
    }
}
