// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fmt;

use wrensmith_link::message::{Event, PathInProject, Reason, ReasonCode, Refusal, Text};

/// Something that went wrong, for the user: an English text, and a code that the app can explain
/// in another language.
#[derive(Clone, Eq, PartialEq)]
pub(crate) struct Trouble {
    pub(crate) text: String,
    reason: Reason,
}

impl Trouble {
    pub(crate) fn new(code: ReasonCode, text: impl Into<String>) -> Self {
        Self::because(Reason::new(code), text)
    }

    pub(crate) fn because(reason: Reason, text: impl Into<String>) -> Self {
        let text = text.into();
        Self { text, reason }
    }

    /// Adds a name or a number that belongs to the code.
    pub(crate) fn with(mut self, value: &str) -> Self {
        self.reason = self.reason.with(value);
        self
    }

    pub(crate) fn is(&self, code: ReasonCode) -> bool {
        self.reason.code == code
    }

    /// Takes the part that an app explains in another language.
    pub(crate) fn into_reason(self) -> Reason {
        self.reason
    }

    pub(crate) fn into_event(
        self,
        file: Option<PathInProject>,
        scene: Option<PathInProject>,
    ) -> Event {
        Event::Problem {
            file,
            scene,
            text: Text::shortened(&self.text),
            reason: Some(self.reason),
        }
    }

    /// Says that this scene does not have it any more.
    pub(crate) fn is_gone(&self, scene: Option<PathInProject>) -> Event {
        let reason = self.reason.code;
        Event::ProblemGone { scene, reason }
    }

    /// Says that a scene cannot be read.
    pub(crate) fn in_scene(self, line: Option<u32>) -> Refusal {
        Refusal::SceneNotReadable {
            problem: Text::shortened(&self.text),
            line,
            reason: Some(self.reason),
        }
    }

    /// Says that a project cannot be opened.
    pub(crate) fn in_project(self) -> Refusal {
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
