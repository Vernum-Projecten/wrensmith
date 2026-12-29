// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

/// A place that can hold a value. A later one wins over an earlier one.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum Level {
    /// The value that comes with the app.
    Default,
    /// `settings.toml` in the settings folder of the user.
    User,
    /// `[settings]` in `wrensmith.toml`, which people share through Git.
    SharedProject,
    /// `.wrensmith/settings.toml` in the project, which stays on this computer.
    LocalProject,
}

/// The levels that may set a setting.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Reach {
    /// The user and both levels of a project.
    EveryLevel,
    /// Only the user.
    ///
    /// Everything that decides which program starts, its arguments or its environment has
    /// this reach, because a downloaded project could otherwise run anything.
    UserOnly,
}

impl Reach {
    /// Whether the level may set a setting with this reach.
    #[must_use]
    pub const fn allows(self, level: Level) -> bool {
        match level {
            Level::Default => false,
            Level::User => true,
            Level::SharedProject | Level::LocalProject => matches!(self, Self::EveryLevel),
        }
    }
}
