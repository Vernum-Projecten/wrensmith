// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fmt;

use serde::{Deserialize, Serialize};

/// A piece of a scene, as it stands in its file. Only the size of a message limits it.
///
/// It comes from the project, so from somebody else. Show it as
/// [`Foreign`](wrensmith_project::Foreign) text, and leave it out of logs.
#[derive(Clone, Default, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
pub struct SceneText(String);

impl SceneText {
    /// Returns the text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Takes the text out.
    #[must_use]
    pub fn into_string(self) -> String {
        self.0
    }
}

impl From<String> for SceneText {
    fn from(text: String) -> Self {
        Self(text)
    }
}

impl From<&str> for SceneText {
    fn from(text: &str) -> Self {
        Self(text.to_owned())
    }
}

/// Shows how long the text is, and never the text, because this ends up in logs.
impl fmt::Debug for SceneText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "SceneText({} bytes)", self.0.len())
    }
}
