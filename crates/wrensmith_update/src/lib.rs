// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Finds a new version of the app, checks it, and puts it in place when the app ends.
//!
//! It reads the signed file about versions, downloads the package, checks each byte of it, and keeps one
//! [`State`] for the interface. The last step always leaves a person with a working app (ADR 0047).
//!
//! - [`Updates`] does the work in the background and never holds up the interface
//! - [`State`] says what to show, and [`Problem`] what went wrong
//! - [`Offer`] is a new version, with what changed since the one that runs
//! - [`Keeper`] says whether the app replaces itself, or is updated in another way
//! - [`answer_when_asked`] and [`Starts`] stand in the first lines of `main`. The first lets an older version
//!   try this one, and the second helps when no window came

mod download;
mod downloads;
mod keeper;
mod memory;
mod offer;
mod own;
mod place;
mod problem;
mod seal;
mod setup;
mod starts;
mod state;
mod system;
mod trial;
mod updates;
mod versions;
mod web;

pub use keeper::Keeper;
pub use offer::{Change, Fits, Offer};
pub use problem::{Cause, Problem};
pub use semver::Version;
pub use setup::{Keys, Setup, Source, TEAM, TRIAL, Trial};
pub use starts::{Help, Starts};
pub use state::{Amount, State, Step};
pub use trial::answer_when_asked;
pub use updates::{Asked, Next, Updates};
pub use versions::VALID_DAYS;
