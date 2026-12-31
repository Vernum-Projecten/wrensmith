// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use wrensmith_place::ProjectRoot;

/// Where a value comes from. A later one wins over an earlier one.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum Level {
    /// The value that comes with the app.
    Default,
    /// `settings.toml` in the settings folder of the user.
    User,
    /// `[settings]` in `wrensmith.toml`, which people share through Git.
    SharedProject,
    /// A file for the project in the settings folder of the user, which stays on this
    /// computer. It is not in the project, so nobody can send it along with one.
    LocalProject,
}

/// A place where a setting can be written.
#[derive(Clone, Copy, Debug)]
pub enum Place<'a> {
    /// The settings of the user.
    User,
    /// The settings that everyone in the project shares.
    SharedProject(&'a ProjectRoot),
    /// The settings of a project on this computer.
    LocalProject(&'a ProjectRoot),
}

impl Place<'_> {
    /// Returns the level that the place belongs to.
    #[must_use]
    pub const fn level(self) -> Level {
        match self {
            Self::User => Level::User,
            Self::SharedProject(_) => Level::SharedProject,
            Self::LocalProject(_) => Level::LocalProject,
        }
    }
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
