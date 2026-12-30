// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The settings that the app follows, and one change of them.

use wrensmith_project::Changed;
use wrensmith_project::settings::{
    CONTRAST, Contrast, LANGUAGE, Language, Level, Place, SetError, Setting, Settings,
    SettingsFiles, TEXT_SIZE, THEME, TextSize, Theme,
};

use crate::theme::{self, Brightness, InterfaceSize, Look};

/// The values that count, after all levels.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Values {
    theme: Theme,
    contrast: Contrast,
    size: TextSize,
    pub(super) language: Language,
}

/// A setting that a menu can change.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) enum Name {
    Theme,
    Contrast,
    Size,
}

/// A setting with its new value.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Edit {
    Theme(Theme),
    Contrast(Contrast),
    Size(TextSize),
}

impl Edit {
    pub(super) fn name(self) -> Name {
        match self {
            Self::Theme(_) => Name::Theme,
            Self::Contrast(_) => Name::Contrast,
            Self::Size(_) => Name::Size,
        }
    }

    pub(super) fn apply(self, values: &mut Values) {
        match self {
            Self::Theme(theme) => values.theme = theme,
            Self::Contrast(contrast) => values.contrast = contrast,
            Self::Size(size) => values.size = size,
        }
    }

    /// Writes the value in the file of a place.
    pub(super) fn save(self, files: &SettingsFiles, place: Place<'_>) -> Result<Changed, SetError> {
        match self {
            Self::Theme(theme) => files.set(place, &THEME, &theme),
            Self::Contrast(contrast) => files.set(place, &CONTRAST, &contrast),
            Self::Size(size) => files.set(place, &TEXT_SIZE, &size),
        }
    }
}

/// Returns what a project sets for its own window. The rest is as the person has it everywhere.
pub(super) fn of_project(settings: &Settings) -> Vec<Edit> {
    fn set<T>(settings: &Settings, setting: &Setting<T>) -> Option<T> {
        (settings.level(setting) > Level::User).then(|| settings.get(setting))
    }
    [
        set(settings, &THEME).map(Edit::Theme),
        set(settings, &CONTRAST).map(Edit::Contrast),
        set(settings, &TEXT_SIZE).map(Edit::Size),
    ]
    .into_iter()
    .flatten()
    .collect()
}

impl Values {
    pub(super) fn of(settings: &Settings) -> Self {
        Self {
            theme: settings.get(&THEME),
            contrast: settings.get(&CONTRAST),
            size: settings.get(&TEXT_SIZE),
            language: settings.get(&LANGUAGE),
        }
    }

    pub(super) fn edit(&self, name: Name) -> Edit {
        match name {
            Name::Theme => Edit::Theme(self.theme),
            Name::Contrast => Edit::Contrast(self.contrast),
            Name::Size => Edit::Size(self.size),
        }
    }

    pub(super) fn look(&self) -> Look {
        Look {
            brightness: match self.theme {
                Theme::System => Brightness::System,
                Theme::Light => Brightness::Light,
                Theme::Dark => Brightness::Dark,
            },
            contrast: match self.contrast {
                Contrast::Strong => theme::Contrast::Strong,
                // TODO(#110): "system" comes here.
                _ => theme::Contrast::Normal,
            },
            size: InterfaceSize::new(self.size.percent()),
        }
    }
}

/// Returns what a person changed between two looks.
pub(super) fn changes(old: Look, new: Look) -> Vec<Edit> {
    let mut edits = Vec::new();
    if old.brightness != new.brightness {
        edits.push(Edit::Theme(match new.brightness {
            Brightness::System => Theme::System,
            Brightness::Light => Theme::Light,
            Brightness::Dark => Theme::Dark,
        }));
    }
    if old.contrast != new.contrast {
        edits.push(Edit::Contrast(match new.contrast {
            theme::Contrast::Normal => Contrast::Normal,
            theme::Contrast::Strong => Contrast::Strong,
        }));
    }
    if old.size != new.size {
        // Both sizes have the same limits, and a test holds them together.
        edits.extend(TextSize::from_percent(new.size.percent()).map(Edit::Size));
    }
    edits
}

#[cfg(test)]
mod tests {
    use wrensmith_project::settings::{Language, TextSize};

    use super::{Contrast, Theme, Values, changes};
    use crate::theme::{InterfaceSize, Look};

    #[test]
    fn every_look_can_be_saved_and_comes_back_the_same() {
        assert_eq!(
            InterfaceSize::SMALLEST.percent(),
            TextSize::SMALLEST.percent()
        );
        assert_eq!(
            InterfaceSize::LARGEST.percent(),
            TextSize::LARGEST.percent()
        );
        for theme in [Theme::System, Theme::Light, Theme::Dark] {
            for contrast in [Contrast::Normal, Contrast::Strong] {
                for percent in 75..=200 {
                    let wanted = Values {
                        theme,
                        contrast,
                        size: TextSize::from_percent(percent).unwrap(),
                        language: Language::System,
                    };
                    let mut values = Values {
                        theme: Theme::System,
                        contrast: Contrast::Normal,
                        size: TextSize::NORMAL,
                        language: Language::System,
                    };
                    for edit in changes(Look::default(), wanted.look()) {
                        edit.apply(&mut values);
                    }
                    assert_eq!(values, wanted);
                }
            }
        }
    }
}
