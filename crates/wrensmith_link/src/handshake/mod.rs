// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! How the two processes find each other, and agree on a version before anything else.
//!
//! 1. The app opens a [`Door`](crate::app::Door) and starts the engine. It writes an
//!    [`Invitation`] to the input of the engine, which no list of processes shows.
//! 2. The engine connects, shows the token of the invitation, and says what it is.
//! 3. The app looks whether both have a protocol in common and whether the engine has the
//!    Bevy of the project. It welcomes the engine, or says why not.
//! 4. The engine connects a second time for the pictures, with a token from the welcome.
//!
//! An app of any version has to read the greeting of an engine of any version, and the other
//! way round, so these messages follow the rules of [`message`](crate::message) for ever, and
//! no version of the protocol changes them.

mod greeting;
mod introduction;
mod invitation;
#[cfg(test)]
mod tests;
mod token;
mod versions;

pub(crate) use greeting::{Greeting, Welcome};
pub use introduction::{Abilities, Introduction};
pub use invitation::{Invitation, InvitationError};
pub(crate) use token::Token;
pub use versions::{OLDEST_PROTOCOL, PROTOCOL};
pub(crate) use versions::{Protocols, WhyNot, same_line};
