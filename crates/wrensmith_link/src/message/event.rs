// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use serde::{Deserialize, Serialize};

use super::{
    Aims, PathInProject, Reason, ReasonCode, SceneChanges, SceneState, Selection, Text, ThingAt,
    ThingNumber, ViewState, WhyUnseen,
};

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
    /// What was wrong with a scene is over, because its cause is gone. It can come again as a new
    /// [`Event::Problem`].
    ProblemGone {
        /// The scene that had it, or nothing for one of the engine itself.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        scene: Option<PathInProject>,
        /// Which kind of problem is over, with all that the engine said of this kind about the scene.
        reason: ReasonCode,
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
    /// The engine did not find the folder that the person trusted, when it opened or saved a file. The
    /// folder can be back already. An answer that counts only while the disk is there has ended.
    ///
    /// It comes once for each time that this changes, and some can be left out or come in another order. So
    /// ask the disk what is there now, and do not go by the last one.
    FolderMissing {
        /// What the engine found.
        found: FolderFound,
    },
    /// Something else is selected in a scene, whoever did it. A thing that is gone is not selected
    /// any more.
    SelectionChanged {
        /// The file of the scene.
        scene: PathInProject,
        /// Everything that is selected now.
        selection: Selection,
    },
    /// The scene has other cameras or lights than before, or its game starts with another one.
    AimsChanged {
        /// The file of the scene, which is the one in the view.
        scene: PathInProject,
        /// What it has now.
        aims: Aims,
    },
    /// Whether somebody can see the thing that was selected last, when that is new. It waits while the camera moves.
    Unseen {
        /// The file of the scene.
        scene: PathInProject,
        /// The thing.
        thing: ThingNumber,
        /// Why nobody sees it, or nothing when it shows.
        #[serde(default)]
        why: Option<WhyUnseen>,
    },
    /// The camera that the view looks through came to rest at another place than the scene has for it. Write it into the
    /// scene with [`ThingMove::To`](super::ThingMove::To). The view can have left the camera or the scene since then.
    CameraMoved {
        /// The file of the scene.
        scene: PathInProject,
        /// The camera, and what is different.
        camera: ThingAt,
        /// What it is in that has no `Transform`.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        without_transform: Vec<ThingNumber>,
    },
    /// What comes from the scenes in a scene is there now, or is different. The scene itself is the same, so ask again
    /// for the values of its things.
    OtherScenesRead {
        /// The file of the scene.
        scene: PathInProject,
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

/// What stands in the place of the trusted folder.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum FolderFound {
    /// Nothing. Its disk is possibly away.
    Nothing,
    /// Another folder, or one that the system does not tell about.
    Another,
    /// Something that this version does not know. Take it for another folder.
    #[serde(other)]
    Unknown,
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
