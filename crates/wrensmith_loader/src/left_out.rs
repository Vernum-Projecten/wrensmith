// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::HashMap;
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
    /// How often that is so. A scene that is used often says it each time.
    pub times: usize,
}

/// The most different notes that a scene keeps. Nobody reads more, and each one takes memory.
const MOST: usize = 1000;

/// What is left out of a scene, each fault once.
#[derive(Debug, Default)]
pub(crate) struct Notes {
    pub(crate) list: Vec<LeftOut>,
    places: HashMap<(AssetPath<'static>, usize, String, Why), usize>,
    /// How many others there are.
    pub(crate) more: usize,
}

impl Notes {
    pub(crate) fn add(&mut self, note: LeftOut) {
        let key = (
            note.file.clone(),
            note.line,
            note.what.clone(),
            note.why.clone(),
        );
        let place = self.places.get(&key).copied();
        if let Some(known) = place.and_then(|place| self.list.get_mut(place)) {
            known.times = known.times.saturating_add(note.times);
        } else if self.list.len() < MOST {
            self.places.insert(key, self.list.len());
            self.list.push(note);
        } else {
            self.more = self.more.saturating_add(note.times);
        }
    }

    pub(crate) fn add_all(&mut self, notes: &Self) {
        notes.list.iter().cloned().for_each(|note| self.add(note));
        self.more = self.more.saturating_add(notes.more);
    }
}

impl LeftOut {
    /// Whether this program runs without a part of Bevy that it needs. A name can also only look so.
    #[must_use]
    pub fn is_part_of_bevy(&self) -> bool {
        match self.why {
            Why::UnknownType => self.what.starts_with("bevy_"),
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
            times,
        } = self;
        write!(f, "{file}, line {line}: `{what}` is left out: {why}")?;
        match times {
            0 | 1 => Ok(()),
            times => write!(f, " ({times} times)"),
        }
    }
}

/// Why a part of a file is not in the scene.
#[derive(Clone, Debug, Eq, Hash, PartialEq, thiserror::Error)]
#[non_exhaustive]
pub enum Why {
    /// The registry of Bevy has no type with this name.
    #[error("the game has no such type, or it lacks `#[derive(Reflect)]`")]
    UnknownType,
    /// Bevy does not list it, and the feature of this library that adds it is not on.
    #[error("`wrensmith_loader` in `Cargo.toml` needs the feature `{0}` for it")]
    Feature(&'static str),
    /// The type cannot be put on a thing.
    #[error("it is no component, or it lacks `#[reflect(Component)]`")]
    NoComponent,
    /// It is a resource, of which the game has one.
    #[error("it belongs to the whole game, and only a thing with `SceneSettings` can have it")]
    OfTheGame,
    /// A scene inside another one has settings of its own.
    #[error("the settings of a scene count only when the game spawns it itself")]
    InsideAnotherScene,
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
    #[error("nothing in this program loads this file")]
    NoLoader,
    /// The value does not fit its type.
    #[error("{0}")]
    Value(String),
    /// The reader knows more kinds of parts than this loader.
    #[error("it is of an unknown kind")]
    UnknownKind,
}
