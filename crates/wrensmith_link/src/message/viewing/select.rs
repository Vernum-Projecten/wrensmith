// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use serde::{Deserialize, Serialize};

use crate::message::{PathInProject, Point, ThingNumber};

/// Changes what is selected in a scene. A selection is no edit, so it has no step of undo.
///
/// Nothing selected: [`SelectWhat::Things`] without a thing and [`SelectHow::Only`]. The other way
/// round: [`SelectWhat::All`] and [`SelectHow::Switch`].
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Select {
    /// The file of the scene.
    pub scene: PathInProject,
    /// What it is about.
    pub what: SelectWhat,
    /// What happens to it.
    pub how: SelectHow,
}

/// Some things in a scene.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum SelectWhat {
    /// These things.
    Things(Vec<ThingNumber>),
    /// Every thing of the scene.
    All,
    /// The nearest thing at a place in the view, as with a click. The same place once more finds
    /// what is behind the selected one. The scene has to be the one in the view.
    At(Point),
    /// The things with their middle between two corners in the view, also when something stands in
    /// front of them. The scene has to be the one in the view.
    Between(Point, Point),
}

/// What happens to things that are pointed out.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum SelectHow {
    /// They are selected, and nothing else is.
    #[default]
    Only,
    /// They are selected too.
    Add,
    /// They are not selected any more.
    Remove,
    /// Those that are selected are not any more, and the others are.
    Switch,
    /// The same as [`Self::Only`], and nothing when one of them is selected already, as with a click that opens a menu.
    /// At a place in the view that is everything there, also behind something.
    OnlyIfNew,
}

/// Asks what is selected in a scene.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ReadSelection {
    /// The file of the scene.
    pub scene: PathInProject,
}

/// What is selected in a scene.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[non_exhaustive]
pub struct Selection {
    /// The things, in the order in which they were selected. The last one gives the handles its
    /// own axes.
    pub things: Vec<ThingNumber>,
}

impl Selection {
    /// Says that these things are selected.
    #[must_use]
    pub const fn new(things: Vec<ThingNumber>) -> Self {
        Self { things }
    }
}

/// Asks for the thing that the person clicks next in the view. The click selects nothing.
///
/// It waits until then, and a click beside everything ends nothing. Meanwhile the camera moves as always, and the
/// handles are away. Hidden and locked things are never the answer, as with every click.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct PickThing {
    /// The file of the scene, which has to be in the view.
    pub scene: PathInProject,
}

/// What came of [`PickThing`].
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Picked {
    /// The thing of this scene that was clicked, or that holds what was clicked.
    Thing(ThingNumber),
    /// The person pressed Escape, another scene came into the view, or another question took its place.
    Ended {},
}

/// Ends [`PickThing`], for a field that closes.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct EndPick {}

/// Hides and locks things in the view while a person works, with everything inside them. What was hidden or locked in
/// this scene before and is not named here is neither any more.
///
/// The scene and its list of undo have nothing of it, and the game shows everything.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct HideAndLock {
    /// The file of the scene. It can open later.
    pub scene: PathInProject,
    /// The things that the view does not show, and that the mouse does not find.
    pub hidden: Vec<ThingNumber>,
    /// The things that the view shows and the mouse does not find. They have no handles.
    pub locked: Vec<ThingNumber>,
}
