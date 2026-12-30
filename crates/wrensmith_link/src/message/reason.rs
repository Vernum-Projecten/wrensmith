// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use serde::{Deserialize, Serialize};

use super::Text;

/// What a problem is, for an app that explains it in the language of the user.
///
/// The English text beside it says the same. Use that when the code is
/// [`Unknown`](ReasonCode::Unknown).
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[non_exhaustive]
pub struct Reason {
    /// What it is.
    pub code: ReasonCode,
    /// The names and numbers that belong to it. Each code says which ones.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub values: Vec<Text>,
    /// How many values there are after these, when they are too many for one message.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub more: u32,
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde calls it with a reference"
)]
const fn is_zero(number: &u32) -> bool {
    *number == 0
}

impl Reason {
    /// A reason that needs no values.
    #[must_use]
    pub const fn new(code: ReasonCode) -> Self {
        Self {
            code,
            values: Vec::new(),
            more: 0,
        }
    }

    /// Adds a value.
    #[must_use]
    pub fn with(mut self, value: &str) -> Self {
        self.values.push(Text::shortened(value));
        self
    }
}

/// The kinds of problems that the engine knows.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ReasonCode {
    /// The file is not there.
    FileMissing,
    /// The path or a link in it leads out of the project.
    FileOutside,
    /// The file is too large. Its value is the limit in MiB.
    FileTooLarge,
    /// The system does not give the file. Its value is what the system said.
    FileRefused,
    /// The content of the file is broken. Its value is what its reader said.
    FileBroken,
    /// Nothing in the engine reads files of this kind.
    FileOfUnknownKind,
    /// The file has no part with this name. Its value is the name.
    PartMissing,
    /// The parts of a model stand too deep inside each other. Its value is the limit.
    ModelTooDeep,
    /// The file is a world of Bevy, which the engine does not show.
    WorldOfBevy,
    /// The place in the project is no file.
    NotAFile,
    /// The name of the file is not the name of a scene.
    NotAScene,
    /// The file is no text in UTF-8.
    NotUtf8,
    /// The scene has too many brackets inside each other. Its value is the limit.
    SceneTooDeep,
    /// The scene has too many things and components. Its value is the limit.
    SceneTooLarge,
    /// A sign stands where it does not belong. Its value is the sign.
    WrongSign,
    /// The scene ends in the middle of something.
    EndsTooEarly,
    /// The scene has another mistake. Its value is what the reader said.
    SceneBroken,
    /// The engine does not know these components. Its values are their names.
    UnknownComponents,
    /// These types are no components. Its values are their names.
    NotComponents,
    /// The engine does not make what comes from these templates. Its values are their names.
    Templates,
    /// The engine does not make what comes from these other scenes. Its values are their paths.
    OtherScenes,
    /// A value in the scene does not fit. Its value is what the reader said.
    ValueRefused,
    /// The scene has a main window, and the view has one of its own.
    SecondWindow,
    /// The processor draws, because nothing else can.
    DrawnByTheProcessor,
    /// The engine has a mistake and stopped.
    EngineBroke,
    /// The connection to the graphics card was lost.
    GraphicsLost,
    /// The graphics card does not answer.
    GraphicsHang,
    /// The memory of the graphics card is full.
    GraphicsMemoryFull,
    /// The graphics card failed in another way.
    GraphicsFailed,
    /// The system does not give the engine what it needs. Its value is what the system said.
    SystemRefused,
    /// A code that this version does not know.
    #[serde(other)]
    Unknown,
}
