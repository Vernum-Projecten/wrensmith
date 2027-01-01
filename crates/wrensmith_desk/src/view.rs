// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The engine that draws the scene in front. It has a copy, and hears each change.

use std::collections::VecDeque;
use std::fmt;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll, Waker};
use std::time::{Duration, Instant};

use tracing::warn;
use wrensmith_link::app::{AskError, Engine, Pending};
use wrensmith_link::message::{
    ChangeShown, CompleteValues, CompletedValues, Done, EndDrag, ForgetScene, FoundPlaces,
    InputNumber, Loaded, PathInProject, Question, Refusal, ShowScene,
};
use wrensmith_scene::{self as scenes, Document};

use crate::News;

/// How long the engine may take for a scene or a change. A large scene can take a while, and the app
/// ends an engine that hangs.
const ANSWERS: Duration = Duration::from_secs(120);

/// How long a command waits for values from the engine.
const VALUES: Duration = Duration::from_secs(2);

/// How long a move waits for the places. An engine that is only busy answers later, and a step of a person must not get
/// lost by that. The app offers to end one that is silent for 5 seconds, and then everybody stops waiting.
const PLACES: Duration = Duration::from_secs(10);

/// The most questions on their way. An engine takes 64, and the app asks it other things too.
const MOST_ON_THE_WAY: usize = 16;

/// So often the engine gets a whole scene again that did not arrive.
const MOST_TRIES: u32 = 5;

/// How long the desk waits for room when the app asks the engine too much at once.
const PAUSE: Duration = Duration::from_millis(100);

/// The most changes that wait. After more, the engine gets the whole scene when it is ready.
const MOST_CHANGES: usize = 64;

type Answer<A> = Pin<Box<Pending<A>>>;

/// What the engine shows, as far as the desk knows.
#[derive(Default)]
pub(crate) struct View {
    engine: Option<Arc<Engine>>,
    shown: Option<PathInProject>,
    /// Counts up for the whole time of the desk, so no two states have the same number.
    version: u64,
    /// What goes to the engine as soon as it takes more.
    next: VecDeque<Outgoing>,
    waiting: VecDeque<Waiting>,
    /// The drags that are over. The engine hears it when it has everything else, so nothing jumps.
    ended: VecDeque<(PathInProject, InputNumber)>,
    /// Whether only the whole scene helps.
    needs_whole: bool,
    /// Counts the whole scenes. An older answer says nothing about the newest one.
    whole: u64,
    /// How many whole scenes in a row did not arrive.
    lost: u32,
    /// Nothing goes before this moment, because the engine had no room.
    pause: Option<Instant>,
}

struct Waiting {
    whole: u64,
    scene: PathInProject,
    answer: Expected,
}

enum Outgoing {
    Piece(ShowScene),
    Change(ChangeShown),
}

enum Expected {
    /// The last piece of a scene.
    Scene(Answer<Loaded>),
    /// A piece before that.
    Piece(Answer<Loaded>),
    Change(Answer<Done>),
    /// The end of this drag.
    End(InputNumber, Answer<Done>),
}

impl View {
    /// Takes an engine, or notes that there is none. The new one knows nothing yet.
    pub(crate) fn set_engine(&mut self, engine: Option<Arc<Engine>>) {
        self.engine = engine;
        self.next.clear();
        self.waiting.clear();
        self.ended.clear();
        self.needs_whole = self.engine.is_some() && self.shown.is_some();
    }

    /// Puts another scene in the view.
    pub(crate) fn show(&mut self, scene: &PathInProject) {
        self.shown = Some(scene.clone());
        self.needs_whole = true;
        self.lost = 0;
        // Nobody wants the rest of the one before.
        self.next.clear();
    }

    /// Gives the engine a scene as a whole, when it is in the view.
    pub(crate) fn show_again(&mut self, scene: &PathInProject) {
        if self.shown.as_ref() == Some(scene) {
            self.version = self.version.saturating_add(1);
            self.needs_whole = self.engine.is_some();
            self.next.clear();
        }
    }

    /// Lets the engine forget a scene that closed.
    pub(crate) fn close(&mut self, scene: &PathInProject) {
        if self.shown.as_ref() == Some(scene) {
            self.shown = None;
            self.needs_whole = false;
            self.next.clear();
        }
        if let Some(engine) = &self.engine {
            let scene = scene.clone();
            engine.ask(ForgetScene { scene }, ANSWERS).let_go();
        }
    }

    /// Returns the scene in the view, with the version that the engine gets.
    pub(crate) fn shown(&self) -> Option<(&PathInProject, u64)> {
        Some((self.shown.as_ref()?, self.version))
    }

    pub(crate) fn engine(&self) -> Option<Arc<Engine>> {
        self.engine.clone()
    }

    /// Whether the engine has everything that it needs to go on, apart from its answers.
    pub(crate) fn has_sent_all(&self) -> bool {
        self.next.is_empty() && self.ended.is_empty() && !self.needs_whole
    }

    /// Lets the view show what the scene has, instead of what a drag made.
    pub(crate) fn end_drag(&mut self, scene: &PathInProject, press: InputNumber) {
        if self.engine.is_some() {
            self.ended.push_back((scene.clone(), press));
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
        if self.engine.is_none() || self.needs_whole {
            return;
        }
        let changes = self.next.iter();
        let changes = changes.filter(|next| matches!(next, Outgoing::Change(_)));
        if changes.count() >= MOST_CHANGES {
            self.next.clear();
            self.needs_whole = true;
            return;
        }
        let change = ChangeShown {
            scene: scene.clone(),
            from,
            to: self.version,
            change: document.hand_over_change(done).into_bytes().into(),
        };
        self.next.push_back(Outgoing::Change(change));
    }

    /// Takes the answers of the engine, and gives it the whole scene when it needs that. Returns all news in its
    /// order, because a fast engine can answer about two scenes in one call.
    pub(crate) fn work(&mut self, front: Option<&Document>, bell: &Waker) -> Vec<News> {
        let mut news = Vec::new();
        loop {
            self.take_answers(bell, &mut news);
            self.plan_whole(front);
            // An answer rings only after somebody looked at it once.
            if !self.send_more() {
                return news;
            }
        }
    }

    fn take_answers(&mut self, bell: &Waker, news: &mut Vec<News>) {
        let mut context = Context::from_waker(bell);
        while let Some(first) = self.waiting.front_mut() {
            let Poll::Ready(answer) = first.answer.poll(&mut context) else {
                break;
            };
            let Some(done) = self.waiting.pop_front() else {
                break;
            };
            let is_newest = done.whole == self.whole;
            match (answer, done.answer) {
                (Ok(Some(loaded)), Expected::Scene(_)) if is_newest => {
                    self.lost = 0;
                    let is_empty = loaded.is_empty;
                    let scene = done.scene;
                    news.push(News::InView { scene, is_empty });
                }
                (Ok(_), _) => {}
                (Err(AskError::Gone), _) => self.set_engine(None),
                // The picture has its things aside until the engine hears this.
                (Err(AskError::TooMany), Expected::End(press, _)) => {
                    self.pause = Instant::now().checked_add(PAUSE);
                    self.ended.push_front((done.scene, press));
                }
                (Err(error), Expected::End(..)) => {
                    warn!(%error, "the engine does not take the end of a drag");
                }
                (Err(_), _) if !is_newest => {}
                // The app asked it too much at once. There is room again when it answered some of that.
                (Err(AskError::TooMany), _) => {
                    self.pause = Instant::now().checked_add(PAUSE);
                    self.send_whole();
                }
                // Without this change its copy is old, whatever the reason is.
                (Err(error), Expected::Change(_)) => {
                    warn!(%error, "the engine did not take a change, so it gets the whole scene");
                    self.send_whole();
                }
                // A scene without one of its pieces is none.
                (
                    Err(AskError::Refused(Refusal::OtherVersion)),
                    Expected::Piece(_) | Expected::Scene(_),
                ) if self.lost < MOST_TRIES => {
                    warn!("a piece of a scene did not arrive");
                    self.lost = self.lost.saturating_add(1);
                    self.send_whole();
                }
                (Err(error), _) => {
                    warn!(%error, "the engine did not take a scene");
                    // Another try would end the same way, so a person decides about it.
                    if self.shown.as_ref() == Some(&done.scene) {
                        self.next.clear();
                    }
                    let scene = done.scene;
                    // The other pieces of this scene get the same answer, and nobody has to hear it again.
                    self.whole = self.whole.saturating_add(1);
                    news.push(News::NotInView { scene, error });
                }
            }
        }
    }

    /// Forgets what is on its way, and plans the whole scene.
    fn send_whole(&mut self) {
        self.whole = self.whole.saturating_add(1);
        self.next.clear();
        self.needs_whole = self.shown.is_some();
    }

    /// Returns the moment when the desk has to come round for the view.
    pub(crate) fn until(&self) -> Option<Instant> {
        self.pause.filter(|_| !self.has_sent_all())
    }

    /// Cuts the whole scene into pieces when the engine needs that and has answered everything else.
    fn plan_whole(&mut self, front: Option<&Document>) {
        if !self.needs_whole || !self.waiting.is_empty() || self.engine.is_none() {
            return;
        }
        if self.has_to_rest() {
            return;
        }
        let (Some(scene), Some(document)) = (&self.shown, front) else {
            return;
        };
        self.needs_whole = false;
        self.whole = self.whole.saturating_add(1);
        let pieces = document.hand_over();
        let mut more = u32::try_from(pieces.len()).unwrap_or(u32::MAX);
        for (at, piece) in (0..).zip(pieces) {
            more = more.saturating_sub(1);
            self.next.push_back(Outgoing::Piece(ShowScene {
                scene: scene.clone(),
                version: self.version,
                at,
                more,
                piece: piece.into_bytes().into(),
            }));
        }
    }

    fn has_to_rest(&mut self) -> bool {
        self.pause = self.pause.filter(|until| Instant::now() < *until);
        self.pause.is_some()
    }

    /// Sends as much as the engine may have at once. Returns whether something went.
    fn send_more(&mut self) -> bool {
        let has_to_rest = self.has_to_rest();
        let Some(engine) = &self.engine else {
            return false;
        };
        let mut is_sent = false;
        while self.waiting.len() < MOST_ON_THE_WAY
            && let Some(next) = self.next.pop_front()
        {
            let (scene, answer) = match next {
                Outgoing::Piece(piece) => {
                    let (scene, is_last) = (piece.scene.clone(), piece.more == 0);
                    let answer = Box::pin(engine.ask(piece, ANSWERS));
                    let answer = if is_last {
                        Expected::Scene(answer)
                    } else {
                        Expected::Piece(answer)
                    };
                    (scene, answer)
                }
                Outgoing::Change(change) => {
                    let scene = change.scene.clone();
                    let answer = Box::pin(engine.ask(change, ANSWERS));
                    (scene, Expected::Change(answer))
                }
            };
            let whole = self.whole;
            self.waiting.push_back(Waiting {
                whole,
                scene,
                answer,
            });
            is_sent = true;
        }
        while self.next.is_empty()
            && !(self.needs_whole || has_to_rest)
            && self.waiting.len() < MOST_ON_THE_WAY
            && let Some((scene, press)) = self.ended.pop_front()
        {
            let answer = Box::pin(engine.ask(EndDrag { press }, ANSWERS));
            self.waiting.push_back(Waiting {
                whole: self.whole,
                scene,
                answer: Expected::End(press, answer),
            });
            is_sent = true;
        }
        is_sent
    }

    /// Asks the engine for whole values. Returns nothing when no engine runs.
    pub(crate) fn complete(&self, question: CompleteValues) -> Option<Values> {
        let engine = self.engine.as_ref()?;
        Some(Values(Box::pin(engine.ask(question, VALUES))))
    }

    /// Asks the engine where things come to stand. Returns nothing when no engine runs.
    pub(crate) fn find<Q: Question<Answer = FoundPlaces>>(&self, question: Q) -> Option<Places> {
        let engine = self.engine.as_ref()?;
        Some(Places(Box::pin(engine.ask(question, PLACES))))
    }
}

impl Expected {
    fn poll(&mut self, context: &mut Context<'_>) -> Poll<Result<Option<Loaded>, AskError>> {
        match self {
            Self::Scene(answer) | Self::Piece(answer) => {
                answer.as_mut().poll(context).map(|answer| answer.map(Some))
            }
            Self::Change(answer) | Self::End(_, answer) => answer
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

/// Places that the engine works out.
pub(crate) struct Places(Answer<FoundPlaces>);

impl fmt::Debug for Places {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Places").finish_non_exhaustive()
    }
}

impl Places {
    /// Returns the places when they are there, and an error when they never come.
    pub(crate) fn look(&mut self, bell: &Waker) -> Poll<Result<FoundPlaces, AskError>> {
        self.0.as_mut().poll(&mut Context::from_waker(bell))
    }
}
