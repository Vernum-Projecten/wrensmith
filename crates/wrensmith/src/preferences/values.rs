// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The settings that the app follows, and one change of them.

use std::collections::{BTreeMap, BTreeSet};

use wrensmith_project::Changed;
use wrensmith_project::settings::{
    BAR_NAMES, CARGO, CHECK_FOR_UPDATES, CONTRAST, Contrast, GIT, LANGUAGE, Language, Level, Place,
    ProgramPlace, SHOW, SNAP, SetError, Settings, SettingsFiles, Shortcut, Show, Snap,
    TEST_VERSIONS, TEXT_SIZE, THEME, TextSize, Theme, UP_IS_DOWN,
};

use crate::theme::{self, Brightness, InterfaceSize, Look};

/// The values that count, and which of them the person chose.
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is a switch of its own in the settings"
)]
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Values {
    theme: Theme,
    contrast: Contrast,
    size: TextSize,
    pub(crate) language: Language,
    pub(crate) git: ProgramPlace,
    pub(crate) cargo: ProgramPlace,
    shows_bar_names: bool,
    looks_for_updates: bool,
    takes_test_versions: bool,
    pub(crate) snap: Snap,
    pub(crate) show: Show,
    pub(crate) up_is_down: bool,
    /// By the permanent name of the command. A command with the keys of the app is not in it.
    pub(crate) shortcuts: BTreeMap<String, Shortcut>,
    chosen: BTreeSet<Name>,
}

/// A setting that the app can change.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) enum Name {
    Theme,
    Contrast,
    Size,
    Language,
    /// Whether the bars at the sides have names below their icons.
    BarNames,
    Git,
    Cargo,
    /// Whether the app looks for new versions by itself.
    Updates,
    /// Whether it also offers versions that people test.
    TestVersions,
    /// The steps of the handles in the 3D view.
    Snap,
    /// What the 3D view shows beside the scene.
    Show,
    /// Whether the camera looks down when the pointer goes up while it flies.
    UpIsDown,
    /// All of them together, because they stand in one table and change in one step.
    Shortcuts,
}

/// One change of the file: a setting with its new value, or one that goes out of it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum Edit {
    Theme(Theme),
    Contrast(Contrast),
    Size(TextSize),
    Language(Language),
    BarNames(bool),
    Git(ProgramPlace),
    Cargo(ProgramPlace),
    Updates(bool),
    TestVersions(bool),
    Snap(Snap),
    Show(Show),
    UpIsDown(bool),
    Shortcuts(NewKeys),
    /// The value of the app counts again.
    PutBack(Name),
}

/// New keys for one or more commands, which change together or not at all.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct NewKeys {
    /// First all commands get the keys of the app.
    all_back: bool,
    /// The keys by the permanent name of the command.
    keys: BTreeMap<String, Shortcut>,
}

impl NewKeys {
    pub(crate) fn new(keys: impl IntoIterator<Item = (String, Shortcut)>) -> Self {
        Self {
            all_back: false,
            keys: keys.into_iter().collect(),
        }
    }

    fn apply(&self, values: &mut Values) {
        if self.all_back {
            values.shortcuts.clear();
        }
        for (command, keys) in &self.keys {
            match keys {
                Shortcut::Ours => drop(values.shortcuts.remove(command)),
                keys => drop(values.shortcuts.insert(command.clone(), keys.clone())),
            }
        }
        if values.shortcuts.is_empty() {
            values.chosen.remove(&Name::Shortcuts);
        } else {
            values.chosen.insert(Name::Shortcuts);
        }
    }

    fn save(&self, files: &SettingsFiles) -> Result<Changed, SetError> {
        let now = files.read(None);
        let now = now.shortcuts();
        let mut all = BTreeMap::new();
        if self.all_back {
            let wrong = now.wrong().iter().map(|wrong| wrong.command.raw().as_str());
            let chosen = now.iter().map(|(command, _)| command);
            all.extend(chosen.chain(wrong).map(|command| (command, Shortcut::Ours)));
        }
        let own = self.keys.iter();
        all.extend(own.map(|(command, keys)| (command.as_str(), keys.clone())));
        files.set_shortcuts(&all.into_iter().collect::<Vec<_>>())
    }
}

impl Name {
    /// Returns the name in the file, such as `interface.theme`.
    pub(crate) const fn in_file(self) -> &'static str {
        match self {
            Self::Theme => THEME.name(),
            Self::Contrast => CONTRAST.name(),
            Self::Size => TEXT_SIZE.name(),
            Self::Language => LANGUAGE.name(),
            Self::BarNames => BAR_NAMES.name(),
            Self::Git => GIT.name(),
            Self::Cargo => CARGO.name(),
            Self::Updates => CHECK_FOR_UPDATES.name(),
            Self::TestVersions => TEST_VERSIONS.name(),
            Self::Snap => SNAP.name(),
            Self::Show => SHOW.name(),
            Self::UpIsDown => UP_IS_DOWN.name(),
            Self::Shortcuts => "shortcuts",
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
            Self::Git(_) => Name::Git,
            Self::Cargo(_) => Name::Cargo,
            Self::Updates(_) => Name::Updates,
            Self::TestVersions(_) => Name::TestVersions,
            Self::BarNames(_) => Name::BarNames,
            Self::Snap(_) => Name::Snap,
            Self::Show(_) => Name::Show,
            Self::UpIsDown(_) => Name::UpIsDown,
            Self::Shortcuts(_) => Name::Shortcuts,
            Self::PutBack(name) => *name,
        }
    }

    pub(super) fn apply(&self, values: &mut Values) {
        match self {
            Self::Theme(theme) => values.theme = *theme,
            Self::Contrast(contrast) => values.contrast = *contrast,
            Self::Size(size) => values.size = *size,
            Self::Language(language) => values.language = language.clone(),
            Self::Git(place) => values.git = place.clone(),
            Self::Cargo(place) => values.cargo = place.clone(),
            Self::Updates(looks) => values.looks_for_updates = *looks,
            Self::TestVersions(takes) => values.takes_test_versions = *takes,
            Self::BarNames(shows) => values.shows_bar_names = *shows,
            Self::Snap(snap) => values.snap = *snap,
            Self::Show(show) => values.show = *show,
            Self::UpIsDown(is) => values.up_is_down = *is,
            Self::Shortcuts(keys) => return keys.apply(values),
            Self::PutBack(name) => {
                let of_the_app = Values::of(&Settings::default());
                match name {
                    Name::Theme => values.theme = of_the_app.theme,
                    Name::Contrast => values.contrast = of_the_app.contrast,
                    Name::Size => values.size = of_the_app.size,
                    Name::Language => values.language = of_the_app.language,
                    Name::BarNames => values.shows_bar_names = of_the_app.shows_bar_names,
                    Name::Git => values.git = of_the_app.git,
                    Name::Cargo => values.cargo = of_the_app.cargo,
                    Name::Updates => {
                        values.looks_for_updates = of_the_app.looks_for_updates;
                    }
                    Name::TestVersions => {
                        values.takes_test_versions = of_the_app.takes_test_versions;
                    }
                    Name::Snap => values.snap = of_the_app.snap,
                    Name::Show => values.show = of_the_app.show,
                    Name::UpIsDown => values.up_is_down = of_the_app.up_is_down,
                    Name::Shortcuts => values.shortcuts = of_the_app.shortcuts,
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
            Self::Git(place) => files.set(Place::User, &GIT, place),
            Self::Cargo(place) => files.set(Place::User, &CARGO, place),
            Self::Updates(looks) => files.set(Place::User, &CHECK_FOR_UPDATES, looks),
            Self::TestVersions(takes) => files.set(Place::User, &TEST_VERSIONS, takes),
            Self::Snap(snap) => files.set(Place::User, &SNAP, snap),
            Self::Show(show) => files.set(Place::User, &SHOW, show),
            Self::UpIsDown(is) => files.set(Place::User, &UP_IS_DOWN, is),
            Self::BarNames(shows) => files.set(Place::User, &BAR_NAMES, shows),
            Self::Shortcuts(keys) => keys.save(files),
            Self::PutBack(Name::Theme) => files.reset(Place::User, &THEME),
            Self::PutBack(Name::Contrast) => files.reset(Place::User, &CONTRAST),
            Self::PutBack(Name::Size) => files.reset(Place::User, &TEXT_SIZE),
            Self::PutBack(Name::Language) => files.reset(Place::User, &LANGUAGE),
            Self::PutBack(Name::Git) => files.reset(Place::User, &GIT),
            Self::PutBack(Name::Cargo) => files.reset(Place::User, &CARGO),
            Self::PutBack(Name::Updates) => files.reset(Place::User, &CHECK_FOR_UPDATES),
            Self::PutBack(Name::TestVersions) => files.reset(Place::User, &TEST_VERSIONS),
            Self::PutBack(Name::Snap) => files.reset(Place::User, &SNAP),
            Self::PutBack(Name::Show) => files.reset(Place::User, &SHOW),
            Self::PutBack(Name::UpIsDown) => files.reset(Place::User, &UP_IS_DOWN),
            Self::PutBack(Name::BarNames) => files.reset(Place::User, &BAR_NAMES),
            Self::PutBack(Name::Shortcuts) => {
                let all_back = NewKeys {
                    all_back: true,
                    ..NewKeys::default()
                };
                all_back.save(files)
            }
        }
    }

    /// Joins it with an earlier change that the file does not have yet. Only the shortcuts are
    /// more than one value, so nothing of the earlier change is lost.
    pub(super) fn after(self, earlier: Option<&Self>) -> Self {
        let Self::Shortcuts(NewKeys { all_back, keys }) = self else {
            return self;
        };
        let mut both = match earlier {
            Some(Self::Shortcuts(earlier)) => earlier.clone(),
            Some(Self::PutBack(_)) => NewKeys {
                all_back: true,
                ..NewKeys::default()
            },
            _ => NewKeys::default(),
        };
        both.all_back |= all_back;
        both.keys.extend(keys);
        Self::Shortcuts(both)
    }
}

impl Values {
    pub(super) fn of(settings: &Settings) -> Self {
        let levels = [
            (Name::Theme, settings.level(&THEME)),
            (Name::Contrast, settings.level(&CONTRAST)),
            (Name::Size, settings.level(&TEXT_SIZE)),
            (Name::Language, settings.level(&LANGUAGE)),
            (Name::BarNames, settings.level(&BAR_NAMES)),
            (Name::Git, settings.level(&GIT)),
            (Name::Cargo, settings.level(&CARGO)),
            (Name::Updates, settings.level(&CHECK_FOR_UPDATES)),
            (Name::TestVersions, settings.level(&TEST_VERSIONS)),
            (Name::Snap, settings.level(&SNAP)),
            (Name::Show, settings.level(&SHOW)),
            (Name::UpIsDown, settings.level(&UP_IS_DOWN)),
        ];
        let chosen = levels.into_iter().filter(|(_, at)| *at != Level::Default);
        let in_the_file = settings.shortcuts();
        let shortcuts: BTreeMap<_, _> = in_the_file
            .iter()
            .map(|(command, keys)| (command.to_owned(), keys.clone()))
            .collect();
        let has_shortcuts = (!shortcuts.is_empty()).then_some(Name::Shortcuts);
        Self {
            theme: settings.get(&THEME),
            contrast: settings.get(&CONTRAST),
            size: settings.get(&TEXT_SIZE),
            language: settings.get(&LANGUAGE),
            git: settings.get(&GIT),
            cargo: settings.get(&CARGO),
            shows_bar_names: settings.get(&BAR_NAMES),
            looks_for_updates: settings.get(&CHECK_FOR_UPDATES),
            takes_test_versions: settings.get(&TEST_VERSIONS),
            snap: settings.get(&SNAP),
            show: settings.get(&SHOW),
            up_is_down: settings.get(&UP_IS_DOWN),
            shortcuts,
            chosen: chosen.map(|(name, _)| name).chain(has_shortcuts).collect(),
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

    pub(crate) const fn shows_bar_names(&self) -> bool {
        self.shows_bar_names
    }

    pub(crate) const fn looks_for_updates(&self) -> bool {
        self.looks_for_updates
    }

    pub(crate) const fn takes_test_versions(&self) -> bool {
        self.takes_test_versions
    }

    /// Returns the change that gives a setting this value.
    pub(super) fn edit(&self, name: Name) -> Edit {
        match name {
            _ if !self.is_chosen(name) => Edit::PutBack(name),
            Name::Theme => Edit::Theme(self.theme),
            Name::Contrast => Edit::Contrast(self.contrast),
            Name::Size => Edit::Size(self.size),
            Name::Language => Edit::Language(self.language.clone()),
            Name::BarNames => Edit::BarNames(self.shows_bar_names),
            Name::Git => Edit::Git(self.git.clone()),
            Name::Cargo => Edit::Cargo(self.cargo.clone()),
            Name::Updates => Edit::Updates(self.looks_for_updates),
            Name::TestVersions => Edit::TestVersions(self.takes_test_versions),
            Name::Snap => Edit::Snap(self.snap),
            Name::Show => Edit::Show(self.show),
            Name::UpIsDown => Edit::UpIsDown(self.up_is_down),
            Name::Shortcuts => Edit::Shortcuts(NewKeys {
                all_back: true,
                keys: self.shortcuts.clone(),
            }),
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
                Contrast::System => theme::Contrast::System,
                Contrast::Normal => theme::Contrast::Normal,
                Contrast::Strong => theme::Contrast::Strong,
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
            theme::Contrast::System => Contrast::System,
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
    use wrensmith_project::settings::{
        FullPath, Language, LanguageTag, ProgramPlace, Settings, SettingsFiles, Shortcut, Show,
        Snap, TextSize,
    };
    use wrensmith_project::{Build, Folders};

    use super::{Contrast, Edit, Name, NewKeys, Theme, Values, changes};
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
            for contrast in [Contrast::System, Contrast::Normal, Contrast::Strong] {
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

    /// A person can choose twice before the first choice is in the file.
    #[test]
    fn two_changes_of_the_shortcuts_are_one_that_has_both() {
        let keys = |command: &str, keys: &str| {
            let keys = Shortcut::Keys(vec![keys.to_owned()]);
            Edit::Shortcuts(NewKeys::new([(command.to_owned(), keys)]))
        };
        let around = tempfile::tempdir().unwrap();
        let files = SettingsFiles::new(&Folders::inside(around.path(), Build::Release));
        keys("a::Old", "ctrl-o").save(&files).unwrap();
        for all_back in [false, true] {
            let first = if all_back {
                Edit::PutBack(Name::Shortcuts)
            } else {
                keys("a::First", "ctrl-1")
            };
            let both = keys("a::Second", "ctrl-2").after(Some(&first));
            let mut values = Values::of(&files.read(None));
            both.apply(&mut values);
            both.save(&files).unwrap();
            // What counts at once is what the next start reads.
            assert_eq!(values, Values::of(&files.read(None)));
            let names: Vec<_> = values.shortcuts.keys().map(String::as_str).collect();
            let wanted: &[&str] = if all_back {
                &["a::Second"]
            } else {
                &["a::First", "a::Old", "a::Second"]
            };
            assert_eq!(names, wanted);
        }
    }

    #[test]
    fn a_setting_that_is_put_back_is_as_if_nobody_chose_it() {
        let of_the_app = Values::of(&Settings::default());
        let english = Language::Tag(LanguageTag::new("en").unwrap());
        let program = std::env::current_exe().unwrap();
        let program = ProgramPlace::At(FullPath::new(&program).unwrap());
        for edit in [
            Edit::Theme(Theme::Dark),
            Edit::Contrast(Contrast::Strong),
            Edit::Size(TextSize::LARGEST),
            Edit::Language(english),
            Edit::Git(program.clone()),
            Edit::Cargo(program),
            Edit::Updates(false),
            Edit::TestVersions(true),
            Edit::UpIsDown(true),
            Edit::BarNames(true),
            Edit::Snap(Snap {
                is_on: true,
                ..Snap::default()
            }),
            Edit::Show(Show {
                grid: false,
                ..Show::default()
            }),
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
