// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the app and the engine say about an open scene.
//!
//! The engine holds the scene. The app and an agent change it with the same questions, and every
//! change comes back as an [`Event`](super::Event), whoever made it.

mod command;
mod compare;
mod content;
mod drag;
mod follow;
mod keep;
mod state;
mod text;
mod time;

pub use command::{
    EditScene, GoToStep, GroupThings, ListChange, PlaceThings, Redo, SceneAuthor, SceneCommand,
    SceneEdit, SceneEdited, StepNumber, ThingHolder, ThingNumber, ThingPlace, Undo, UngroupThings,
};
pub use compare::{
    ChangedBy, ChangedTopic, ChosenSide, CompareWithFile, ComparedMoment, ComparedScene,
    FoundChange, FoundClash, FoundDifference, KeepBoth, ToldApart, WhatChanged,
};
pub use content::{
    CopiedThings, CopyThings, ListSteps, ListThings, PartInfo, ReadThing, ReadTree, RelatedInfo,
    StepInfo, Steps, ThingContent, ThingInTree, ThingInfo, Things,
};
pub use drag::{
    Dragged, EndDrag, FindGround, FindPlaceAt, FindPlaces, FindPlacesIn, FollowDrag, FoundGround,
    FoundPlaceAt, FoundPlaces, ThingAt,
};
pub use follow::{
    ChangeShown, CompleteValues, CompletedValues, ForgetScene, SceneBytes, ShowScene, ValueInside,
};
pub use keep::ForgetWork;
pub use state::{
    AnswerFileChange, FileAnswer, LookAtScene, SaveScene, SceneChanges, SceneFile, SceneState,
    ThingParts,
};
pub use text::SceneText;
pub use time::UnixMillis;
