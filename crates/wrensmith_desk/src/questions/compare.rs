// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Comparing a scene with a file that another program changed, and keeping what both did.

use wrensmith_link::message::{
    ChangedBy, ChangedTopic, ChosenSide, CompareWithFile, ComparedMoment, ComparedScene,
    FoundChange, FoundClash, FoundDifference, KeepBoth, Refusal, SceneEdited, SceneFile, SceneText,
    StepNumber, ThingNumber, ToldApart, WhatChanged,
};
use wrensmith_project::Foreign;
use wrensmith_scene::file::{Fingerprint, Look};
use wrensmith_scene::{
    Choice, Choices, CommandError, Comparison, Difference, DifferenceKind, JoinError, Side, Topic,
};

use super::words;
use crate::open::Opened;
use crate::read::{explain_mistake, too_large};
use crate::room::Room;

/// Returns the text of the file, when it is a scene that can be compared.
fn text_of(now: Look) -> Result<String, Refusal> {
    match now {
        Look::Changed(text) => Ok(text),
        // Somebody chose, or the other program took its change back.
        Look::Same | Look::Gone => Err(Refusal::NothingAsked),
        Look::NoText { .. } => Err(Refusal::CompareAgain),
        Look::TooLarge(_) => Err(too_large().in_scene(None)),
    }
}

pub(crate) fn moment(opened: &Opened, text: &str) -> ComparedMoment {
    ComparedMoment {
        revision: opened.scene.revision(),
        file: Fingerprint::of(text.as_bytes()).to_string(),
    }
}

fn refuse(error: &JoinError) -> Refusal {
    match error {
        JoinError::NoScene(mistake) => {
            explain_mistake(mistake).in_scene(u32::try_from(mistake.line).ok())
        }
        JoinError::NotChosen(_) => Refusal::CompareAgain,
        JoinError::Refused(reason) => words::refused(&CommandError {
            edit: 0,
            reason: reason.clone(),
        }),
        _ => Refusal::NotUnderstood,
    }
}

impl Room {
    pub(super) fn compare(
        &self,
        question: &CompareWithFile,
        now: Look,
    ) -> Result<ComparedScene, Refusal> {
        let text = text_of(now)?;
        let opened = self.scenes.get(&question.scene);
        let opened = opened.ok_or(Refusal::SceneNotOpen)?;
        let found = opened.scene.compare(&text, &choices(&question.chosen)?);
        let found = found.map_err(|error| refuse(&error))?;
        Ok(say(found, moment(opened, &text)))
    }

    pub(super) fn keep_both(
        &mut self,
        question: &KeepBoth,
        now: Look,
    ) -> Result<SceneEdited, Refusal> {
        let text = text_of(now)?;
        let choices = choices(&question.chosen)?;
        let done = self.edit(&question.scene, |opened| {
            if moment(opened, &text) != question.moment {
                return Err(Refusal::CompareAgain);
            }
            let done = opened.scene.keep_both(&text, &choices);
            let done = done.map_err(|error| refuse(&error))?;
            opened.file = SceneFile::Known;
            let mut edited = SceneEdited::default();
            edited.step = done.step.map(|step| StepNumber(step.number()));
            Ok((edited, done))
        });
        done.unwrap_or(Err(Refusal::SceneNotOpen))
    }
}

fn choices(chosen: &[ChosenSide]) -> Result<Choices, Refusal> {
    let each = chosen.iter().map(|chosen| {
        let side = match chosen.side {
            ChangedBy::Yours => Side::Yours,
            ChangedBy::File => Side::File,
        };
        let topic = match &chosen.topic {
            ChangedTopic::Exists => Topic::Exists,
            ChangedTopic::Place => Topic::Place,
            ChangedTopic::Order => Topic::Order,
            ChangedTopic::Name => Topic::Name,
            ChangedTopic::Part { part } => Topic::Part(part.as_str().to_owned()),
            ChangedTopic::Value { part, field } => Topic::Value {
                part: part.as_str().to_owned(),
                field: field
                    .as_str()
                    .parse()
                    .map_err(|_error| Refusal::NotUnderstood)?,
            },
            _ => return Err(Refusal::NotUnderstood),
        };
        let seen = chosen.seen;
        Ok(((words::thing(chosen.thing), topic), Choice { side, seen }))
    });
    each.collect()
}

fn say(found: Comparison, moment: ComparedMoment) -> ComparedScene {
    let clashes = found.clashes.into_iter().map(|clash| FoundClash {
        thing: ThingNumber(clash.thing.number()),
        name: text(clash.name),
        apart: told_apart(clash.apart),
        topic: topic(clash.topic),
        was: text(clash.was),
        yours: text(clash.yours),
        file: text(clash.file),
        renamed_to: text(clash.renamed_to),
        not_found_with: clash.not_found_with.map(by),
        chosen: clash.chosen.map(by),
        seen: clash.seen,
    });
    ComparedScene {
        moment,
        clashes: clashes.collect(),
        brings_back: found.brings_back,
        yours: found.yours.into_iter().map(difference).collect(),
        file: found.file.into_iter().map(difference).collect(),
    }
}

const fn by(side: Side) -> ChangedBy {
    match side {
        Side::Yours => ChangedBy::Yours,
        Side::File => ChangedBy::File,
    }
}

fn told_apart(apart: wrensmith_scene::ToldApart) -> ToldApart {
    ToldApart {
        inside: text(apart.inside),
        number: apart.number.and_then(|number| u32::try_from(number).ok()),
    }
}

fn difference(found: Difference) -> FoundDifference {
    FoundDifference {
        thing: found.thing.map(|thing| ThingNumber(thing.number())),
        name: text(found.name),
        apart: told_apart(found.apart),
        goes_with: found.goes_with.map(|thing| ThingNumber(thing.number())),
        what: match found.kind {
            DifferenceKind::Added => WhatChanged::Added,
            DifferenceKind::Deleted => WhatChanged::Deleted,
            DifferenceKind::Changed(changes) => {
                let changes = changes.into_iter().map(|change| FoundChange {
                    topic: topic(change.topic),
                    was: text(change.was),
                    now: text(change.now),
                });
                WhatChanged::Changed {
                    changes: changes.collect(),
                }
            }
        },
    }
}

fn topic(topic: Topic) -> ChangedTopic {
    match topic {
        Topic::Exists => ChangedTopic::Exists,
        Topic::Place => ChangedTopic::Place,
        Topic::Order => ChangedTopic::Order,
        Topic::Name => ChangedTopic::Name,
        Topic::Part(part) => ChangedTopic::Part { part: part.into() },
        Topic::Value { part, field } => ChangedTopic::Value {
            part: part.into(),
            field: field.to_string().into(),
        },
    }
}

fn text(text: Option<Foreign<String>>) -> Option<SceneText> {
    text.map(|text| text.into_raw().into())
}
