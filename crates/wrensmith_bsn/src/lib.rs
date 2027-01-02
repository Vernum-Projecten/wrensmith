// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Reads the text of a `.bsn` file, the scene files of Bevy.
//!
//! It follows the reader that Bevy merged for version 0.21 and the macro `bsn!` of Bevy 0.20.1.
//! It knows no type and makes no entity. [`read`] returns the scene as a tree, and [`read_into`]
//! hands each part to a [`Sink`] while it reads, for a program that builds something of its own.
//!
//! A file can come from anywhere. So [`Limits`] hold before memory is taken, and a [`Mistake`]
//! has a line. [`NotYet`] names what this reader takes and the reader of Bevy does not.
//!
//! A game that loads scenes needs [`read`] or [`read_into`], and the tree. The rest is
//! for the editor, which writes files too: [`read_part`], [`read_value`], [`trivia`], [`not_yet()`],
//! [`is_name`], [`quote`] and [`Limits::check_size`].
//!
//! ```
//! let scene = wrensmith_bsn::read("#Door Transform { x: 1.5 }")?;
//! let door = &scene.things[0];
//! assert_eq!(door.name(), Some("Door"));
//! # Ok::<(), wrensmith_bsn::Mistake>(())
//! ```

mod mistake;
mod not_yet;
mod quotes;
mod read;
mod tree;
pub mod trivia;
mod work;

pub use mistake::{Mistake, MistakeKind};
pub use not_yet::{NotYet, NotYetFound, not_yet};
pub use quotes::{is_name, quote};
pub use read::{Limits, Sink, read_into, read_part, read_value};
pub use tree::{
    Fields, LIST, ListedValue, NamedValue, PAIR, Part, PartKind, Path, Related, Scene, Thing,
    Value, ValueKind, read,
};
