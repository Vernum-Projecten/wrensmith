// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fmt;

use serde::{Deserialize, Serialize};

/// The most bytes in a [`Text`].
const LONGEST: usize = 4096;

/// A text with a limit.
///
/// One that came from the engine can hold parts of files of the project. Show it as plain
/// text, and leave it out of logs.
#[derive(Clone, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(try_from = "String", into = "String")]
pub struct Text(String);

/// A text is longer than 4,096 bytes.
#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
#[error("the text is longer than {LONGEST} bytes")]
pub struct TextTooLong;

impl Text {
    /// Takes a text as it is.
    ///
    /// # Errors
    ///
    /// Returns an error when it is longer than 4,096 bytes.
    pub fn new(text: impl Into<String>) -> Result<Self, TextTooLong> {
        let text = text.into();
        if text.len() <= LONGEST {
            Ok(Self(text))
        } else {
            Err(TextTooLong)
        }
    }

    /// Takes the first 4,096 bytes of a text, for a description that may lose its end.
    #[must_use]
    pub fn shortened(text: &str) -> Self {
        let end = text.floor_char_boundary(LONGEST);
        Self(text.get(..end).unwrap_or_default().to_owned())
    }

    /// Returns the text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for Text {
    type Error = TextTooLong;

    fn try_from(text: String) -> Result<Self, TextTooLong> {
        Self::new(text)
    }
}

impl From<Text> for String {
    fn from(text: Text) -> Self {
        text.0
    }
}

/// Shows how long the text is, and never the text, because this ends up in logs.
impl fmt::Debug for Text {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Text({} bytes)", self.0.len())
    }
}
