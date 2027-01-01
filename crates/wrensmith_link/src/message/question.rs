// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fmt;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use super::scene::{
    AnswerFileChange, ChangeShown, CompleteValues, CompletedValues, CopiedThings, CopyThings,
    Dragged, EditScene, EndDrag, FindPlaces, FollowDrag, ForgetScene, ForgetWork, FoundPlaces,
    GoToStep, KeepWork, ListSteps, ListThings, LookAtScene, ReadThing, Redo, SaveScene,
    SceneEdited, SceneState, ShowScene, Steps, ThingContent, Things, Undo,
};
use super::values::{DescribeTypes, DescribedTypes, ReadValues, ThingValues};
use super::viewing::{
    ChangeView, MoveCamera, MoveThings, ReadSelection, ReadView, Select, Selection, ViewState,
};
use super::{PathInProject, ProjectFolder, Refusal};
use crate::engine::{Reply, ReplySlip};

mod sealed {
    pub trait Sealed {}
}

/// Something that the app asks, and that the engine answers once.
pub trait Question: sealed::Sealed + Clone + fmt::Debug + Send + 'static {
    /// The name on the wire, which never changes.
    const NAME: &'static str;

    /// What the engine gives when it worked.
    type Answer: Serialize + DeserializeOwned + fmt::Debug + Send + 'static;

    #[doc(hidden)]
    fn into_any(self) -> AnyQuestion;
}

/// Lists every question with its answer and its name on the wire.
macro_rules! questions {
    ($($question:ident => $answer:ty, $name:literal;)*) => {
        /// The names of all questions that this version knows.
        pub const QUESTIONS: &[&str] = &[$($name),*];

        /// Any question, as it goes to the engine.
        #[doc(hidden)]
        #[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
        #[allow(clippy::exhaustive_enums, unreachable_pub, reason = "hidden, only for `Question`")]
        pub enum AnyQuestion {
            $(#[serde(rename = $name)] $question($question),)*
        }

        /// A question that waits for its answer.
        #[derive(Debug)]
        #[non_exhaustive]
        pub enum Asked {
            $(
                #[doc = concat!("The app asks for [`", stringify!($question), "`].")]
                $question($question, Reply<$question>),
            )*
        }

        impl Asked {
            /// Says why there is no answer, whatever the question is.
            pub fn refuse(self, refusal: Refusal) {
                match self {
                    $(Self::$question(_, reply) => reply.refuse(refusal),)*
                }
            }
        }

        pub(crate) fn reply_to(question: AnyQuestion, slip: ReplySlip) -> Asked {
            match question {
                $(AnyQuestion::$question(question) => {
                    Asked::$question(question, Reply::new(slip))
                })*
            }
        }

        $(
            impl sealed::Sealed for $question {}

            impl Question for $question {
                const NAME: &'static str = $name;
                type Answer = $answer;

                fn into_any(self) -> AnyQuestion {
                    AnyQuestion::$question(self)
                }
            }
        )*
    };
}

questions! {
    OpenProject => Done, "open_project";
    CloseProject => Done, "close_project";
    LoadScene => Loaded, "load_scene";
    CloseScene => Done, "close_scene";
    End => Done, "end";
    EditScene => SceneEdited, "edit_scene";
    Undo => SceneEdited, "undo";
    Redo => SceneEdited, "redo";
    GoToStep => SceneEdited, "go_to_step";
    LookAtScene => SceneState, "look_at_scene";
    SaveScene => SceneState, "save_scene";
    AnswerFileChange => SceneEdited, "answer_file_change";
    ListThings => Things, "list_things";
    ReadThing => ThingContent, "read_thing";
    CopyThings => CopiedThings, "copy_things";
    ListSteps => Steps, "list_steps";
    KeepWork => Done, "keep_work";
    ForgetWork => Done, "forget_work";
    ShowScene => Loaded, "show_scene";
    ChangeShown => Done, "change_shown";
    ForgetScene => Done, "forget_scene";
    CompleteValues => CompletedValues, "complete_values";
    DescribeTypes => DescribedTypes, "describe_types";
    ReadValues => ThingValues, "read_values";
    FollowDrag => Dragged, "follow_drag";
    EndDrag => Done, "end_drag";
    FindPlaces => FoundPlaces, "find_places";
    MoveCamera => ViewState, "move_camera";
    ReadView => ViewState, "read_view";
    ChangeView => ViewState, "change_view";
    Select => Selection, "select";
    ReadSelection => Selection, "read_selection";
    MoveThings => SceneEdited, "move_things";
}

/// It worked, and there is nothing more to say.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[non_exhaustive]
pub struct Done {}

impl Done {
    /// Says that it worked.
    #[must_use]
    pub const fn new() -> Self {
        Self {}
    }
}

/// The scene is in the view.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[non_exhaustive]
pub struct Loaded {
    /// Nothing stands in the scene, so its picture shows nothing.
    #[serde(default)]
    pub is_empty: bool,
}

impl Loaded {
    /// Says that the scene is in the view, and whether something stands in it.
    #[must_use]
    pub const fn new(is_empty: bool) -> Self {
        Self { is_empty }
    }
}

/// Opens a project. The one that is open closes first with its scenes, also when the new one
/// cannot be opened.
///
/// Saves on their way end first. When a scene has unsaved edits then, nothing closes and
/// [`Refusal::HasUnsavedEdits`](super::Refusal::HasUnsavedEdits) is the answer.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct OpenProject {
    /// Its folder, with the mark of the one that the person trusted.
    pub folder: ProjectFolder,
    /// What happens to unsaved edits.
    #[serde(default)]
    pub unsaved: UnsavedEdits,
}

/// Closes the project and its scenes. It works too when none is open.
///
/// Saves on their way end first. When a scene has unsaved edits then, nothing closes and
/// [`Refusal::HasUnsavedEdits`](super::Refusal::HasUnsavedEdits) is the answer.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct CloseProject {
    /// What happens to unsaved edits.
    #[serde(default)]
    pub unsaved: UnsavedEdits,
}

/// Opens a scene and shows it in the view. A scene that is open already is shown again.
///
/// Each file is open once. For another name of an open one, such as a link,
/// [`Refusal::OpenAs`](super::Refusal::OpenAs) is the answer.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct LoadScene {
    /// The file of the scene.
    pub scene: PathInProject,
}

/// Closes a scene. When it is the one in the view, the view is empty afterwards.
///
/// Saves on their way end first. When a scene has unsaved edits then, nothing closes and
/// [`Refusal::HasUnsavedEdits`](super::Refusal::HasUnsavedEdits) is the answer.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct CloseScene {
    /// The file of the scene.
    pub scene: PathInProject,
    /// What happens to unsaved edits.
    #[serde(default)]
    pub unsaved: UnsavedEdits,
}

/// What happens to the unsaved edits of a scene that closes.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum UnsavedEdits {
    /// The scene stays open while it has some, so nothing is lost before a person decides.
    #[default]
    Keep,
    /// They are thrown away, because the person wants that.
    ThrowAway,
}

/// Ends the engine in good order. It answers, says goodbye and ends its process.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct End {}
