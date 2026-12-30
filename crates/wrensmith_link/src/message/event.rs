// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use serde::{Deserialize, Serialize};

use super::{PathInProject, Reason, SceneChanges, SceneState, Selection, Text, ViewState};

/// What the engine tells by itself.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Event {
    /// Something went wrong that belongs to no question, such as a model that is missing
    /// after its scene was loaded. The engine goes on.
    ///
    /// The same one can come again when its scene opens again, so show it once for each file and
    /// text.
    Problem {
        /// The file that has the problem, when it is one.
        #[serde(default)]
        file: Option<PathInProject>,
        /// The scene that has it, also when the file is another one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        scene: Option<PathInProject>,
        /// What happened, in English.
        text: Text,
        /// The same for an app that speaks another language.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<Reason>,
    },
    /// The graphics card gets its programs ready for a long time, so the view lacks something.
    /// The first scene after a start or an update can take many seconds on a slow computer.
    Preparing {
        /// Whether that goes on. When it is over, the next picture is complete.
        goes_on: bool,
    },
    /// A scene that is open is different, or stands differently. It comes for every edit, undo, save
    /// and change of the file, whoever made it, and when a scene comes into the engine.
    SceneChanged {
        /// The file of the scene.
        scene: PathInProject,
        /// What is different in it.
        changes: SceneChanges,
        /// How it stands now.
        state: SceneState,
    },
    /// Something else is selected in a scene, whoever did it. A thing that is gone is not selected
    /// any more.
    SelectionChanged {
        /// The file of the scene.
        scene: PathInProject,
        /// Everything that is selected now.
        selection: Selection,
    },
    /// The view stands in another way, whoever did it. While the camera moves, this comes with
    /// every picture.
    ViewChanged {
        /// The scene in the view, if there is one.
        scene: Option<PathInProject>,
        /// How it stands now.
        state: ViewState,
    },
}

impl Event {
    /// Returns the same news in few words, for one that is too large for a message. The app then
    /// asks for the rest. Nothing for one that is always small.
    pub(crate) fn shorter(&self) -> Option<Self> {
        match self {
            Self::SceneChanged {
                scene,
                changes,
                state,
            } if !changes.everything => Some(Self::SceneChanged {
                scene: scene.clone(),
                changes: SceneChanges::everything(),
                state: *state,
            }),
            _ => None,
        }
    }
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
