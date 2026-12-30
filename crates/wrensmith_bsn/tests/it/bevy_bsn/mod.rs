// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The reader for `.bsn` that Bevy merged for version 0.21, to hold ours against.
//!
//! The files are those of <https://github.com/bevyengine/bevy/pull/26043>, merged on 15 October
//! 2026, at `81f4402854f2e427bcf88b110123ba84e07c5457`. Only its paths to modules, its form and two
//! notes differ. Its mistakes stay, because this is what Bevy does. Take the crate `bevy_bsn` when
//! Bevy 0.21 is there.

#![allow(
    warnings,
    let_underscore_drop,
    clippy::all,
    clippy::pedantic,
    clippy::restriction,
    reason = "it is the code of Bevy, as Bevy has it"
)]

pub(crate) mod lex;
pub(crate) mod parse;
pub(crate) mod parse_stream;
pub(crate) mod span;
pub(crate) mod types;
