// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Moving things together, as the handles do. Where they come to stand depends on what they are in, and
//! only the engine knows that.

use std::task::{Poll, Waker};
use std::time::Instant;

use tracing::warn;
use wrensmith_link::Trouble;
use wrensmith_link::app::AskError;
use wrensmith_link::message::{
    FindPlaces, MoveThings, ReasonCode, Refusal, SceneEdited, Text, ThingAt,
};
use wrensmith_scene::{Command, CommandError, Gesture};

use super::edits::answer;
use super::words;
use crate::ask::Reply;
use crate::drag::{self, END};
use crate::room::Room;
use crate::view::Places;

/// How often the engine is asked. The first time its copy can be old, or the scene changes meanwhile.
const TRIES: u8 = 2;

/// Things that move as soon as the engine says where to.
#[derive(Debug)]
pub(super) struct Moving {
    question: MoveThings,
    reply: Reply<SceneEdited>,
    /// The places on their way, for this version of the scene.
    asked: Option<(Places, u64)>,
    /// When the engine was asked last.
    since: Instant,
    tries: u8,
}

impl Moving {
    pub(super) fn new(question: MoveThings, reply: Reply<SceneEdited>) -> Self {
        Self {
            question,
            reply,
            asked: None,
            since: Instant::now(),
            tries: 0,
        }
    }

    /// Goes on as far as it can. Returns this again while the engine works.
    pub(super) fn look(mut self, room: &mut Room, bell: &Waker) -> Option<Self> {
        if self.reply.is_cancelled() {
            return None;
        }
        loop {
            let Some((asked, version)) = &mut self.asked else {
                match self.ask(room) {
                    Ok(true) => continue,
                    Ok(false) => return Some(self),
                    Err(refusal) => {
                        self.reply.refuse(refusal);
                        return None;
                    }
                }
            };
            let answer = match asked.look(bell) {
                // The app has no time for a busy engine when it ends.
                Poll::Pending if room.questions.is_the_end && self.since.elapsed() >= END => {
                    self.reply.refuse(view_has_to_run());
                    return None;
                }
                Poll::Pending => return Some(self),
                Poll::Ready(answer) => answer,
            };
            let shown = room.view.shown();
            let is_new = shown == Some((&self.question.scene, *version));
            self.asked = None;
            match answer {
                // A file changed, or the person moved something.
                Ok(_) if !is_new && self.tries < TRIES => {}
                Ok(found) if is_new => {
                    self.reply
                        .send(move_to(room, &self.question, &found.places).map_err(Into::into));
                    return None;
                }
                Err(AskError::Refused(Refusal::OtherVersion)) if self.tries < TRIES => {}
                Err(AskError::Refused(refusal))
                    if !matches!(refusal, Refusal::OtherVersion | Refusal::NotAnswered) =>
                {
                    self.reply.refuse(refusal);
                    return None;
                }
                Ok(_) => {
                    self.reply.refuse(Refusal::OtherVersion);
                    return None;
                }
                Err(error) => {
                    warn!(%error, "the engine does not say where things come to stand");
                    self.reply.refuse(view_has_to_run());
                    return None;
                }
            }
        }
    }

    /// Asks the engine as soon as it has every change. Returns whether it is asked.
    fn ask(&mut self, room: &Room) -> Result<bool, Refusal> {
        let question = &self.question;
        room.scenes
            .get(&question.scene)
            .ok_or(Refusal::SceneNotOpen)?;
        let (shown, version) = room.view.shown().ok_or(Refusal::NotInView)?;
        if *shown != question.scene {
            return Err(Refusal::NotInView);
        }
        if room.view.engine().is_some() && !room.view.has_sent_all() {
            return Ok(false);
        }
        let asked = room.view.find(FindPlaces {
            scene: question.scene.clone(),
            version,
            things: question.things.clone(),
            by: question.by,
            space: question.space,
        });
        self.asked = Some((asked.ok_or_else(view_has_to_run)?, version));
        self.since = Instant::now();
        self.tries = self.tries.saturating_add(1);
        Ok(true)
    }
}

fn move_to(
    room: &mut Room,
    question: &MoveThings,
    places: &[ThingAt],
) -> Result<SceneEdited, Refusal> {
    let author = words::author(&question.author).ok_or(Refusal::NotUnderstood)?;
    let done = room.edit(&question.scene, |opened| {
        let edits = drag::edits(opened.scene.document(), places);
        let command = Command::new(author, edits);
        let command = match question.gesture {
            Some(gesture) => command.during(Gesture(gesture)),
            None => command,
        };
        let done = opened.scene.run(&command)?;
        Ok::<_, CommandError>((answer(&opened.scene, &done), done))
    });
    let done = done.ok_or(Refusal::SceneNotOpen)?;
    done.map_err(|error| words::refused(&error))
}

/// Says that the same edit works when an engine runs.
fn view_has_to_run() -> Refusal {
    let problem = "The 3D view has to run for this. Only the view knows where things stand in the \
                   world.";
    let trouble = Trouble::new(ReasonCode::ViewHasToRun, problem);
    Refusal::EditRefused {
        edit: 0,
        problem: Text::shortened(&trouble.text),
        line: None,
        reason: Some(trouble.into_reason()),
    }
}
