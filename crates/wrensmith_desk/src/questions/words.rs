// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! From the words of the app and an agent to those of `wrensmith_scene`, and back.
//!
//! An agent can be of another version, and the scene is not. So each has its own.

use std::collections::HashSet;

use wrensmith_bsn::MistakeKind;
use wrensmith_link::Trouble;
use wrensmith_link::message::{
    ListChange, PartInfo, Reason, ReasonCode, Refusal, RelatedInfo, SceneAuthor, SceneCommand,
    SceneEdit, SceneText, StepInfo, StepNumber, Text, ThingContent, ThingHolder, ThingInfo,
    ThingNumber, ThingPlace,
};
use wrensmith_project::Foreign;
use wrensmith_scene::{
    Author, Command, CommandError, CommandName, Edit, EditError, FieldPath, Gesture, Holder, Place,
    RowChange, StepView, ThingId, ThingView,
};

use crate::read::explain_mistake;

/// A part of a command that this version does not know, or that says nothing.
type Refused = (usize, Trouble);

pub(super) fn thing(number: ThingNumber) -> ThingId {
    ThingId::from_number(number.0)
}

/// Returns each thing once, because a command does its work for each that it gets.
pub(super) fn things(numbers: &[ThingNumber]) -> Vec<ThingId> {
    let mut seen = HashSet::new();
    let numbers = numbers.iter().filter(|number| seen.insert(**number));
    numbers.copied().map(thing).collect()
}

pub(super) const fn number(thing: ThingId) -> ThingNumber {
    ThingNumber(thing.number())
}

pub(super) fn count(length: usize) -> u32 {
    u32::try_from(length).unwrap_or(u32::MAX)
}

pub(super) fn command(asked: SceneCommand) -> Result<Command, Refusal> {
    let unknown = |edit| {
        let text = "This version does not know this kind of edit.";
        refuse((edit, Trouble::new(ReasonCode::NothingNamed, text)))
    };
    let author = author(&asked.author).ok_or_else(|| unknown(0))?;
    let mut edits = Vec::with_capacity(asked.edits.len());
    for (at, wanted) in asked.edits.into_iter().enumerate() {
        let made = edit(wanted).map_err(|trouble| refuse((at, trouble)))?;
        edits.push(made.ok_or_else(|| unknown(at))?);
    }
    let mut command = Command::new(author, edits);
    let name = asked.name.as_ref().map(Text::as_str);
    if let Some(name) = name.and_then(CommandName::from_id) {
        command = command.named(name);
    }
    if let Some(gesture) = asked.gesture {
        command = command.during(Gesture(gesture));
    }
    Ok(command)
}

/// Returns nothing for an edit of a newer app.
fn edit(wanted: SceneEdit) -> Result<Option<Edit>, Trouble> {
    Ok(Some(match wanted {
        SceneEdit::Add { place: at, things } => {
            let Some(place) = place(at) else {
                return Ok(None);
            };
            let things = things.into_string();
            Edit::Add { place, things }
        }
        SceneEdit::Paste { place: at, things } => {
            let Some(place) = place(at) else {
                return Ok(None);
            };
            let things = things.into_string();
            Edit::Paste { place, things }
        }
        SceneEdit::Remove { things: all } => Edit::Remove {
            things: things(&all),
        },
        SceneEdit::Duplicate { things: all } => Edit::Duplicate {
            things: things(&all),
        },
        SceneEdit::Rename { thing: one, name } => Edit::Rename {
            thing: thing(one),
            name: name.map(SceneText::into_string),
        },
        SceneEdit::Move {
            things: all,
            place: at,
        } => {
            let Some(place) = place(at) else {
                return Ok(None);
            };
            let things = things(&all);
            Edit::Move { things, place }
        }
        SceneEdit::SetValue {
            things: all,
            part,
            field,
            value,
        } => Edit::SetValue {
            things: things(&all),
            part: part.into_string(),
            field: way(&field)?,
            value: value.into_string(),
        },
        SceneEdit::PointTo {
            things: all,
            part,
            field,
            to,
            is_optional,
        } => Edit::PointTo {
            things: things(&all),
            part: part.into_string(),
            field: way(&field)?,
            to: thing(to),
            is_optional,
        },
        SceneEdit::ResetValue {
            things: all,
            part,
            field,
        } => Edit::ResetValue {
            things: things(&all),
            part: part.into_string(),
            field: way(&field)?,
        },
        SceneEdit::ChangeList {
            things: all,
            part,
            field,
            change,
        } => {
            let Some(change) = rows(change) else {
                return Ok(None);
            };
            Edit::ChangeList {
                things: things(&all),
                part: part.into_string(),
                field: way(&field)?,
                change,
            }
        }
        other => return Ok(edit_of_parts(other)),
    }))
}

/// Returns an edit of whole parts, or nothing for an edit of a newer app.
fn edit_of_parts(wanted: SceneEdit) -> Option<Edit> {
    Some(match wanted {
        SceneEdit::AddPart { things: all, part } => Edit::AddPart {
            things: things(&all),
            part: part.into_string(),
        },
        SceneEdit::RemovePart { things: all, part } => Edit::RemovePart {
            things: things(&all),
            part: part.into_string(),
        },
        SceneEdit::ReplacePart {
            things: all,
            part,
            new,
        } => Edit::ReplacePart {
            things: things(&all),
            part: part.into_string(),
            new: new.into_string(),
        },
        _ => return None,
    })
}

fn way(field: &SceneText) -> Result<FieldPath, Trouble> {
    field.as_str().parse().map_err(|_error| {
        let text = "The way to a value has names and numbers with points between them.";
        Trouble::new(ReasonCode::NoSuchValue, text).with("0")
    })
}

/// Returns nothing for a change of a newer app.
fn rows(wanted: ListChange) -> Option<RowChange> {
    // A number that does not fit is behind every list.
    let row = |at: u32| usize::try_from(at).unwrap_or(usize::MAX);
    Some(match wanted {
        ListChange::Add { at, value } => RowChange::Add {
            at: row(at),
            value: value.into_string(),
        },
        ListChange::Move {
            from,
            to,
            row: meant,
        } => RowChange::Move {
            from: row(from),
            to: row(to),
            row: meant.into_string(),
        },
        ListChange::Remove { at, row: meant } => RowChange::Remove {
            at: row(at),
            row: meant.into_string(),
        },
        _ => return None,
    })
}

pub(super) fn place(wanted: ThingPlace) -> Option<Place> {
    Some(match wanted {
        ThingPlace::Before(before) => Place::Before(thing(before)),
        ThingPlace::After(after) => Place::After(thing(after)),
        ThingPlace::FirstIn(of) => Place::FirstIn(holder(of)?),
        ThingPlace::LastIn(of) => Place::LastIn(holder(of)?),
        _ => return None,
    })
}

fn holder(wanted: ThingHolder) -> Option<Holder> {
    Some(match wanted {
        ThingHolder::Top => Holder::Top,
        ThingHolder::Thing {
            thing: owner,
            relationship,
        } => Holder::Thing {
            thing: thing(owner),
            relationship: relationship.into_string(),
        },
        _ => return None,
    })
}

fn refuse((edit, trouble): Refused) -> Refusal {
    Refusal::EditRefused {
        edit: count(edit),
        problem: Text::shortened(&trouble.text),
        line: None,
        reason: Some(trouble.into_reason()),
    }
}

/// Explains why a command was refused.
pub(crate) fn refused(error: &CommandError) -> Refusal {
    let refusal = refuse((error.edit, explain(&error.reason)));
    match (refusal, &error.reason) {
        (
            Refusal::EditRefused {
                edit,
                problem,
                reason,
                ..
            },
            EditError::Text(mistake),
        ) => Refusal::EditRefused {
            edit,
            problem,
            line: u32::try_from(mistake.line).ok(),
            reason,
        },
        (refusal, _) => refusal,
    }
}

fn explain(error: &EditError) -> Trouble {
    let of_thing = |code, thing: &ThingId| {
        Trouble::new(code, sentence(error)).with(&thing.number().to_string())
    };
    let plain = |code| Trouble::new(code, sentence(error));
    match error {
        EditError::NoThing(thing) => of_thing(ReasonCode::ThingGone, thing),
        EditError::NoPart(thing) => of_thing(ReasonCode::PartGone, thing),
        EditError::PartIsThere(thing) => of_thing(ReasonCode::PartIsThere, thing),
        EditError::NameIsTaken(thing) => of_thing(ReasonCode::NameIsTaken, thing),
        EditError::NameIsNeeded(thing) => of_thing(ReasonCode::NameIsNeeded, thing),
        EditError::Text(mistake) if mistake.kind == MistakeKind::TooManyValues => {
            explain_mistake(mistake)
        }
        EditError::Text(mistake) => {
            let text = format!("{} {}", sentence(error), explain_mistake(mistake).text);
            Trouble::new(ReasonCode::TextRefused, text).with(&mistake.sign)
        }
        EditError::NotAPart => plain(ReasonCode::NotAPart),
        EditError::NotARelationship => plain(ReasonCode::NotARelationship),
        EditError::NoValues => plain(ReasonCode::NoValues),
        EditError::ValueNotWritten(steps) => {
            plain(ReasonCode::ValuesAroundUnknown).with(&steps.to_string())
        }
        EditError::WrongStep(steps) => plain(ReasonCode::NoSuchValue).with(&steps.to_string()),
        EditError::NotAList => plain(ReasonCode::NoSuchValue).with("0"),
        EditError::NoRow(row) | EditError::OtherRow(row) => {
            plain(ReasonCode::RowChanged).with(&row.to_string())
        }
        EditError::NotTheLast => plain(ReasonCode::NotTheLast),
        EditError::IntoItself => plain(ReasonCode::IntoItself),
        EditError::Nothing => plain(ReasonCode::NothingNamed),
        EditError::TooDeep => {
            let most = wrensmith_bsn::Limits::default().depth;
            plain(ReasonCode::SceneTooDeep).with(&most.to_string())
        }
        EditError::SceneTooLarge => {
            let most = wrensmith_bsn::Limits::default().parts;
            plain(ReasonCode::SceneTooLarge).with(&most.to_string())
        }
        EditError::Broken(_) => plain(ReasonCode::UndoLost),
        // Another crate has a new reason that has no code yet.
        error => Trouble::because(Reason::new(ReasonCode::Unknown), sentence(error)),
    }
}

/// Makes a sentence of an error.
fn sentence(error: &EditError) -> String {
    let text = error.to_string();
    let mut letters = text.chars();
    let first = letters.next().map(|first| first.to_uppercase().to_string());
    format!("{}{}.", first.unwrap_or_default(), letters.as_str())
}

pub(super) fn info(view: &ThingView<'_>) -> ThingInfo {
    ThingInfo {
        thing: number(view.id()),
        name: view.name().map(|name| name.into_raw().into()),
        parts: view
            .parts()
            .map(|part| part.key().into_raw().into())
            .collect(),
        lists: view
            .lists()
            .map(|list| RelatedInfo {
                relationship: list.relationship().into_raw().into(),
                things: count(list.things().count()),
            })
            .collect(),
    }
}

pub(super) fn content(view: &ThingView<'_>, version: Option<u64>) -> ThingContent {
    let holder = match view.owner() {
        Some((owner, relationship)) => ThingHolder::Thing {
            thing: number(owner),
            relationship: relationship.into_raw().into(),
        },
        None => ThingHolder::Top,
    };
    let parts = view.parts().map(|part| PartInfo {
        key: part.key().into_raw().into(),
        text: part.text().into_raw().into(),
    });
    ThingContent {
        thing: info(view),
        holder,
        parts: parts.collect(),
        version,
    }
}

pub(super) fn step(view: &StepView) -> StepInfo {
    let short = |text: &Foreign<String>| Text::shortened(text.raw());
    StepInfo {
        step: StepNumber(view.id.number()),
        name: Text::shortened(view.name.id()),
        author: match &view.author {
            Author::Person => SceneAuthor::Person,
            Author::Agent { tool, task } => SceneAuthor::Agent {
                tool: short(tool),
                task: short(task),
            },
            Author::AnotherProgram => SceneAuthor::AnotherProgram,
        },
        things: count(view.count),
        subject: view.subject.as_ref().map(short),
        detail: view.detail.as_ref().map(short),
        is_done: view.is_done,
    }
}

pub(super) fn numbers(things: &[ThingId]) -> Vec<ThingNumber> {
    things.iter().copied().map(number).collect()
}

/// Returns who makes a command. A file that changes outside comes from the disk and not from here.
pub(super) fn author(author: &SceneAuthor) -> Option<Author> {
    match author {
        SceneAuthor::Person => Some(Author::Person),
        SceneAuthor::Agent { tool, task } => Some(Author::Agent {
            tool: Foreign::from(tool.as_str()),
            task: Foreign::from(task.as_str()),
        }),
        _ => None,
    }
}
