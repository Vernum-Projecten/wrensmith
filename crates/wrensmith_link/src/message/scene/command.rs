// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use serde::{Deserialize, Serialize};

use super::SceneText;
use crate::message::Reason;
use crate::message::{PathInProject, Text};

/// The identity of a thing in an open scene.
///
/// It stays the same when the thing changes, moves, or goes and comes back with undo. After a crash
/// of the engine it is the same too. The file does not hold it, so do not keep it for long.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[expect(clippy::exhaustive_structs, reason = "it is only a number")]
pub struct ThingNumber(pub u64);

/// The identity of a step in the list of undo of a scene.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[expect(clippy::exhaustive_structs, reason = "it is only a number")]
pub struct StepNumber(pub u64);

/// Changes a scene that is open, as one step of undo. It counts whole or not at all.
///
/// [`Refusal::EditRefused`](crate::message::Refusal::EditRefused) says why it did not work.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct EditScene {
    /// The file of the scene.
    pub scene: PathInProject,
    /// What happens to it.
    pub command: SceneCommand,
}

/// Takes the last step of a scene back. Nothing happens when there is none.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Undo {
    /// The file of the scene.
    pub scene: PathInProject,
}

/// Does the step of a scene again that was taken back last. Nothing happens when there is none.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Redo {
    /// The file of the scene.
    pub scene: PathInProject,
}

/// Goes to the moment right after a step of a scene. Nothing happens when the step is not in the
/// list.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct GoToStep {
    /// The file of the scene.
    pub scene: PathInProject,
    /// The step, or nothing for the moment before the first one of the list.
    pub step: Option<StepNumber>,
}

/// What a change of a scene did. What the view and the panels have to look at again comes with
/// [`Event::SceneChanged`](crate::message::Event::SceneChanged).
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[non_exhaustive]
pub struct SceneEdited {
    /// The step in the list of undo, or nothing when all of it was so already.
    pub step: Option<StepNumber>,
    /// The things that it is about and that are still there: what it added, and at most 1,000 others. What is inside
    /// something that it added is not named.
    pub things: Vec<ThingNumber>,
    /// Whether it is about more things than it names.
    pub has_others: bool,
    /// What came out in another way than somebody expects.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<Reason>,
}

/// Edits that count as one step of undo.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct SceneCommand {
    /// What the list of undo calls it, such as `cut`. Without one, the edits give the name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<Text>,
    /// Who makes it.
    pub author: SceneAuthor,
    /// The edits, in order.
    pub edits: Vec<SceneEdit>,
    /// Commands with the same number are one step, as while something is dragged. The app counts
    /// them from 1. The upper half of the numbers is for what the mouse drags in the view.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gesture: Option<u64>,
}

/// Who changes a scene.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum SceneAuthor {
    /// The person at the computer.
    Person,
    /// An AI tool that works on a task.
    Agent {
        /// The name of the tool.
        tool: Text,
        /// The task that it works on.
        task: Text,
    },
    /// Another program that changed the file. A command cannot come from here.
    AnotherProgram,
}

/// One edit of a scene. The texts are written as in a scene file, with the whole name of each type.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum SceneEdit {
    /// Adds new things. Names that are taken count on, such as `Door2`.
    Add {
        /// Where they come.
        place: ThingPlace,
        /// One thing, or several with `--` between them.
        things: SceneText,
    },
    /// Puts copied things into the scene, like `Add`.
    Paste {
        /// Where they come.
        place: ThingPlace,
        /// What [`CopyThings`](super::CopyThings) returned.
        things: SceneText,
    },
    /// Removes things, with everything in them.
    Remove {
        /// The things.
        things: Vec<ThingNumber>,
    },
    /// Makes a copy right behind each thing.
    Duplicate {
        /// The things.
        things: Vec<ThingNumber>,
    },
    /// Gives a thing another name. What points to it follows.
    Rename {
        /// The thing.
        thing: ThingNumber,
        /// The name, or nothing for a thing without one.
        name: Option<SceneText>,
    },
    /// Moves things to another place, with everything in them.
    Move {
        /// The things.
        things: Vec<ThingNumber>,
        /// Where they go.
        place: ThingPlace,
    },
    /// Sets a value in a component or a template of each thing. The engine writes the values around
    /// it when the file leaves them out. A component that only another scene or another part brings along is added
    /// to the thing.
    SetValue {
        /// The things.
        things: Vec<ThingNumber>,
        /// The key of the part, such as `bevy_transform::components::transform::Transform`. The type of a part
        /// that is a choice counts for each of its choices.
        part: SceneText,
        /// The way to the value, such as `translation.x`, `0.size` or `@floors`.
        field: SceneText,
        /// The value, such as `glam::Vec3 { x: 1.0 }`.
        value: SceneText,
    },
    /// Lets a value of each thing point to another thing of the scene. That one gets a name that a value can use when it
    /// has none, and keeps the name that people see.
    PointTo {
        /// The things.
        things: Vec<ThingNumber>,
        /// The key of the part.
        part: SceneText,
        /// The way to the value.
        field: SceneText,
        /// The other thing. It can be one of them.
        to: ThingNumber,
        /// Whether the value can be missing, as one of the type `Option<Entity>`.
        is_optional: bool,
    },
    /// Leaves a value out, so that the type gives it.
    ResetValue {
        /// The things.
        things: Vec<ThingNumber>,
        /// The key of the part.
        part: SceneText,
        /// The way to the value.
        field: SceneText,
    },
    /// Adds, moves or removes a row in a list of values of each thing. The other rows keep their text.
    ChangeList {
        /// The things.
        things: Vec<ThingNumber>,
        /// The key of the part.
        part: SceneText,
        /// The way to the list.
        field: SceneText,
        /// What happens to its rows.
        change: ListChange,
    },
    /// Adds a component, a template or another scene to each thing.
    AddPart {
        /// The things.
        things: Vec<ThingNumber>,
        /// The part, such as `village::House { size: 3 }`.
        part: SceneText,
    },
    /// Removes a component, a template, another scene or a whole list of things.
    RemovePart {
        /// The things.
        things: Vec<ThingNumber>,
        /// The key of the part.
        part: SceneText,
    },
    /// Puts a part in the place of another one, such as another choice of an enum.
    ReplacePart {
        /// The things.
        things: Vec<ThingNumber>,
        /// The key of the old part.
        part: SceneText,
        /// The new part.
        new: SceneText,
    },
}

/// What happens to the rows of a list of values. They count from 0.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ListChange {
    /// Adds a row.
    Add {
        /// Its number in the new list. The number of the rows makes it the last one.
        at: u32,
        /// The value, such as `glam::Vec3 { x: 1.0 }`.
        value: SceneText,
    },
    /// Moves a row.
    Move {
        /// Its number now.
        from: u32,
        /// Its number in the new list.
        to: u32,
        /// Its value, as the scene has it. When another one stands there by now, nothing moves.
        row: SceneText,
    },
    /// Removes a row.
    Remove {
        /// Its number.
        at: u32,
        /// Its value, as the scene has it. When another one stands there by now, nothing goes.
        row: SceneText,
    },
}

/// A place for things in the tree of a scene.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ThingPlace {
    /// Before a thing, in the same list.
    Before(ThingNumber),
    /// Behind a thing, in the same list.
    After(ThingNumber),
    /// The first of a list.
    FirstIn(ThingHolder),
    /// The last of a list.
    LastIn(ThingHolder),
}

/// Puts things in another place of the tree, as one step of undo. They stay where they are in the world, so going into
/// another thing needs the 3D view.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct PlaceThings {
    /// The file of the scene.
    pub scene: PathInProject,
    /// The things. One that is in another one of them goes along with that one.
    pub things: Vec<ThingNumber>,
    /// Where they go.
    pub place: ThingPlace,
    /// Who does it.
    pub author: SceneAuthor,
}

/// Puts things into a new group, as one step of undo. It comes in the place of the first one, and its own place is the
/// middle of them. They stay where they are in the world, so this needs the 3D view.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct GroupThings {
    /// The file of the scene.
    pub scene: PathInProject,
    /// The things. One that is in another one of them goes along with that one.
    pub things: Vec<ThingNumber>,
    /// Who does it.
    pub author: SceneAuthor,
}

/// Takes the things out of a group and removes it, as one step of undo. They stay where they are in the world, so this
/// needs the 3D view.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct UngroupThings {
    /// The file of the scene.
    pub scene: PathInProject,
    /// The group. It has nothing of its own but a name, a place and the things in it.
    pub group: ThingNumber,
    /// Who does it.
    pub author: SceneAuthor,
}

/// What can hold things.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ThingHolder {
    /// The scene itself.
    Top,
    /// A thing, by one of its relationships.
    Thing {
        /// The thing.
        thing: ThingNumber,
        /// The type of the relationship, such as `bevy_ecs::hierarchy::Children`.
        relationship: SceneText,
    },
}
