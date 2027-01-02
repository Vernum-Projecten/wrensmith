// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fmt;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use super::scene::{
    ChangeShown, CompleteValues, CompletedValues, Dragged, EndDrag, FindGround, FindPlaceAt,
    FindPlaces, FindPlacesIn, FollowDrag, ForgetScene, FoundGround, FoundPlaceAt, FoundPlaces,
    ShowScene,
};
use super::small::{DrawSmallPicture, SmallPicture};
use super::values::{DescribeTypes, DescribedTypes, ReadValues, ThingValues};
use super::viewing::{
    ChangeView, EndPick, HideAndLock, MoveCamera, PickThing, Picked, ReadSelection, ReadView,
    Select, Selection, ViewState,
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
    End => Done, "end";
    ShowScene => Loaded, "show_scene";
    ChangeShown => Done, "change_shown";
    ForgetScene => Done, "forget_scene";
    CompleteValues => CompletedValues, "complete_values";
    DescribeTypes => DescribedTypes, "describe_types";
    ReadValues => ThingValues, "read_values";
    FollowDrag => Dragged, "follow_drag";
    EndDrag => Done, "end_drag";
    FindPlaces => FoundPlaces, "find_places";
    FindPlacesIn => FoundPlaces, "find_places_in";
    FindGround => FoundGround, "find_ground";
    FindPlaceAt => FoundPlaceAt, "find_place_at";
    MoveCamera => ViewState, "move_camera";
    ReadView => ViewState, "read_view";
    ChangeView => ViewState, "change_view";
    Select => Selection, "select";
    ReadSelection => Selection, "read_selection";
    PickThing => Picked, "pick_thing";
    EndPick => Done, "end_pick";
    HideAndLock => Done, "hide_and_lock";
    DrawSmallPicture => SmallPicture, "draw_small_picture";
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
    pub is_empty: bool,
}

impl Loaded {
    /// Says that the scene is in the view, and whether something stands in it.
    #[must_use]
    pub const fn new(is_empty: bool) -> Self {
        Self { is_empty }
    }
}

/// Opens a project. The one that is open closes first with its scene, also when the new one
/// cannot be opened.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct OpenProject {
    /// Its folder, with the mark of the one that the person trusted.
    pub folder: ProjectFolder,
}

/// Closes the project and its scene. It works too when none is open.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct CloseProject {}

/// Opens a scene in the desk of the app and puts it in front, also when it is open already. No engine hears it.
///
/// Each file is open once. For another name of an open one, such as a link,
/// [`Refusal::OpenAs`] is the answer.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct LoadScene {
    /// The file of the scene.
    pub scene: PathInProject,
}

/// Ends the engine in good order. It answers, says goodbye and ends its process.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct End {}
