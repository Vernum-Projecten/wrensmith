// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! How large a scene may get with all the scenes in it.

use wrensmith_bsn::Limits;

/// The most text of all parts together, counted for each use of a file. Every use makes its own values.
const MOST_BYTES: usize = 64 << 20;

/// What a scene needs, before anything of it is made.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Size {
    /// The things and their components.
    pub parts: usize,
    /// The bytes of text that the components are made from.
    pub bytes: usize,
}

/// With the scenes in it, a scene is more than a program can hold.
#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
#[non_exhaustive]
pub enum TooLarge {
    /// It has too many things and components.
    #[error("with the scenes in it, the scene has more than {0} parts")]
    Parts(usize),
    /// It has too much text.
    #[error("with the scenes in it, the scene has more than {0} bytes of text")]
    Bytes(usize),
    /// Things stand too deep inside each other. Bevy calls itself for each of them.
    #[error("with the scenes in it, more than {0} things stand inside each other")]
    Depth(usize),
}

impl Size {
    /// Adds another one.
    #[must_use]
    pub const fn with(self, other: Self) -> Self {
        Self {
            parts: self.parts.saturating_add(other.parts),
            bytes: self.bytes.saturating_add(other.bytes),
        }
    }

    /// Takes another one away.
    #[must_use]
    pub const fn without(self, other: Self) -> Self {
        Self {
            parts: self.parts.saturating_sub(other.parts),
            bytes: self.bytes.saturating_sub(other.bytes),
        }
    }

    /// Refuses more than a program can hold.
    ///
    /// # Errors
    ///
    /// Returns which limit it goes over.
    pub fn check(self) -> Result<(), TooLarge> {
        let most = Limits::default().parts;
        if self.parts > most {
            Err(TooLarge::Parts(most))
        } else if self.bytes > MOST_BYTES {
            Err(TooLarge::Bytes(MOST_BYTES))
        } else {
            Ok(())
        }
    }
}

/// Refuses things that stand too deep inside each other. One at the top has the depth 1.
///
/// # Errors
///
/// Returns the limit.
pub fn check_depth(depth: usize) -> Result<(), TooLarge> {
    let most = Limits::default().depth;
    if depth > most {
        return Err(TooLarge::Depth(most));
    }
    Ok(())
}
