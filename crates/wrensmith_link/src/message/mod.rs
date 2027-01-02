// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the app and the engine say to each other.
//!
//! - A [`Question`] goes to the engine and gets exactly one answer.
//! - An [`Input`] goes to the engine and gets none. The next picture shows what it did.
//! - An [`Event`] comes from the engine by itself.
//!
//! What is asked about the scenes themselves, such as [`EditScene`], [`Undo`] and [`SaveScene`], is no question for
//! the engine. The desk of the app answers it (ADR 0048).
//!
//! # Adding a message
//!
//! A new question is a new type and a new line in `question.rs`. The engine names the
//! questions that it knows when it starts, so an app that is newer than its engine can ask
//! [`can`](crate::app::Engine::can) and leave a button out. [`PROTOCOL`](crate::PROTOCOL)
//! stays the same for that.
//!
//! These rules keep an old and a new version together. A recorded message in
//! `tests/recorded` fails when one of them is broken.
//!
//! - The name of a message, a field or a choice never changes, and never comes back with
//!   another meaning.
//! - A new field has a default value, which means what an old version did.
//! - A field that is not needed any more is still sent as long as an old version needs it.
//! - An unknown field is left out. An unknown message is refused, and the connection stays.
//! - Everything else is a new version of the protocol.

mod event;
mod input;
mod key;
mod path;
mod place;
mod question;
mod reason;
mod refusal;
mod scene;
#[cfg(test)]
mod tests;
mod text;
mod values;
mod view;
mod viewing;

pub use event::{Event, FolderFound, Leaving};
pub use input::{Button, Input, InputNumber, Modifiers, Scroll};
pub use key::{Key, NamedKey};
pub use path::{PathInProject, PathInProjectError};
pub use place::{NotAbsolute, ProjectFolder};
pub(crate) use question::{AnyQuestion, reply_to};
pub use question::{
    Asked, CloseProject, Done, End, LoadScene, Loaded, OpenProject, QUESTIONS, Question,
};
pub use reason::{Reason, ReasonCode};
pub use refusal::Refusal;
pub use scene::{
    AnswerFileChange, ChangeShown, CompleteValues, CompletedValues, CopiedThings, CopyThings,
    Dragged, EditScene, EndDrag, FileAnswer, FindPlaces, FindPlacesIn, FollowDrag, ForgetScene,
    ForgetWork, FoundPlaces, GoToStep, ListSteps, ListThings, LookAtScene, PartInfo, PlaceThings,
    ReadThing, ReadTree, Redo, RelatedInfo, SaveScene, SceneAuthor, SceneBytes, SceneChanges,
    SceneCommand, SceneEdit, SceneEdited, SceneFile, SceneState, SceneText, ShowScene, StepInfo,
    StepNumber, Steps, ThingAt, ThingContent, ThingHolder, ThingInTree, ThingInfo, ThingNumber,
    ThingParts, ThingPlace, Things, Undo, UnixMillis, ValueInside,
};
pub use text::{Text, TextTooLong};
pub use values::{
    ChoiceInfo, DescribeTypes, DescribedTypes, FieldInfo, LeftOutPart, PartFrom, PartNow,
    ReadValues, ThingValues, TypeInfo, ValueKind, ValueLimits, ValueNow, WhyLeftOut, WhyLocked,
};
pub use view::{MOST_PIXELS, PixelSize, Point, ViewSize};
pub use viewing::{
    Amount, CameraMove, CameraPlace, CameraStand, ChangeView, HandleSpace, HandleTool, HelperKind,
    HideAndLock, MoveCamera, MoveThings, NamedThing, Position, ReadSelection, ReadView, Select,
    SelectHow, SelectWhat, Selection, Shading, SnapSteps, ThingMove, ViewChange, ViewSide,
    ViewState, WhyUnseen,
};
