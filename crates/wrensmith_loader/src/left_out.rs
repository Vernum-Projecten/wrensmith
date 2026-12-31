// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fmt;

use bevy::asset::AssetPath;

/// Something that a file says and that is not in the scene. Everything else of the file is there.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LeftOut {
    /// The file that says it, which can be a scene inside the one that was loaded.
    pub file: AssetPath<'static>,
    /// The line in that file.
    pub line: usize,
    /// The name of the part, as in the file.
    pub what: String,
    /// The reason.
    pub why: Why,
}

impl LeftOut {
    /// Whether this program runs without a part of Bevy that it needs. A name can also only look so.
    #[must_use]
    pub fn is_part_of_bevy(&self) -> bool {
        match self.why {
            Why::UnknownType => self.what.starts_with("bevy_"),
            Why::NoLoader => true,
            _ => false,
        }
    }
}

impl fmt::Display for LeftOut {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            file,
            line,
            what,
            why,
        } = self;
        write!(f, "{file}, line {line}: `{what}` is left out: {why}")
    }
}

/// Why a part of a file is not in the scene.
#[derive(Clone, Debug, Eq, PartialEq, thiserror::Error)]
#[non_exhaustive]
pub enum Why {
    /// The registry of Bevy has no type with this name.
    #[error("the game has no such type, or it lacks `#[derive(Reflect)]`")]
    UnknownType,
    /// The type cannot be put on a thing.
    #[error("it is no component, or it lacks `#[reflect(Component)]`")]
    NoComponent,
    /// It is a resource, of which the game has one.
    #[error("it belongs to the whole game, and to no thing")]
    OfTheGame,
    /// It stands behind `@` or `~`.
    #[error("a file cannot use a template")]
    Template,
    /// The thing starts from another scene already.
    #[error("a thing can start from one scene only")]
    SecondScene,
    /// The name of another scene is no path.
    #[error("this is no path of a file")]
    NoPath,
    /// The path leads out of the folder with the files of the game, or to another kind of place.
    #[error("it is outside the files of the game")]
    Outside,
    /// The path names a part of a file, behind `#`.
    #[error("a scene comes as a whole, so its path has no `#`")]
    PartOfAFile,
    /// The other scene cannot be used.
    #[error("{0}")]
    Scene(String),
    /// `Name` holds something else than one text.
    #[error("the name of a thing is one text")]
    Name,
    /// A list of things does not work as one.
    #[error("{0}")]
    Relationship(&'static str),
    /// The program has nothing that loads files like this.
    #[error("this program loads no files of this kind")]
    NoLoader,
    /// The value does not fit its type.
    #[error("{0}")]
    Value(String),
    /// The reader knows more kinds of parts than this loader.
    #[error("it is of an unknown kind")]
    UnknownKind,
}
