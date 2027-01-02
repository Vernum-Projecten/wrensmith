// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Scenes as documents, and every edit of them as a command with undo.
//!
//! An [`OpenScene`] is a [`Document`] with its list of undo. The document keeps every byte of its
//! file: comments, order, space, and what nobody knows. A [`Command`] changes it, and says with
//! [`Changes`] what is different, so that the view can follow. [`mod@file`] reads, saves and
//! recovers scenes.
//!
//! This crate knows no type of a game. Values are the text of the file and the tree that
//! `wrensmith_bsn` makes of it. It works with memory, and only [`mod@file`] waits for the disk.

mod belongs;
mod command;
mod document;
mod edit;
pub mod file;
mod handover;
mod history;
mod join;
mod pieces;
mod reload;
mod text;

pub use belongs::{Misplaced, brought_by, is_for_a_camera, is_known, lacking, misplaced};
pub use command::{Author, Command, CommandName, Edit, Gesture, Holder, Place, RowChange};
pub use document::{
    Broken, Changes, Document, ListView, PartView, PartsChanged, ThingId, ThingView, is_common,
    is_other_scene, says_what_it_is, short_kind,
};
pub use edit::{EditError, FieldPath, FieldPathError, MissingValue, Step, Types};
pub use handover::Handover;
pub use history::{
    CommandError, Done, FoundValues, InTheWay, OpenScene, ReadAgainError, StepId, StepView,
};
pub use join::{
    Change, Choice, Choices, Clash, Comparison, Difference, DifferenceKind, JoinError, Side,
    ToldApart, Topic,
};
pub use wrensmith_bsn::{Mistake, MistakeKind, NotYet, NotYetFound, is_name};
