// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What an editor does to a scene. Every edit is one of these, whoever makes it.

mod pictures;
mod run;

use std::collections::BTreeSet;

use wrensmith_place::Foreign;

use crate::document::{Document, ThingId};
use crate::edit::FieldPath;

/// Edits that count as one step of undo.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Command {
    /// What the list of undo calls it.
    pub name: CommandName,
    /// Who makes it.
    pub author: Author,
    /// The edits, in order. When one of them fails, none of them counts.
    pub edits: Vec<Edit>,
    /// Commands with the same gesture are one step, as while something is dragged.
    pub gesture: Option<Gesture>,
}

impl Command {
    /// Returns the files of the other scenes that it brings, such as `:"tree.bsn"`, as they are written.
    #[must_use]
    pub fn other_scenes(&self) -> BTreeSet<String> {
        let texts = self.edits.iter().filter_map(Edit::brings);
        let documents = texts.filter_map(|text| Document::read(text).ok());
        documents.flat_map(|it| it.other_scenes()).collect()
    }

    /// Makes a command from its edits, and finds its name from them.
    #[must_use]
    pub fn new(author: Author, edits: Vec<Edit>) -> Self {
        let mut names = edits.iter().map(Edit::name);
        let first = names.next().unwrap_or(CommandName::Several);
        let name = if names.all(|name| name == first) {
            first
        } else {
            CommandName::Several
        };
        Self {
            name,
            author,
            edits,
            gesture: None,
        }
    }

    /// Gives it another name, such as [`CommandName::Cut`].
    #[must_use]
    pub const fn named(mut self, name: CommandName) -> Self {
        self.name = name;
        self
    }

    /// Makes it a part of a gesture.
    #[must_use]
    pub const fn during(mut self, gesture: Gesture) -> Self {
        self.gesture = Some(gesture);
        self
    }
}

/// Who changes a scene.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Author {
    /// The person at the computer.
    Person,
    /// An AI tool that works on a task.
    Agent {
        /// The name of the tool.
        tool: Foreign<String>,
        /// The task that it works on.
        task: Foreign<String>,
    },
    /// Another program that changed the file.
    AnotherProgram,
}

/// The number of a gesture, such as one drag with the mouse. The caller counts them.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Gesture(pub u64);

/// What a step is called. A screen has a text for each one.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
#[non_exhaustive]
pub enum CommandName {
    /// New things came.
    Add,
    /// Things were removed.
    Remove,
    /// Things were removed and copied to paste them somewhere.
    Cut,
    /// Things came from the clipboard.
    Paste,
    /// Things got a copy beside them.
    Duplicate,
    /// A thing got another name.
    Rename,
    /// Things moved to another place in the tree.
    Move,
    /// Things went into a new group.
    Group,
    /// The things of a group came out of it, and the group went.
    Ungroup,
    /// A value changed.
    SetValue,
    /// A value was left out, so that the default counts.
    ResetValue,
    /// A row of a list came, went or moved.
    ChangeList,
    /// A component, a template or another scene came.
    AddPart,
    /// A component, a template or another scene was removed.
    RemovePart,
    /// A component, a template or another scene took the place of another one.
    ReplacePart,
    /// Several different edits.
    Several,
    /// The file changed outside the app and was read again.
    ReadAgain,
    /// The file changed outside the app, and its changes came beside those of the scene.
    KeepBoth,
}

impl CommandName {
    const ALL: [Self; 18] = [
        Self::Add,
        Self::Remove,
        Self::Cut,
        Self::Paste,
        Self::Duplicate,
        Self::Rename,
        Self::Move,
        Self::Group,
        Self::Ungroup,
        Self::SetValue,
        Self::ResetValue,
        Self::ChangeList,
        Self::AddPart,
        Self::RemovePart,
        Self::ReplacePart,
        Self::Several,
        Self::ReadAgain,
        Self::KeepBoth,
    ];

    /// Returns its permanent id, for texts in each language and for files.
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::Add => "add",
            Self::Remove => "remove",
            Self::Cut => "cut",
            Self::Paste => "paste",
            Self::Duplicate => "duplicate",
            Self::Rename => "rename",
            Self::Move => "move",
            Self::Group => "group",
            Self::Ungroup => "ungroup",
            Self::SetValue => "set-value",
            Self::ResetValue => "reset-value",
            Self::ChangeList => "change-list",
            Self::AddPart => "add-part",
            Self::RemovePart => "remove-part",
            Self::ReplacePart => "replace-part",
            Self::Several => "several",
            Self::ReadAgain => "read-again",
            Self::KeepBoth => "keep-both",
        }
    }

    /// Finds a name by its id.
    #[must_use]
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|name| name.id() == id)
    }
}

/// One edit of a scene.
///
/// The texts are scenes, parts and values as they stand in a file, because only the engine knows
/// the types of a game. A text that is wrong gives a [`Mistake`](crate::Mistake), and nothing
/// changes.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum Edit {
    /// Adds new things. The names that are taken count on, such as `Door2`.
    Add {
        /// Where they come.
        place: Place,
        /// One thing, or several with `--` between them.
        things: String,
    },
    /// Puts copied things into the scene, like [`Edit::Add`].
    Paste {
        /// Where they come.
        place: Place,
        /// What [`Document::copy`](crate::Document::copy) returned.
        things: String,
    },
    /// Removes things, with everything in them.
    Remove {
        /// The things.
        things: Vec<ThingId>,
    },
    /// Makes a copy right behind each thing. A copy has a name of its own, and what points to a
    /// thing in the original points to its copy.
    Duplicate {
        /// The things.
        things: Vec<ThingId>,
    },
    /// Gives a thing another name. What points to it follows.
    Rename {
        /// The thing.
        thing: ThingId,
        /// The name, or nothing for a thing without one.
        name: Option<String>,
    },
    /// Moves things to another place, with everything in them. They keep the order of the file.
    Move {
        /// The things.
        things: Vec<ThingId>,
        /// Where they go.
        place: Place,
    },
    /// Puts things into a new one that comes in the place of the first of them. They keep the order of the file.
    Gather {
        /// The things.
        things: Vec<ThingId>,
        /// The new thing, as in [`Edit::Add`].
        into: String,
        /// The type of the relationship, such as `Children`.
        relationship: String,
    },
    /// Sets a value in a component or a template of each thing.
    SetValue {
        /// The things.
        things: Vec<ThingId>,
        /// The key of the part, such as `bevy_transform::components::transform::Transform`. The type of a part
        /// that is a choice counts for each of its choices.
        part: String,
        /// The way to the value.
        field: FieldPath,
        /// The value, such as `Vec3 { x: 1.0 }`.
        value: String,
    },
    /// Lets a value of each thing point to another thing. That one gets a name that a value can use when it has none,
    /// and keeps the name that people see.
    PointTo {
        /// The things.
        things: Vec<ThingId>,
        /// The key of the part.
        part: String,
        /// The way to the value.
        field: FieldPath,
        /// The other thing. It can be one of them.
        to: ThingId,
        /// Whether the value can be missing, so the file has `Some` around it.
        is_optional: bool,
    },
    /// Leaves a value out, so that the type or the scene below gives it.
    ResetValue {
        /// The things.
        things: Vec<ThingId>,
        /// The key of the part.
        part: String,
        /// The way to the value.
        field: FieldPath,
    },
    /// Adds, moves or removes a row in a list of each thing. The other rows keep their text. A list that the file leaves
    /// out is written first, with the rows that it has now.
    ChangeList {
        /// The things.
        things: Vec<ThingId>,
        /// The key of the part.
        part: String,
        /// The way to the list.
        field: FieldPath,
        /// What happens to its rows.
        change: RowChange,
    },
    /// Adds a component, a template or another scene to each thing.
    AddPart {
        /// The things.
        things: Vec<ThingId>,
        /// The part, such as `village::House { size: 3 }`.
        part: String,
    },
    /// Adds a part to what is around the things of the other edits, because those need it. The step is not about it, so
    /// nobody selects it then.
    AddPartAround {
        /// What is around them.
        things: Vec<ThingId>,
        /// The part, as in [`Edit::AddPart`].
        part: String,
    },
    /// Removes a component, a template, another scene or a whole list of things.
    RemovePart {
        /// The things.
        things: Vec<ThingId>,
        /// The key of the part.
        part: String,
    },
    /// Puts a part in the place of another one, such as another choice of an enum.
    ReplacePart {
        /// The things.
        things: Vec<ThingId>,
        /// The key of the old part.
        part: String,
        /// The new part.
        new: String,
    },
}

impl Edit {
    /// Returns the text that it brings into the scene, when things or parts are in it.
    const fn brings(&self) -> Option<&String> {
        match self {
            Self::Add { things, .. } | Self::Paste { things, .. } => Some(things),
            Self::AddPart { part, .. } | Self::AddPartAround { part, .. } => Some(part),
            Self::ReplacePart { new, .. } => Some(new),
            _ => None,
        }
    }

    /// Returns what the edit is called.
    #[must_use]
    pub const fn name(&self) -> CommandName {
        match self {
            Self::Add { .. } => CommandName::Add,
            Self::Paste { .. } => CommandName::Paste,
            Self::Remove { .. } => CommandName::Remove,
            Self::Duplicate { .. } => CommandName::Duplicate,
            Self::Rename { .. } => CommandName::Rename,
            Self::Move { .. } => CommandName::Move,
            Self::Gather { .. } => CommandName::Group,
            Self::SetValue { .. } | Self::PointTo { .. } => CommandName::SetValue,
            Self::ResetValue { .. } => CommandName::ResetValue,
            Self::ChangeList { .. } => CommandName::ChangeList,
            Self::AddPart { .. } | Self::AddPartAround { .. } => CommandName::AddPart,
            Self::RemovePart { .. } => CommandName::RemovePart,
            Self::ReplacePart { .. } => CommandName::ReplacePart,
        }
    }

    /// Returns the part and the value that it is about, such as `Transform.translation.x`.
    pub(crate) fn detail(&self) -> Option<String> {
        match self {
            Self::SetValue { part, field, .. }
            | Self::PointTo { part, field, .. }
            | Self::ResetValue { part, field, .. }
            | Self::ChangeList { part, field, .. } => Some(format!("{part}.{field}")),
            Self::RemovePart { part, .. } | Self::ReplacePart { part, .. } => Some(part.clone()),
            Self::AddPart { part, .. } => crate::document::key_of(part),
            Self::Rename { name, .. } => name.clone(),
            _ => None,
        }
    }
}

/// What happens to the rows of a list of values. They count from 0.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RowChange {
    /// Adds a row.
    Add {
        /// Its number in the new list. The number of the rows makes it the last one.
        at: usize,
        /// The value, such as `glam::Vec3 { x: 1.0 }`.
        value: String,
    },
    /// Moves a row.
    Move {
        /// Its number now.
        from: usize,
        /// Its number in the new list.
        to: usize,
        /// Its value, as the scene has it. When another one stands there by now, nothing moves.
        row: String,
    },
    /// Removes a row.
    Remove {
        /// Its number.
        at: usize,
        /// Its value, as the scene has it. When another one stands there by now, nothing goes.
        row: String,
    },
}

/// A place for things in the tree of a scene.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Place {
    /// Before a thing, in the same list.
    Before(ThingId),
    /// Behind a thing, in the same list.
    After(ThingId),
    /// The first of a list.
    FirstIn(Holder),
    /// The last of a list.
    LastIn(Holder),
}

/// What can hold things.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Holder {
    /// The scene itself.
    Top,
    /// A thing, by one of its relationships. The list is made when it is not there.
    Thing {
        /// The thing.
        thing: ThingId,
        /// The type of the relationship, such as `Children`.
        relationship: String,
    },
}
