// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The engine that draws the scene in front. It has a copy, and hears each change.

use std::collections::VecDeque;
use std::fmt;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll, Waker};
use std::time::Duration;

use tracing::warn;
use wrensmith_link::app::{AskError, Engine, Pending};
use wrensmith_link::message::{
    ChangeShown, CompleteValues, CompletedValues, Done, HideScene, Loaded, PathInProject, Refusal,
    ShowScene,
};
use wrensmith_scene::{self as scenes, Document};

/// How long the engine may take for a scene or a change. A large scene can take a while, and the app
/// ends an engine that hangs.
const ANSWERS: Duration = Duration::from_secs(120);

/// How long a command waits for values from the engine.
const VALUES: Duration = Duration::from_secs(2);

/// The most changes on their way. After more, the engine gets the whole scene when it is ready.
const MOST_ON_THE_WAY: usize = 32;

type Answer<A> = Pin<Box<Pending<A>>>;

/// What the engine shows, as far as the desk knows.
#[derive(Default)]
pub(crate) struct View {
    engine: Option<Arc<Engine>>,
    shown: Option<PathInProject>,
    /// Counts up for the whole time of the desk, so no two states have the same number.
    version: u64,
    waiting: VecDeque<Waiting>,
    /// Whether only the whole scene helps.
    needs_whole: bool,
    /// Counts the whole scenes. An older answer says nothing about the newest one.
    whole: u64,
}

struct Waiting {
    whole: u64,
    answer: Expected,
}

enum Expected {
    /// The last piece of a scene.
    Scene(PathInProject, Answer<Loaded>),
    /// A piece before that.
    Piece(Answer<Loaded>),
    Change(Answer<Done>),
}

/// The scene is in the view.
#[derive(Debug, Eq, PartialEq)]
pub(crate) struct InView {
    pub(crate) scene: PathInProject,
    pub(crate) is_empty: bool,
}

impl View {
    /// Takes an engine, or notes that there is none. The new one knows nothing yet.
    pub(crate) fn set_engine(&mut self, engine: Option<Arc<Engine>>) {
        self.engine = engine;
        self.waiting.clear();
        self.needs_whole = self.engine.is_some() && self.shown.is_some();
    }

    /// Puts another scene in the view, or none.
    pub(crate) fn show(&mut self, scene: Option<&PathInProject>) {
        let was_empty = self.shown.is_none();
        self.shown = scene.cloned();
        self.needs_whole = self.shown.is_some();
        if let Some(engine) = &self.engine
            && self.shown.is_none()
            && !was_empty
        {
            engine.ask(HideScene {}, ANSWERS).let_go();
        }
    }

    /// Tells the engine what is different in a scene. Call it right after the change.
    pub(crate) fn follow(
        &mut self,
        scene: &PathInProject,
        document: &Document,
        done: &scenes::Done,
    ) {
        if self.shown.as_ref() != Some(scene) || (done.changes.is_empty() && done.step.is_none()) {
            return;
        }
        let from = self.version;
        self.version = self.version.saturating_add(1);
        let Some(engine) = &self.engine else { return };
        if self.needs_whole {
            return;
        }
        if self.waiting.len() >= MOST_ON_THE_WAY {
            self.needs_whole = true;
            return;
        }
        let change = ChangeShown {
            scene: scene.clone(),
            from,
            to: self.version,
            change: document.hand_over_change(done).into_bytes().into(),
        };
        self.waiting.push_back(Waiting {
            whole: self.whole,
            answer: Expected::Change(Box::pin(engine.ask(change, ANSWERS))),
        });
    }

    /// Takes the answers of the engine, and gives it the whole scene when it needs that.
    pub(crate) fn work(&mut self, front: Option<&Document>, bell: &Waker) -> Option<InView> {
        let mut in_view = None;
        loop {
            in_view = self.take_answers(bell).or(in_view);
            // The first answer rings only after somebody looked at it once.
            if !self.give_whole(front) {
                return in_view;
            }
        }
    }

    fn take_answers(&mut self, bell: &Waker) -> Option<InView> {
        let mut in_view = None;
        let mut context = Context::from_waker(bell);
        while let Some(first) = self.waiting.front_mut() {
            let Poll::Ready(answer) = first.answer.poll(&mut context) else {
                break;
            };
            let is_newest = first.whole == self.whole;
            let done = self.waiting.pop_front();
            match answer {
                Ok(loaded) => {
                    if let (Some(loaded), Some(done), true) = (loaded, done, is_newest)
                        && let Expected::Scene(scene, _) = done.answer
                    {
                        let is_empty = loaded.is_empty;
                        in_view = Some(InView { scene, is_empty });
                    }
                }
                // Without this change its copy is old.
                Err(
                    AskError::Refused(Refusal::OtherVersion)
                    | AskError::TooMany
                    | AskError::TooLarge,
                ) if is_newest => self.needs_whole = self.shown.is_some(),
                Err(AskError::Gone) => {
                    self.set_engine(None);
                }
                Err(error) => warn!(%error, "the engine did not take a scene or a change"),
            }
        }
        in_view
    }

    /// Gives the engine the whole scene when it needs that and has answered everything else.
    fn give_whole(&mut self, front: Option<&Document>) -> bool {
        if !self.needs_whole || !self.waiting.is_empty() {
            return false;
        }
        let (Some(engine), Some(scene), Some(document)) = (&self.engine, &self.shown, front) else {
            return false;
        };
        self.needs_whole = false;
        self.whole = self.whole.saturating_add(1);
        let pieces = document.hand_over();
        let mut more = u32::try_from(pieces.len()).unwrap_or(u32::MAX);
        for piece in pieces {
            more = more.saturating_sub(1);
            let piece = ShowScene {
                scene: scene.clone(),
                version: self.version,
                more,
                piece: piece.into_bytes().into(),
            };
            let answer = Box::pin(engine.ask(piece, ANSWERS));
            self.waiting.push_back(Waiting {
                whole: self.whole,
                answer: if more == 0 {
                    Expected::Scene(scene.clone(), answer)
                } else {
                    Expected::Piece(answer)
                },
            });
        }
        true
    }

    /// Asks the engine for whole values. Returns nothing when no engine runs.
    pub(crate) fn complete(&self, question: CompleteValues) -> Option<Values> {
        let engine = self.engine.as_ref()?;
        Some(Values(Box::pin(engine.ask(question, VALUES))))
    }
}

impl Expected {
    fn poll(&mut self, context: &mut Context<'_>) -> Poll<Result<Option<Loaded>, AskError>> {
        match self {
            Self::Scene(_, answer) | Self::Piece(answer) => {
                answer.as_mut().poll(context).map(|answer| answer.map(Some))
            }
            Self::Change(answer) => answer
                .as_mut()
                .poll(context)
                .map(|answer| answer.map(|_| None)),
        }
    }
}

impl fmt::Debug for View {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("View")
            .field("shown", &self.shown)
            .field("version", &self.version)
            .finish_non_exhaustive()
    }
}

/// Whole values that the engine works out.
pub(crate) struct Values(Answer<CompletedValues>);

impl fmt::Debug for Values {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Values").finish_non_exhaustive()
    }
}

impl Values {
    /// Returns the values when they are there, and an error when they never come.
    pub(crate) fn look(&mut self, bell: &Waker) -> Poll<Result<CompletedValues, AskError>> {
        self.0.as_mut().poll(&mut Context::from_waker(bell))
    }
}
