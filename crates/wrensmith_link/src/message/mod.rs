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
//! questions that it can answer when it starts, and the app asks [`can`](crate::app::Engine::can)
//! and leaves a button out. [`PROTOCOL`](crate::PROTOCOL) stays the same for that.
//!
//! # Changing a message
//!
//! Until 1.0.0 no version reads the messages of another one (ADR 0058). A change of a message that exists
//! gives [`PROTOCOL`](crate::PROTOCOL) the next number, and an app and an engine with other numbers say that
//! they do not fit together. A recorded message in `tests/recorded` fails when one changed.

mod event;
mod input;
mod key;
mod path;
mod place;
mod question;
mod reason;
mod refusal;
mod scene;
mod small;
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
    AnswerFileChange, ChangeShown, ChangedBy, ChangedTopic, ChosenSide, CompareWithFile,
    ComparedMoment, ComparedScene, CompleteValues, CompletedValues, CopiedThings, CopyThings,
    Dragged, EditScene, EndDrag, FileAnswer, FindGround, FindPlaceAt, FindPlaces, FindPlacesIn,
    FollowDrag, ForgetScene, ForgetWork, FoundChange, FoundClash, FoundDifference, FoundGround,
    FoundPlaceAt, FoundPlaces, GoToStep, GroupThings, KeepBoth, ListChange, ListSteps, ListThings,
    LookAtScene, PartInfo, PlaceThings, ReadThing, ReadTree, Redo, RelatedInfo, SaveScene,
    SceneAuthor, SceneBytes, SceneChanges, SceneCommand, SceneEdit, SceneEdited, SceneFile,
    SceneState, SceneText, ShowScene, StepInfo, StepNumber, Steps, ThingAt, ThingContent,
    ThingHolder, ThingInTree, ThingInfo, ThingNumber, ThingParts, ThingPlace, Things, ToldApart,
    Undo, UngroupThings, UnixMillis, ValueInside, WhatChanged,
};
pub use small::{DrawSmallPicture, SmallPicture};
pub use text::{Text, TextTooLong};
pub use values::{
    ChoiceInfo, DescribeTypes, DescribedTypes, FieldInfo, LeftOutPart, PartFrom, PartNow,
    ReadValues, ThingValues, TypeInfo, ValueKind, ValueLimits, ValueNow, WhyLeftOut, WhyLocked,
};
pub use view::{MOST_PIXELS, PixelArea, PixelSize, Point, ViewSize};
pub use viewing::{
    Aims, Amount, CameraInGame, CameraMove, CameraPlace, CameraStand, ChangeView, DrawsIn, EndPick,
    HandleSpace, HandleTool, HelperKind, HideAndLock, LineUp, MoveCamera, MoveThings, NamedThing,
    PickThing, Picked, Position, ReadSelection, ReadView, Select, SelectHow, SelectWhat, Selection,
    Shading, SnapSteps, ThingMove, ViewChange, ViewSide, ViewState, WhyUnseen,
};
