// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! An engine without Bevy, over a real connection. It follows a copy as the real one does.

use std::collections::VecDeque;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use wrensmith_link::Invitation;
use wrensmith_link::app::{Door, Engine, Expected, Pulse};
use wrensmith_link::engine::{Abilities, FromApp, Introduction, Link, Reply};
use wrensmith_link::message::{
    Asked, ChangeShown, CompletedValues, Done, Dragged, FindPlaces, FindPlacesIn, FollowDrag,
    FoundPlaces, InputNumber, LineUp, Loaded, PathInProject, Refusal, SelectWhat, Selection,
    ShowScene, ThingAt, ThingMove, ThingNumber,
};
use wrensmith_project::{Build, Folders};
use wrensmith_scene::{Document, Handover, ThingId};

use super::{LONG, Outcome, wait};

/// What the engine has in its view.
#[derive(Default)]
pub(super) struct Copy {
    pub(super) shown: Option<(PathInProject, u64, Document)>,
    pieces: Vec<Handover>,
    /// How many whole scenes came.
    pub(super) whole: usize,
    /// How many pieces came.
    pub(super) asked: usize,
    /// How many pieces get lost from here on.
    pub(super) loses: usize,
    /// How many changes it leaves out from here on.
    pub(super) skips: usize,
    /// What it says about the drag of a press, one after the other.
    pub(super) says: VecDeque<(InputNumber, Dragged)>,
    /// The questions about a drag.
    pub(super) follows: Vec<FollowDrag>,
    /// The scenes that it forgot.
    pub(super) forgotten: Vec<PathInProject>,
    /// How often it was asked about places.
    pub(super) finds: usize,
    /// How often it says for a question about places that its copy is old.
    pub(super) is_old: usize,
    /// The drags that are over, with the text in the view at that moment.
    pub(super) ended: Vec<(InputNumber, String)>,
}

/// How the engine behaves.
#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) enum Manner {
    Good,
    /// It knows no type.
    KnowsNothing,
    /// It takes questions for whole values and the ends of drags, and never answers.
    Hangs,
    /// It takes no scene.
    Refuses,
}

pub(super) struct FakeEngine {
    pub(super) app: Arc<Engine>,
    copy: Arc<Mutex<Copy>>,
    end: Sender<()>,
    _folder: tempfile::TempDir,
}

impl FakeEngine {
    pub(super) fn start(manner: Manner) -> Outcome<Self> {
        let folder = tempfile::tempdir()?;
        let door = Door::open(&Folders::inside(folder.path(), Build::Release))?;
        let mut paper = Vec::new();
        door.invitation().give(&mut paper)?;
        let invitation = Invitation::get(paper.as_slice())?;
        let ours = Introduction {
            engine: "0.1.0".parse()?,
            bevy: "0.20.1".parse()?,
            abilities: Abilities::all(),
        };
        let expected = Expected {
            app: "0.1.0".parse()?,
            bevy: "0.20.1".parse()?,
            pulse: Pulse::default(),
        };
        let copy = Arc::<Mutex<Copy>>::default();
        let (end, ends) = channel();
        let theirs = Arc::clone(&copy);
        thread::spawn(move || {
            let link = Link::join(invitation, ours, LONG).expect("a connection");
            work(&link, &theirs, &ends, manner);
        });
        Ok(Self {
            app: Arc::new(door.wait(&expected, LONG)?),
            copy,
            end,
            _folder: folder,
        })
    }

    pub(super) fn look<T>(&self, look: impl FnOnce(&mut Copy) -> T) -> T {
        look(&mut self.copy.lock().expect("no panic"))
    }

    /// Returns the text of the scene in the view.
    pub(super) fn text(&self) -> Option<String> {
        self.look(|copy| copy.shown.as_ref().map(|(_, _, document)| document.write()))
    }

    pub(super) fn wait_for(&self, text: Option<&str>) -> Outcome {
        wait("the scene in the view", || {
            Ok(self.text().as_deref() == text)
        })
    }

    /// Ends the engine without a word, as in a crash.
    pub(super) fn crash(self) {
        self.end.send(()).expect("an engine that runs");
    }
}

/// Selects things when the copy has all of them.
fn select(what: SelectWhat, copy: &Copy) -> Option<Selection> {
    let (_, _, document) = copy.shown.as_ref()?;
    let has = |thing: &ThingNumber| document.thing(ThingId::from_number(thing.0)).is_some();
    match what {
        SelectWhat::Things(things) if things.iter().all(has) => Some(Selection::new(things)),
        _ => None,
    }
}

fn work(link: &Link, copy: &Mutex<Copy>, ends: &Receiver<()>, manner: Manner) {
    let (mut kept, mut held, mut held_in) = (Vec::new(), Vec::new(), Vec::new());
    let (mut ends_held, mut follows) = (Vec::new(), None);
    // Its test can also be over without a word.
    while matches!(ends.try_recv(), Err(TryRecvError::Empty)) {
        if let Some((press, reply)) = follows.take() {
            let mut copy = copy.lock().expect("no panic");
            match copy.says.pop_front_if(|(of, _)| *of == press) {
                Some((_, says)) => Reply::<FollowDrag>::give(reply, says),
                None => follows = Some((press, reply)),
            }
        }
        let Some(FromApp::Asked(asked)) = link.next_within(Duration::from_millis(5)) else {
            continue;
        };
        let mut copy = copy.lock().expect("no panic");
        match asked {
            Asked::ShowScene(_, reply) if manner == Manner::Refuses => {
                copy.asked += 1;
                reply.refuse(Refusal::NotUnderstood);
            }
            Asked::ShowScene(_, reply) if copy.loses > 0 => {
                copy.loses -= 1;
                reply.refuse(Refusal::OtherVersion);
            }
            Asked::ShowScene(question, reply) => {
                copy.show(question);
                reply.give(Loaded::default());
            }
            Asked::ChangeShown(_, reply) if copy.skips > 0 => {
                copy.skips -= 1;
                reply.refuse(Refusal::NotAnswered);
            }
            Asked::ChangeShown(question, reply) => match copy.change(question) {
                Some(()) => reply.give(Done::new()),
                None => reply.refuse(Refusal::OtherVersion),
            },
            Asked::FollowDrag(question, reply) => {
                follows = Some((question.press, reply));
                copy.follows.push(question);
            }
            Asked::EndDrag(_, reply) if manner == Manner::Hangs => ends_held.push(reply),
            Asked::EndDrag(question, reply) => {
                let text = copy.shown.as_ref().map(|(_, _, document)| document.write());
                copy.ended.push((question.press, text.unwrap_or_default()));
                reply.give(Done::new());
            }
            Asked::ForgetScene(question, reply) => {
                let shown = copy.shown.as_ref().map(|(scene, ..)| scene);
                if shown == Some(&question.scene) {
                    copy.shown = None;
                }
                copy.forgotten.push(question.scene);
                reply.give(Done::new());
            }
            Asked::FindPlaces(_, reply) if manner == Manner::Hangs => held.push(reply),
            Asked::FindPlaces(question, reply) => {
                copy.finds += 1;
                let version = copy.shown.as_ref().map(|(_, version, _)| *version);
                if copy.is_old > 0 {
                    copy.is_old -= 1;
                    reply.refuse(Refusal::OtherVersion);
                } else if version == Some(question.version) {
                    reply.give(places(&question));
                } else {
                    reply.refuse(Refusal::OtherVersion);
                }
            }
            Asked::Select(question, reply) => match select(question.what, &copy) {
                Some(selected) => reply.give(selected),
                None => reply.refuse(Refusal::NoSuchThing),
            },
            Asked::FindPlacesIn(_, reply) if manner == Manner::Hangs => held_in.push(reply),
            Asked::FindPlacesIn(question, reply) => reply.give(places_in(question)),
            Asked::CompleteValues(_, reply) if manner == Manner::Hangs => kept.push(reply),
            Asked::CompleteValues(question, reply) => {
                let mut completed = CompletedValues::default();
                let values = question.values.iter();
                let values = values.map(|value| {
                    // Without a value it is about a list.
                    if value.value.is_none() {
                        return Some("wrensmith_loader::List(1, 2)".into());
                    }
                    let whole = format!(
                        "Vec3 {{ x: {}, y: 0.0, z: 0.0 }}",
                        value.value.as_ref().map_or("0.0", |it| it.as_str())
                    );
                    (manner == Manner::Good).then(|| whole.into())
                });
                completed.values = values.collect();
                reply.give(completed);
            }
            _ => {}
        }
    }
}

/// Puts everything to one place in something else.
fn places_in(question: FindPlacesIn) -> FoundPlaces {
    let places = question.things.iter().map(|thing| ThingAt {
        thing: *thing,
        translation: Some([5.0, 0.0, 0.0]),
        rotation: None,
        scale: None,
    });
    let mut found = FoundPlaces::default();
    found.places = places.collect();
    found.middle = question.in_a_new_one.then_some([1.0, 2.0, 3.0]);
    // Something gets another shape in the third thing, and has no place in the fourth one. The first one has no
    // `Transform`.
    match question.inside {
        Some(ThingNumber(3)) => found.slanted = question.things,
        Some(ThingNumber(4)) => found.lost = question.things,
        Some(holder @ ThingNumber(1)) => found.without_transform = vec![holder],
        _ => {}
    }
    found
}

/// Moves everything as if it stood in the middle of the world.
fn places(question: &FindPlaces) -> FoundPlaces {
    let mut found = FoundPlaces::default();
    if let ThingMove::Move(by) = question.by {
        let places = question.things.iter().map(|thing| ThingAt {
            thing: *thing,
            translation: Some(by.get()),
            rotation: None,
            scale: None,
        });
        found.places = places.collect();
    }
    // With even gaps, everything stands there already.
    if question.by == ThingMove::LineUp(LineUp::Left) {
        found.without_place.extend(question.things.last());
    }
    found
}

impl Copy {
    fn show(&mut self, question: ShowScene) {
        self.pieces
            .push(Handover::from_bytes(question.piece.into_bytes()));
        if question.more == 0 {
            let pieces = std::mem::take(&mut self.pieces);
            let document = Document::copy_of(&pieces).expect("a scene");
            self.shown = Some((question.scene, question.version, document));
            self.whole += 1;
        }
    }

    fn change(&mut self, question: ChangeShown) -> Option<()> {
        let (scene, version, document) = self.shown.as_mut()?;
        if *scene != question.scene || *version != question.from {
            return None;
        }
        let change = Handover::from_bytes(question.change.into_bytes());
        document.follow(&change).expect("a change that fits");
        *version = question.to;
        Some(())
    }
}
