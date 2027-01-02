// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a scene and its file have that differs, after another program changed the file of a scene with unsaved work.
//!
//! - `words`: what changed, in the words of a person
//! - `window`: the window with both, and with the choices

mod window;
mod words;

use std::rc::Rc;
use std::time::Duration;

use gpui_kit::{App, Context, Entity, EventEmitter, Subscription, Task};
use wrensmith_desk::{Ask, DeskError};
use wrensmith_link::message::{
    AnswerFileChange, ChangedBy, ChosenSide, CompareWithFile, ComparedScene, FileAnswer,
    FoundClash, KeepBoth, PathInProject, Refusal, SceneFile, SceneState, UnixMillis,
};

pub(super) use self::window::show;
use super::open::{OpenScenes, Opened};
use super::reasons;
use crate::messages::{self, Topic};

/// What a comparison is about. With another revision or another time of the file it is old.
#[derive(Clone, Copy, Eq, PartialEq)]
struct Moment {
    revision: u64,
    saved_at: Option<UnixMillis>,
}

/// The comparison of one scene with its file, as long as the file has the change of another program.
pub(super) struct Comparing {
    scenes: Entity<OpenScenes>,
    scene: PathInProject,
    of: Option<Moment>,
    /// The newest comparison. An older one stays until the next is there, so that nothing jumps.
    found: Option<Rc<ComparedScene>>,
    chosen: Vec<ChosenSide>,
    /// Something changed between the look of the person and their press.
    is_again: bool,
    /// The window is open, so the bar opens no second one.
    is_open: bool,
    asks: Option<Task<()>>,
    /// Waits for a pause of the person, and then compares this moment.
    waits: Option<(Moment, Task<()>)>,
    /// The person wants both while the comparison is an old one. The next one decides whether that goes.
    keeps_next: bool,
    keeps: Option<Task<()>>,
    _changes: Subscription,
}

/// How long the person does nothing before their scene is compared again.
const PAUSE: Duration = Duration::from_millis(600);

/// What the person chose did not go through, because the scene or the file is another one by now.
pub(super) struct LookAgain;

impl EventEmitter<LookAgain> for Comparing {}

impl Comparing {
    pub(super) fn new(
        scenes: Entity<OpenScenes>,
        scene: PathInProject,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            _changes: cx.observe(&scenes, |this, _, cx| this.follow(cx)),
            scenes,
            scene,
            of: None,
            found: None,
            chosen: Vec::new(),
            is_again: false,
            is_open: false,
            asks: None,
            waits: None,
            keeps_next: false,
            keeps: None,
        }
    }

    /// Returns what differs, or nothing before the first answer and when the file cannot be read.
    pub(super) fn found(&self) -> Option<&Rc<ComparedScene>> {
        self.found.as_ref()
    }

    /// Whether the desk said that it cannot compare them.
    pub(super) fn has_failed(&self) -> bool {
        self.found.is_none() && self.of.is_some() && self.asks.is_none()
    }

    pub(super) const fn is_keeping(&self) -> bool {
        self.keeps.is_some() || self.keeps_next
    }

    /// Whether both changed something in another way, also when the person chose already.
    pub(super) fn has_choices(&self) -> bool {
        self.found
            .as_ref()
            .is_some_and(|found| !found.clashes.is_empty())
    }

    /// Returns how many choices are missing.
    pub(super) fn left_to_choose(&self) -> usize {
        let clashes = self.found.iter().flat_map(|found| &found.clashes);
        clashes.filter(|clash| clash.chosen.is_none()).count()
    }

    fn state<'a>(&self, cx: &'a App) -> Option<&'a SceneState> {
        match self.scenes.read(cx).get(&self.scene) {
            Some(Opened::IsOpen(state)) if state.file == SceneFile::Changed => Some(state),
            _ => None,
        }
    }

    fn follow(&mut self, cx: &mut Context<Self>) {
        let Some(now) = self.now(cx) else {
            self.waits = None;
            if self.of.take().is_some() || self.asks.take().is_some() {
                (self.found, self.is_again, self.keeps_next) = (None, false, false);
                self.chosen.clear();
                cx.notify();
            }
            return;
        };
        // One question at a time. Its answer looks again.
        if self.of == Some(now) || self.asks.is_some() || self.keeps.is_some() {
            return;
        }
        // Behind a closed window nobody waits for it, and a large scene takes a while.
        if self.found.is_none() || self.is_open || self.keeps_next {
            self.ask(now, cx);
        } else if self.waits.as_ref().is_none_or(|(of, _)| *of != now) {
            let waits = cx.spawn(async move |this, cx| {
                cx.background_executor().timer(PAUSE).await;
                // Fails when the tab closed in the meantime.
                drop(this.update(cx, |this, cx| {
                    if this.asks.is_none() && this.keeps.is_none() && this.now(cx) == Some(now) {
                        this.ask(now, cx);
                    }
                }));
            });
            self.waits = Some((now, waits));
        }
    }

    fn now(&self, cx: &App) -> Option<Moment> {
        self.state(cx).map(|state| Moment {
            revision: state.revision,
            saved_at: state.saved_at,
        })
    }

    fn ask(&mut self, now: Moment, cx: &mut Context<Self>) {
        let question = CompareWithFile {
            scene: self.scene.clone(),
            chosen: self.chosen.clone(),
        };
        let Some(answer) = self.scenes.read(cx).ask(question) else {
            return;
        };
        self.asks = Some(cx.spawn(async move |this, cx| {
            let found = answer.answer().await;
            // Fails when the tab closed in the meantime.
            drop(this.update(cx, |this, cx| this.take(now, found, cx)));
        }));
    }

    fn take(
        &mut self,
        of: Moment,
        found: Result<ComparedScene, DeskError>,
        cx: &mut Context<Self>,
    ) {
        (self.of, self.asks) = (Some(of), None);
        self.found = found
            .inspect_err(|error| tracing::warn!(%error, "a scene was not compared with its file"))
            .ok()
            .map(Rc::new);
        // A choice about something that changed since is gone.
        let clashes = self.found.iter().flat_map(|found| &found.clashes);
        let chosen = clashes.filter_map(|clash| Some(choice(clash, clash.chosen?)));
        self.chosen = chosen.collect();
        cx.notify();
        if self.keeps_next && self.now(cx) == Some(of) {
            self.keeps_next = false;
            if self.left_to_choose() == 0 {
                self.keep(cx);
            } else {
                // There is something to choose now.
                cx.emit(LookAgain);
            }
        }
        self.follow(cx);
    }

    /// Chooses which one counts for a clash. It can bring another clash, or take one away.
    fn choose(&mut self, clash: &FoundClash, side: ChangedBy, cx: &mut Context<Self>) {
        let (Some(of), Some(found)) = (self.of, &mut self.found) else {
            return;
        };
        let is_it = |thing, topic| clash.thing == thing && clash.topic == topic;
        for its in &mut Rc::make_mut(found).clashes {
            if is_it(its.thing, its.topic.clone()) {
                its.chosen = Some(side);
            }
        }
        self.chosen
            .retain(|chosen| !is_it(chosen.thing, chosen.topic.clone()));
        self.chosen.push(choice(clash, side));
        self.is_again = false;
        cx.notify();
        self.ask(of, cx);
    }

    /// Takes the changes of the file beside those of the scene. The bar goes when it worked.
    pub(super) fn keep(&mut self, cx: &mut Context<Self>) {
        let Some(found) = &self.found else {
            return;
        };
        if !self.is_open && self.of != self.now(cx) {
            self.keeps_next = true;
            cx.notify();
            return self.follow(cx);
        }
        let question = KeepBoth {
            scene: self.scene.clone(),
            moment: found.moment.clone(),
            chosen: self.chosen.clone(),
        };
        self.decide(question, |_, _| (), cx);
    }

    /// Takes the file, or keeps the scene and saves it. It counts only for what the person saw here.
    pub(super) fn answer(&mut self, answer: FileAnswer, cx: &mut Context<Self>) {
        let question = AnswerFileChange {
            scene: self.scene.clone(),
            answer,
            seen: self.found.as_ref().map(|found| found.moment.clone()),
        };
        let then = |this: &mut Self, cx: &mut Context<Self>| {
            let scene = this.scene.clone();
            this.scenes
                .update(cx, |scenes, cx| scenes.save_shown(&scene, cx));
        };
        match answer {
            FileAnswer::KeepScene => self.decide(question, then, cx),
            _ => self.decide(question, |_, _| (), cx),
        }
    }

    fn decide<Q: Ask>(
        &mut self,
        question: Q,
        then: fn(&mut Self, &mut Context<Self>),
        cx: &mut Context<Self>,
    ) where
        Q::Answer: Send + 'static,
    {
        // A second one would drop the answer to the first.
        if self.keeps.is_some() {
            return;
        }
        let Some(answer) = self.scenes.read(cx).ask(question) else {
            return;
        };
        self.is_again = false;
        self.keeps = Some(cx.spawn(async move |this, cx| {
            let decided = answer.answer().await;
            // Fails when the tab closed in the meantime.
            drop(this.update(cx, |this, cx| {
                // A pause that ended in the meantime compared nothing.
                (this.keeps, this.waits) = (None, None);
                match decided {
                    Ok(_) => {
                        messages::withdraw(Topic::NotChanged, cx);
                        then(this, cx);
                    }
                    Err(DeskError::Refused(Refusal::CompareAgain)) => {
                        (this.of, this.is_again) = (None, true);
                        cx.emit(LookAgain);
                    }
                    Err(error) => reasons::tell_not_changed(&error, cx),
                }
                cx.notify();
                this.follow(cx);
            }));
        }));
        cx.notify();
    }
}

fn choice(clash: &FoundClash, side: ChangedBy) -> ChosenSide {
    ChosenSide {
        thing: clash.thing,
        topic: clash.topic.clone(),
        side,
        seen: clash.seen,
    }
}
