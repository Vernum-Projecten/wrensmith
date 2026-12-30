// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use serde::{Deserialize, Serialize};

use super::{PathInProject, Text};

/// What the engine tells by itself.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Event {
    /// Something went wrong that belongs to no question, such as a model that is missing
    /// after its scene was loaded. The engine goes on.
    Problem {
        /// The file that has the problem, when it is one.
        #[serde(default)]
        file: Option<PathInProject>,
        /// What happened.
        text: Text,
    },
}

/// Why the engine ends in good order.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Leaving {
    /// The app asked for it with [`End`](super::End), or left itself.
    Asked,
    /// No graphics card can draw the scene. Starting again does not help.
    NoGraphics,
    /// A reason that this version does not know.
    #[serde(other)]
    Unknown,
}
