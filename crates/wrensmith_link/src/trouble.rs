// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the app hears when something goes wrong with a file or a scene.

use std::fmt;

use crate::message::{Event, PathInProject, Reason, ReasonCode, Refusal, Text};

/// Something that went wrong, for the user: an English text, and a code that the app can explain
/// in another language.
///
/// The engine and the part of the app that holds the scenes both make them, so the person reads the same words
/// from each.
#[derive(Clone, Eq, PartialEq)]
pub struct Trouble {
    /// The English text.
    pub text: String,
    reason: Reason,
}

impl Trouble {
    /// Makes one with a code.
    #[must_use]
    pub fn new(code: ReasonCode, text: impl Into<String>) -> Self {
        Self::because(Reason::new(code), text)
    }

    /// Makes one with a code that has its values already.
    #[must_use]
    pub fn because(reason: Reason, text: impl Into<String>) -> Self {
        let text = text.into();
        Self { text, reason }
    }

    /// Adds a name or a number that belongs to the code.
    #[must_use]
    pub fn with(mut self, value: &str) -> Self {
        self.reason = self.reason.with(value);
        self
    }

    /// Whether it has this code.
    #[must_use]
    pub fn is(&self, code: ReasonCode) -> bool {
        self.reason.code == code
    }

    /// Takes the part that an app explains in another language.
    #[must_use]
    pub fn into_reason(self) -> Reason {
        self.reason
    }

    /// Says it about a file, a scene or both.
    #[must_use]
    pub fn into_event(self, file: Option<PathInProject>, scene: Option<PathInProject>) -> Event {
        Event::Problem {
            file,
            scene,
            text: Text::shortened(&self.text),
            reason: Some(self.reason),
        }
    }

    /// Says that this scene does not have it any more.
    #[must_use]
    pub fn is_gone(&self, scene: Option<PathInProject>) -> Event {
        let reason = self.reason.code;
        Event::ProblemGone { scene, reason }
    }

    /// Says that a scene cannot be read.
    #[must_use]
    pub fn in_scene(self, line: Option<u32>) -> Refusal {
        Refusal::SceneNotReadable {
            problem: Text::shortened(&self.text),
            line,
            reason: Some(self.reason),
        }
    }

    /// Says that a project cannot be opened.
    #[must_use]
    pub fn in_project(self) -> Refusal {
        Refusal::ProjectNotReadable {
            problem: Text::shortened(&self.text),
            reason: Some(self.reason),
        }
    }
}

/// Leaves the text out, because it can hold content of the project and this ends up in the log.
impl fmt::Debug for Trouble {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}", self.reason.code)
    }
}
