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

impl ReasonCode {
    /// Whether the scene that the problem names ended the engine. After the next start it would do
    /// that again.
    pub(crate) const fn blames_the_scene(self) -> bool {
        matches!(
            self,
            Self::FileNeverEnds
                | Self::MemoryFull
                | Self::GraphicsMemoryFull
                | Self::GraphicsFailed
        )
    }
}

/// The kinds of problems that the engine knows.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ReasonCode {
    /// The file is not there. It has a value when the file has no place in the project: the path in
    /// the scene.
    FileMissing,
    /// The path or a link in it leads out of the project. Its value is the path in the scene, when
    /// the file has no place in the project.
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
    /// A part of a model stands inside itself.
    ModelNotATree,
    /// The model makes too many parts. Its values are their number and the limit.
    ModelTooManyParts,
    /// The model unpacks to too much, or its numbers do not fit its data. Its value is the limit in
    /// MiB.
    ModelTooLarge,
    /// The picture unpacks to too much. Its value is the limit in MiB.
    PictureTooLarge,
    /// A side of the picture is too long for the graphics card. Its value is the longest one.
    PictureTooLong,
    /// The picture has another shape than its place needs. Its values are the component, and
    /// `cube`, `volume` or `flat` for the shape that it needs.
    PictureOfWrongShape,
    /// The engine reads this file for a long time. Its value is how many seconds.
    FileTakesLong,
    /// The engine cannot stop reading these files of an earlier scene, so it starts again. Its
    /// values are their names.
    FileNeverEnds,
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
    /// The letters of a text are too large, so the view shows them smaller. Its value is the
    /// largest size.
    TextTooLarge,
    /// The engine shows these relationships as if they were `Children`, and cannot save the scene.
    /// Its values are their names.
    OtherRelationships,
    /// The engine cannot save the scene, because it does not keep a comment or a template with
    /// values. Its values are the lines.
    WouldGetLost,
    /// The engine leaves a file out, because it may not take so much more memory. Its value is how
    /// many MiB the file needs.
    NoMemoryForFile,
    /// The scene has more problems than the engine tells.
    MoreProblems,
    /// The scene has a main window, and the view has one of its own.
    SecondWindow,
    /// The processor draws, because nothing else can.
    DrawnByTheProcessor,
    /// The engine has a mistake and stopped.
    EngineBroke,
    /// The engine took too much of the memory of the computer and stopped. Its first value is the
    /// limit in MiB, and the others are the files that it read.
    MemoryFull,
    /// The connection to the graphics card was lost.
    GraphicsLost,
    /// The graphics card does not answer.
    GraphicsHang,
    /// The memory of the graphics card is full.
    GraphicsMemoryFull,
    /// The graphics card failed in another way.
    GraphicsFailed,
    /// The driver of the graphics card did not build a shader, and gave no fault of the shader as
    /// the reason.
    ShaderRefused,
    /// There is a graphics card, and it did not open. The next try can work.
    GraphicsNotOpened,
    /// The system does not give the engine what it needs. Its value is what the system said.
    SystemRefused,
    /// The view shows these relationships as if they were `Children`. Its values are their names.
    ShownAsChildren,
    /// The text of an edit is no scene, part or value. Its value is the sign that is wrong.
    TextRefused,
    /// The scene has no such thing. Its value is its number.
    ThingGone,
    /// The thing has no such part. Its value is the number of the thing.
    PartGone,
    /// The thing has this part already. Its value is the number of the thing.
    PartIsThere,
    /// The text is no component, no template and no other scene.
    NotAPart,
    /// The text is no type for a list of things.
    NotARelationship,
    /// Another thing has the same name, and something points to it. Its value is the number of that
    /// other thing.
    NameIsTaken,
    /// Something points to the thing by its name. Its value is the number of the thing.
    NameIsNeeded,
    /// A thing has no `Transform`, so it cannot be lined up with others. Its value is the name of the thing, when it has
    /// one.
    ThingWithoutPlace,
    /// The part has no values, because it is a name or another scene.
    NoValues,
    /// The way to a value leads to nothing. Its value is how many steps of it are right.
    NoSuchValue,
    /// The file leaves out the values around this one, and the engine does not know them, because it
    /// does not know the type. Its value is how many steps are there.
    ValuesAroundUnknown,
    /// A row of a list is another one now, or it is gone. Its value is the number.
    RowChanged,
    /// The library of the game is too old for the first list of values in a scene.
    ListNeedsLibrary,
    /// The first list of values came into a scene, and nobody knows whether the library of the game reads one.
    ListMayNeedLibrary,
    /// Only the last value without a name can be left out.
    NotTheLast,
    /// A thing cannot move into itself.
    IntoItself,
    /// A scene would be inside itself, perhaps through others. Its value is the file of that scene.
    SceneInItself,
    /// Two scenes are inside each other, perhaps through others, so a game shows nothing of the scene. The first value is
    /// the file of the one that has the other in it again, and the second one is that other. The third one is the file of
    /// the one in this scene that leads there, and the last one is the key of its part. The engine gives only the first
    /// value.
    ScenesInCircle,
    /// The command names nothing to change.
    NothingNamed,
    /// The list of undo did not fit the scene and is empty now. The scene is whole.
    UndoLost,
    /// The unsaved edits that a crash left are damaged, so the scene comes from its file.
    WorkDamaged,
    /// A newer version kept the unsaved edits of this scene. They stay where they are, and this
    /// version keeps none for it.
    WorkFromNewer,
    /// The unsaved edits of this scene were kept for a project at the same place, and nobody knows whether it was this
    /// one. The scene has them.
    WorkOfUnknownProject,
    /// The unsaved edits of this scene cannot be kept for a crash. Its value is what the system said.
    WorkNotKept,
    /// The new text of a scene could not be read again, so the old file stayed. That is a mistake of
    /// the engine. Its value is the line.
    TextNotReadable,
    /// The engine draws with DirectX 12, and this version of Bevy then leaves sprites out or puts them
    /// in the wrong place, and can give a model that changes its shape the wrong one. The scene is right.
    WrongWithDirectX12,
    /// The game says what these lists of things mean, so the view shows the things at their own place.
    /// Its values are the names of the lists.
    OwnRelationships,
    /// With these other scenes in it, too many things of the scene stand inside each other. The view leaves
    /// them out, and no game can load the scene. Its values are their paths.
    OtherSceneTooDeep,
    /// With these other scenes in it, the scene gets too large. The view leaves them out, and no game can
    /// load the scene. Its values are their paths.
    OtherSceneTooLarge,
    /// An edit sets a value inside one that the file leaves out. Only the engine knows the values around
    /// it, and none runs, or it gave no answer in time. The same edit can work later.
    ViewHasToRun,
    /// The view did not say in time where things stand, because it was busy.
    ViewTooBusy,
    /// A thing looks different inside another one, because that one is turned and scaled unevenly. It stands at the
    /// same place.
    ShapeChanged,
    /// A component does nothing on the thing that has it. Its values are the component, what it belongs on, such as
    /// "a lamp", and the components that are missing there.
    Misplaced,
    /// What is around the new place of a thing got a `Transform` in the same edit, because the thing would jump without
    /// it. Its values are the names, and one without a name is empty.
    GotTransform,
    /// Other things are in what got a `Transform`. They can stand elsewhere now, where the file has them.
    OthersCanMove,
    /// A thing cannot keep its place in another one, because something is scaled to nothing there.
    NoPlaceInside,
    /// This thing has more than a group has, and that would be lost.
    NotAGroup,
    /// A component has too many values. Its value is the limit.
    TooManyValues,
    /// The disk is full, so a file was not written.
    DiskFull,
    /// Nobody may write the file, or its disk is read-only.
    MayNotWrite,
    /// A file was not written for another reason. Its value is what the system said.
    NotWritten,
    /// The model or the picture shows nothing.
    NothingToSee,
    /// A code that this version does not know.
    #[serde(other)]
    Unknown,
}
