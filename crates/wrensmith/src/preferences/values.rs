// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The settings that the app follows, and one change of them.

use std::collections::BTreeSet;

use wrensmith_project::Changed;
use wrensmith_project::settings::{
    CONTRAST, Contrast, LANGUAGE, Language, Level, Place, SetError, Settings, SettingsFiles,
    TEXT_SIZE, THEME, TextSize, Theme,
};

use crate::theme::{self, Brightness, InterfaceSize, Look};

/// The values that count, and which of them the person chose.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Values {
    theme: Theme,
    contrast: Contrast,
    size: TextSize,
    pub(crate) language: Language,
    chosen: BTreeSet<Name>,
}

/// A setting that the app can change.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) enum Name {
    Theme,
    Contrast,
    Size,
    Language,
}

/// One change of the file: a setting with its new value, or one that goes out of it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum Edit {
    Theme(Theme),
    Contrast(Contrast),
    Size(TextSize),
    Language(Language),
    /// The value of the app counts again.
    PutBack(Name),
}

impl Name {
    pub(super) const ALL: [Self; 4] = [Self::Theme, Self::Contrast, Self::Size, Self::Language];

    /// Returns the name in the file, such as `interface.theme`.
    pub(crate) const fn in_file(self) -> &'static str {
        match self {
            Self::Theme => THEME.name(),
            Self::Contrast => CONTRAST.name(),
            Self::Size => TEXT_SIZE.name(),
            Self::Language => LANGUAGE.name(),
        }
    }
}

impl Edit {
    pub(super) const fn name(&self) -> Name {
        match self {
            Self::Theme(_) => Name::Theme,
            Self::Contrast(_) => Name::Contrast,
            Self::Size(_) => Name::Size,
            Self::Language(_) => Name::Language,
            Self::PutBack(name) => *name,
        }
    }

    pub(super) fn apply(&self, values: &mut Values) {
        match self {
            Self::Theme(theme) => values.theme = *theme,
            Self::Contrast(contrast) => values.contrast = *contrast,
            Self::Size(size) => values.size = *size,
            Self::Language(language) => values.language = language.clone(),
            Self::PutBack(name) => {
                let of_the_app = Values::of(&Settings::default());
                match name {
                    Name::Theme => values.theme = of_the_app.theme,
                    Name::Contrast => values.contrast = of_the_app.contrast,
                    Name::Size => values.size = of_the_app.size,
                    Name::Language => values.language = of_the_app.language,
                }
                values.chosen.remove(name);
                return;
            }
        }
        values.chosen.insert(self.name());
    }

    /// Writes it in the file of the person.
    pub(super) fn save(&self, files: &SettingsFiles) -> Result<Changed, SetError> {
        match self {
            Self::Theme(theme) => files.set(Place::User, &THEME, theme),
            Self::Contrast(contrast) => files.set(Place::User, &CONTRAST, contrast),
            Self::Size(size) => files.set(Place::User, &TEXT_SIZE, size),
            Self::Language(language) => files.set(Place::User, &LANGUAGE, language),
            Self::PutBack(Name::Theme) => files.reset(Place::User, &THEME),
            Self::PutBack(Name::Contrast) => files.reset(Place::User, &CONTRAST),
            Self::PutBack(Name::Size) => files.reset(Place::User, &TEXT_SIZE),
            Self::PutBack(Name::Language) => files.reset(Place::User, &LANGUAGE),
        }
    }
}

impl Values {
    pub(super) fn of(settings: &Settings) -> Self {
        let levels = [
            (Name::Theme, settings.level(&THEME)),
            (Name::Contrast, settings.level(&CONTRAST)),
            (Name::Size, settings.level(&TEXT_SIZE)),
            (Name::Language, settings.level(&LANGUAGE)),
        ];
        let chosen = levels.into_iter().filter(|(_, at)| *at != Level::Default);
        Self {
            theme: settings.get(&THEME),
            contrast: settings.get(&CONTRAST),
            size: settings.get(&TEXT_SIZE),
            language: settings.get(&LANGUAGE),
            chosen: chosen.map(|(name, _)| name).collect(),
        }
    }

    pub(crate) const fn theme(&self) -> Theme {
        self.theme
    }

    pub(crate) const fn contrast(&self) -> Contrast {
        self.contrast
    }

    pub(crate) const fn size(&self) -> TextSize {
        self.size
    }

    /// Returns the change that gives a setting this value.
    pub(super) fn edit(&self, name: Name) -> Edit {
        match name {
            _ if !self.is_chosen(name) => Edit::PutBack(name),
            Name::Theme => Edit::Theme(self.theme),
            Name::Contrast => Edit::Contrast(self.contrast),
            Name::Size => Edit::Size(self.size),
            Name::Language => Edit::Language(self.language.clone()),
        }
    }

    /// Whether the person chose it, also when it is the value of the app.
    pub(crate) fn is_chosen(&self, name: Name) -> bool {
        self.chosen.contains(&name)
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
    use wrensmith_project::settings::{Language, LanguageTag, Settings, TextSize};

    use super::{Contrast, Edit, Theme, Values, changes};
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
                    let mut wanted = Values::of(&Settings::default());
                    for edit in [
                        Edit::Theme(theme),
                        Edit::Contrast(contrast),
                        Edit::Size(TextSize::from_percent(percent).unwrap()),
                    ] {
                        edit.apply(&mut wanted);
                    }
                    let mut values = Values::of(&Settings::default());
                    for edit in changes(Look::default(), wanted.look()) {
                        edit.apply(&mut values);
                    }
                    assert_eq!(values.look(), wanted.look());
                }
            }
        }
    }

    #[test]
    fn a_setting_that_is_put_back_is_as_if_nobody_chose_it() {
        let of_the_app = Values::of(&Settings::default());
        let english = Language::Tag(LanguageTag::new("en").unwrap());
        for edit in [
            Edit::Theme(Theme::Dark),
            Edit::Contrast(Contrast::Strong),
            Edit::Size(TextSize::LARGEST),
            Edit::Language(english),
        ] {
            let mut values = of_the_app.clone();
            edit.apply(&mut values);
            assert!(values.is_chosen(edit.name()), "{edit:?}");
            assert_eq!(values.edit(edit.name()), edit);
            Edit::PutBack(edit.name()).apply(&mut values);
            assert_eq!(values, of_the_app);
        }
    }
}
