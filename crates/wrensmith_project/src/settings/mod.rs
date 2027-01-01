// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The editor settings of the user, and the project settings.
//!
//! A setting has up to four [levels](Level), and the last one that has a good value wins.
//! [`SettingsFiles::read`] reads the files once and gives [`Settings`], which answers from
//! memory. [`SettingsFiles::set`] changes one setting in one file and keeps everything else
//! in it, comments included.
//!
//! No setting may stand in a project yet, so the app reads those of the user only. The first one
//! that a project may decide makes the app read each project on its own, because its disk can be
//! away.
//!
//! The names below stand in files of users and projects. From 1.0.0 on a new name keeps the old
//! one working. Until then it only needs a new version of the format (ADR 0058).

mod files;
mod level;
mod lines;
mod problem;
mod program;
pub(crate) mod projects;
mod setting;
mod shortcuts;
#[cfg(test)]
mod tests;
mod text;
mod value;

pub use files::{SetError, SettingsFiles};
pub use level::{Level, Place, Reach};
pub use problem::{Kind, Problem, ProblemKind, ValueMark, ValueProblem};
pub use program::{FullPath, ProgramPlace};
pub use projects::{ProjectFile, ProjectFolder};
use setting::Check;
pub use setting::{Setting, Settings};
pub use shortcuts::{Shortcut, Shortcuts, WrongShortcut};
pub use text::ValueText;
pub use value::{Contrast, Language, LanguageTag, Show, Snap, TextSize, Theme};

/// Light or dark, or as the system is.
///
/// All windows have one look, whatever project they show, so a project cannot set it.
pub const THEME: Setting<Theme> = Setting::new(
    "interface.theme",
    Reach::UserOnly,
    || Theme::System,
    value::read_theme,
    |theme| theme.name().into(),
);

/// How far text and edges stand out from what is behind them.
///
/// It follows the eyes of the person, so a project cannot set it.
pub const CONTRAST: Setting<Contrast> = Setting::new(
    "interface.contrast",
    Reach::UserOnly,
    || Contrast::System,
    value::read_contrast,
    |contrast| contrast.name().into(),
);

/// The size of the whole interface, code and terminal included.
///
/// It follows the eyes of the person, so a project cannot set it.
pub const TEXT_SIZE: Setting<TextSize> = Setting::new(
    "interface.text_size",
    Reach::UserOnly,
    || TextSize::NORMAL,
    value::read_text_size,
    |size| i64::from(size.percent()).into(),
);

/// The language of the interface.
///
/// The app has one language before it opens a project, so a project cannot set it.
pub const LANGUAGE: Setting<Language> = Setting::new(
    "interface.language",
    Reach::UserOnly,
    || Language::System,
    value::read_language,
    |language| language.name().into(),
);

/// Whether the bars at the sides have the names below their icons.
///
/// It is a habit of the person, so a project cannot set it.
pub const BAR_NAMES: Setting<bool> = Setting::new(
    "interface.bar_names",
    Reach::UserOnly,
    || false,
    value::read_switch,
    |shows| (*shows).into(),
);

/// Whether the app looks for a new version of itself.
///
/// A project cannot turn this off, because updates also repair unsafe versions.
pub const CHECK_FOR_UPDATES: Setting<bool> = Setting::new(
    "updates.check",
    Reach::UserOnly,
    || true,
    value::read_switch,
    |check| (*check).into(),
);

/// Whether the app also offers versions that people test before the finished one.
pub const TEST_VERSIONS: Setting<bool> = Setting::new(
    "updates.test_versions",
    Reach::UserOnly,
    || false,
    value::read_switch,
    |takes| (*takes).into(),
);

/// Which Git the app starts.
///
/// A project cannot set it, because a downloaded one could then run anything.
pub const GIT: Setting<ProgramPlace> = Setting::new(
    "programs.git",
    Reach::UserOnly,
    || ProgramPlace::System,
    program::read,
    |place| place.name().into(),
);

/// Which Cargo the app starts. The compiler beside it counts too.
///
/// A project cannot set it, because a downloaded one could then run anything.
pub const CARGO: Setting<ProgramPlace> = Setting::new(
    "programs.cargo",
    Reach::UserOnly,
    || ProgramPlace::System,
    program::read,
    |place| place.name().into(),
);

/// How the handles in the 3D view go in steps.
///
/// It is a habit of the person, so a project cannot set it.
pub const SNAP: Setting<Snap> = Setting::new(
    "view.snap",
    Reach::UserOnly,
    Snap::default,
    value::read_snap,
    |snap| snap.write(),
);

/// What the 3D view shows beside the scene, and its sky.
///
/// It is a habit of the person, so a project cannot set it.
pub const SHOW: Setting<Show> = Setting::new(
    "view.show",
    Reach::UserOnly,
    Show::default,
    value::read_show,
    |show| show.write(),
);

/// Whether the camera of the 3D view looks down when the pointer goes up while it flies, as in an aeroplane.
///
/// It is a habit of the person, so a project cannot set it.
pub const UP_IS_DOWN: Setting<bool> = Setting::new(
    "view.up_is_down",
    Reach::UserOnly,
    || false,
    value::read_switch,
    |is| (*is).into(),
);

/// Every setting, to look through a file for problems.
const ALL: [&dyn Check; 13] = [
    &THEME,
    &CONTRAST,
    &TEXT_SIZE,
    &LANGUAGE,
    &BAR_NAMES,
    &CHECK_FOR_UPDATES,
    &TEST_VERSIONS,
    &GIT,
    &CARGO,
    &SNAP,
    &SHOW,
    &UP_IS_DOWN,
    &shortcuts::CheckShortcuts,
];
