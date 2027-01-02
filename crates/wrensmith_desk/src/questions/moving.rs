// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Moving things together, as the handles do, and putting them into another thing. Where they come to stand depends on
//! what they are in, and only the engine knows that.

use std::task::{Poll, Waker};

use tracing::warn;
use wrensmith_link::Trouble;
use wrensmith_link::app::AskError;
use wrensmith_link::message::{
    FindPlaces, FindPlacesIn, FoundPlaces, GroupThings, MoveThings, PathInProject, PlaceThings,
    Reason, ReasonCode, Refusal, SceneAuthor, SceneEdited, Text, ThingAt, ThingMove, ThingNumber,
    UngroupThings,
};
use wrensmith_scene::{
    Command, CommandError, CommandName, Document, Edit, Gesture, Holder, Place, ThingId, ThingView,
    brought_by,
};

use super::edits::answer;
use super::words;
use crate::ask::Reply;
use crate::drag;
use crate::room::Room;
use crate::view::Places;

const CHILDREN: &str = "bevy_ecs::hierarchy::Children";
/// What each thing of a menu has. Bevy's own list also calls it `Node`.
const NODE: &str = "bevy_ui::ui_node::Node";

/// How often the engine is asked. The first time its copy can be old, or the scene changes meanwhile.
const TRIES: u8 = 2;

/// What somebody wants with things.
#[derive(Debug)]
pub(super) enum Wanted {
    By(MoveThings),
    To(PlaceThings),
    Group(GroupThings),
    Ungroup(UngroupThings),
}

/// What happens in the tree before the things get their new places, and after that.
struct Goes {
    first: Edit,
    last: Vec<Edit>,
    things: Vec<ThingId>,
    /// What they are in then, or what a new group is in.
    inside: Option<ThingId>,
}

impl Wanted {
    const fn scene(&self) -> &PathInProject {
        match self {
            Self::By(question) => &question.scene,
            Self::To(question) => &question.scene,
            Self::Group(question) => &question.scene,
            Self::Ungroup(question) => &question.scene,
        }
    }

    const fn author(&self) -> &SceneAuthor {
        match self {
            Self::By(question) => &question.author,
            Self::To(question) => &question.author,
            Self::Group(question) => &question.author,
            Self::Ungroup(question) => &question.author,
        }
    }

    /// Returns what makes one step of undo out of several moves, such as a key that stays down.
    const fn gesture(&self) -> Option<u64> {
        match self {
            Self::By(question) => question.gesture,
            Self::To(_) | Self::Group(_) | Self::Ungroup(_) => None,
        }
    }

    /// Returns what happens in the tree, for an engine that `found` the places or is still to be asked.
    fn goes(&self, document: &Document, found: &FoundPlaces) -> Result<Option<Goes>, Refusal> {
        match self {
            Self::By(_) => Ok(None),
            Self::To(question) => {
                let place = words::place(question.place.clone()).ok_or(Refusal::NotUnderstood)?;
                let inside = match &place {
                    Place::Before(thing) | Place::After(thing) => owner(document, *thing),
                    Place::FirstIn(Holder::Thing { thing, .. })
                    | Place::LastIn(Holder::Thing { thing, .. }) => Some(*thing),
                    Place::FirstIn(Holder::Top) | Place::LastIn(Holder::Top) => None,
                };
                let things = words::things(&question.things);
                Ok(Some(Goes {
                    first: Edit::Move {
                        things: things.clone(),
                        place,
                    },
                    last: Vec::new(),
                    things,
                    inside,
                }))
            }
            Self::Group(question) => {
                let things = words::things(&question.things);
                let all = document.all_things().into_iter();
                let first = all.into_iter().find(|thing| things.contains(thing));
                Ok(Some(Goes {
                    first: Edit::Gather {
                        things: things.clone(),
                        into: drag::group_at(found.middle.unwrap_or_default()),
                        relationship: CHILDREN.to_owned(),
                    },
                    last: Vec::new(),
                    things,
                    inside: owner(document, first.ok_or(Refusal::NoSuchThing)?),
                }))
            }
            Self::Ungroup(question) => {
                let group = ThingId::from_number(question.group.0);
                let things = things_of_group(document, group)?;
                Ok(Some(Goes {
                    first: Edit::Move {
                        things: things.clone(),
                        place: Place::After(group),
                    },
                    last: vec![
                        // Refused when a value points to the group by its name.
                        Edit::Rename {
                            thing: group,
                            name: None,
                        },
                        Edit::Remove {
                            things: vec![group],
                        },
                    ],
                    things,
                    inside: owner(document, group),
                }))
            }
        }
    }

    /// Returns the place that the question itself names, which needs no engine.
    fn says_where(&self, room: &Room) -> Option<Result<FoundPlaces, Refusal>> {
        let Self::By(question) = self else {
            return None;
        };
        let ThingMove::To {
            translation,
            rotation,
            without_transform,
        } = &question.by
        else {
            return None;
        };
        let find = || {
            let opened = room.scenes.get(&question.scene);
            let document = opened.ok_or(Refusal::SceneNotOpen)?.scene.document();
            let [thing] = question.things.as_slice() else {
                return Err(Refusal::NotUnderstood);
            };
            let id = ThingId::from_number(thing.0);
            document.thing(id).ok_or(Refusal::NoSuchThing)?;
            let mut found = FoundPlaces::default();
            found.places.push(ThingAt {
                thing: *thing,
                translation: *translation,
                rotation: *rotation,
                scale: None,
            });
            let around = std::iter::successors(owner(document, id), |it| owner(document, *it));
            let around = around.map(words::number);
            found.without_transform = around.filter(|it| without_transform.contains(it)).collect();
            Ok(found)
        };
        Some(find())
    }

    /// Whether the things only get another order, which needs no engine.
    fn stays_in_its_list(&self, room: &Room) -> bool {
        let Some(opened) = room.scenes.get(self.scene()) else {
            return false;
        };
        let document = opened.scene.document();
        matches!(self, Self::To(_))
            && matches!(self.goes(document, &FoundPlaces::default()), Ok(Some(goes))
                if goes.things.iter().all(|thing| owner(document, *thing) == goes.inside))
    }
}

fn owner(document: &Document, thing: ThingId) -> Option<ThingId> {
    Some(document.thing(thing)?.owner()?.0)
}

/// Returns what is in a group. Anything else would lose more than a place in the tree.
fn things_of_group(document: &Document, group: ThingId) -> Result<Vec<ThingId>, Refusal> {
    let view = document.thing(group).ok_or(Refusal::NoSuchThing)?;
    let mut lists = view.lists();
    let things: Vec<_> = match (lists.next(), lists.next()) {
        (Some(list), None) if list.relationship().raw() == CHILDREN => {
            list.things().map(|thing| thing.id()).collect()
        }
        _ => Vec::new(),
    };
    let is_plain = view.parts().all(|part| {
        part.is_name()
            || part.key().raw() == drag::TRANSFORM
            || part.text().raw().trim() == drag::INHERITED
    });
    if is_plain && !things.is_empty() {
        return Ok(things);
    }
    let problem = "Only a group can be taken apart, and this thing is more than that.";
    Err(refused_because(ReasonCode::NotAGroup, problem))
}

/// Things that move as soon as the engine says where to.
#[derive(Debug)]
pub(super) struct Moving {
    question: Wanted,
    reply: Reply<SceneEdited>,
    /// The places on their way, for this version of the scene.
    asked: Option<(Places, u64)>,
    /// When it came, compared with the moment when the engine was too slow for another one.
    number: u64,
    tries: u8,
}

impl Moving {
    pub(super) const fn new(question: Wanted, number: u64, reply: Reply<SceneEdited>) -> Self {
        Self {
            question,
            reply,
            asked: None,
            number,
            tries: 0,
        }
    }

    /// Goes on as far as it can. Returns this again while the engine works.
    pub(super) fn look(mut self, room: &mut Room, bell: &Waker) -> Option<Self> {
        if self.reply.is_cancelled() {
            return None;
        }
        // Another order in the same list changes no place.
        if self.asked.is_none() && self.question.stays_in_its_list(room) {
            let done = run(room, &self.question, &FoundPlaces::default());
            self.reply.send(done.map_err(Into::into));
            return None;
        }
        if let Some(found) = self.question.says_where(room) {
            let done = found.and_then(|found| run(room, &self.question, &found));
            self.reply.send(done.map_err(Into::into));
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
                Poll::Pending if room.questions.has_no_time_left() => {
                    self.reply.refuse(view_is_busy());
                    return None;
                }
                Poll::Pending => return Some(self),
                Poll::Ready(answer) => answer,
            };
            let shown = room.view.shown();
            let is_new = shown == Some((self.question.scene(), *version));
            self.asked = None;
            match answer {
                // A file changed, or the person moved something.
                Ok(_) if !is_new && self.tries < TRIES => {}
                Ok(found) if is_new => {
                    self.reply
                        .send(run(room, &self.question, &found).map_err(Into::into));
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
                // Those that came meanwhile do not wait as long once more, and a save behind them has its turn.
                Err(AskError::TimedOut) => {
                    warn!("the engine is too busy to say where things come to stand");
                    room.questions.engine_was_busy_at = room.count();
                    self.reply.refuse(view_is_busy());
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
        let scene = self.question.scene();
        let opened = room.scenes.get(scene).ok_or(Refusal::SceneNotOpen)?;
        let (shown, version) = room.view.shown().ok_or(Refusal::NotInView)?;
        if shown != scene {
            return Err(Refusal::NotInView);
        }
        if room.view.engine().is_some() && !room.view.has_sent_all() {
            return Ok(false);
        }
        if self.number < room.questions.engine_was_busy_at {
            return Err(view_is_busy());
        }
        let goes = self
            .question
            .goes(opened.scene.document(), &FoundPlaces::default())?;
        let asked = if let Wanted::By(question) = &self.question {
            room.view.find(FindPlaces {
                scene: scene.clone(),
                version,
                things: question.things.clone(),
                by: question.by.clone(),
                space: question.space,
            })
        } else {
            let goes = goes.ok_or(Refusal::NotUnderstood)?;
            let things = goes.things.into_iter().map(words::number);
            room.view.find(FindPlacesIn {
                scene: scene.clone(),
                version,
                things: things.collect(),
                inside: goes.inside.map(words::number),
                in_a_new_one: matches!(self.question, Wanted::Group(_)),
            })
        };
        self.asked = Some((asked.ok_or_else(view_has_to_run)?, version));
        self.tries = self.tries.saturating_add(1);
        Ok(true)
    }
}

fn run(room: &mut Room, question: &Wanted, found: &FoundPlaces) -> Result<SceneEdited, Refusal> {
    if !found.lost.is_empty() {
        let problem =
            "It cannot stay where it is in there, because something is scaled to nothing.";
        return Err(refused_because(ReasonCode::NoPlaceInside, problem));
    }
    let scene = question.scene();
    if let Some(thing) = found.without_place.first() {
        return Err(has_no_place(room, scene, *thing));
    }
    let author = words::author(question.author()).ok_or(Refusal::NotUnderstood)?;
    let opened = room.scenes.get(scene).ok_or(Refusal::SceneNotOpen)?;
    let goes = question.goes(opened.scene.document(), found)?;
    let (first, last) = goes.map_or((None, Vec::new()), |goes| (Some(goes.first), goes.last));
    let (holders, got) = without_transform(opened.scene.document(), found);
    let gives = got.is_some().then(|| Edit::AddPartAround {
        things: holders.clone(),
        part: drag::TRANSFORM.to_owned(),
    });
    let moved = drag::edits(opened.scene.document(), &found.places);
    if matches!(question, Wanted::By(_)) && gives.is_none() && moved.is_empty() {
        // Everything stands there already.
        return Ok(SceneEdited::default());
    }
    let before = gives.into_iter().chain(first);
    let edits: Vec<Edit> = before.chain(moved).chain(last).collect();
    let gesture = question.gesture();
    let done = room.edit(scene, |opened| {
        let command = Command::new(author, edits);
        let command = match question {
            Wanted::By(_) | Wanted::To(_) => command,
            Wanted::Group(_) => command.named(CommandName::Group),
            Wanted::Ungroup(_) => command.named(CommandName::Ungroup),
        };
        let command = match gesture {
            Some(gesture) => command.during(Gesture(gesture)),
            None => command,
        };
        let done = opened.scene.run(&command)?;
        let mut edited = answer(&opened.scene, &done);
        let others = has_others(opened.scene.document(), &holders, &edited.things);
        edited.notes = got.into_iter().chain(others).collect();
        Ok::<_, CommandError>((edited, done))
    });
    let done = done.ok_or(Refusal::SceneNotOpen)?;
    let mut edited = done.map_err(|error| words::refused(&error))?;
    let slanted = (!found.slanted.is_empty()).then(|| Reason::new(ReasonCode::ShapeChanged));
    edited.notes.extend(slanted);
    Ok(edited)
}

/// Returns what gets a `Transform` so that the things keep their place, and what to say about that.
fn without_transform(document: &Document, found: &FoundPlaces) -> (Vec<ThingId>, Option<Reason>) {
    let is_menu = |thing: &ThingId| {
        let thing = document.thing(*thing);
        let is_node = |part: &str| {
            part == NODE || brought_by(part).iter().any(|it| it == NODE || it == "Node")
        };
        thing.is_some_and(|thing| thing.parts().any(|part| is_node(part.key().raw())))
    };
    let first = found.without_transform.first();
    let first = first.map(|thing| ThingId::from_number(thing.0));
    let around = |thing: &ThingId| Some(document.thing(*thing)?.owner()?.0);
    // A thing of a menu has no place in the world, and a `Transform` would not give it one.
    if std::iter::successors(first, around).any(|thing| is_menu(&thing)) {
        return (Vec::new(), None);
    }
    let all = found.without_transform.iter();
    let all = all.filter_map(|thing| document.thing(ThingId::from_number(thing.0)));
    let has_none = |thing: &ThingView<'_>| {
        let mut parts = thing.parts();
        !parts.any(|part| part.key().raw() == drag::TRANSFORM)
    };
    let all: Vec<_> = all.filter(has_none).collect();
    let text = "What is around it has a Transform now, so that it keeps its place.";
    let got = all
        .iter()
        .fold(Trouble::new(ReasonCode::GotTransform, text), |got, it| {
            got.with(it.name().as_ref().map_or("", |name| name.raw()))
        });
    let got = (!all.is_empty()).then(|| got.into_reason());
    (all.iter().map(ThingView::id).collect(), got)
}

/// Says when what got a `Transform` holds other things than the ones that moved. Without it they stood elsewhere than the
/// file says.
fn has_others(document: &Document, holders: &[ThingId], moved: &[ThingNumber]) -> Option<Reason> {
    let mut all = holders.iter().filter_map(|holder| document.thing(*holder));
    let is_other = |thing: ThingView<'_>| {
        let thing = thing.id();
        !holders.contains(&thing) && !moved.contains(&words::number(thing))
    };
    let has_others = all.any(|holder| {
        let mut inside = holder.lists().flat_map(|list| list.things());
        // What another scene brings is not in this file.
        holder.parts().any(|part| part.is_other_scene()) || inside.any(is_other)
    });
    has_others.then(|| {
        let text = "Other things in it can stand elsewhere now.";
        Trouble::new(ReasonCode::OthersCanMove, text).into_reason()
    })
}

/// Names a thing that cannot move, because it has no `Transform`.
fn has_no_place(room: &Room, scene: &PathInProject, thing: ThingNumber) -> Refusal {
    let opened = room.scenes.get(scene);
    let name = opened.and_then(|opened| {
        let id = ThingId::from_number(thing.0);
        Some(opened.scene.document().thing(id)?.name()?.to_string())
    });
    let problem = "A thing without a Transform cannot be lined up, so nothing moved.";
    let trouble = Trouble::new(ReasonCode::ThingWithoutPlace, problem);
    refused(match name {
        Some(name) => trouble.with(&name),
        None => trouble,
    })
}

/// Says that the same edit works when an engine runs.
fn view_has_to_run() -> Refusal {
    let problem = "The 3D view has to run for this. Only the view knows where things stand in the \
                   world.";
    refused_because(ReasonCode::ViewHasToRun, problem)
}

/// Says that it can work later.
pub(super) fn view_is_busy() -> Refusal {
    let problem = "The 3D view was too busy for this. Try again.";
    refused_because(ReasonCode::ViewTooBusy, problem)
}

fn refused_because(code: ReasonCode, problem: &str) -> Refusal {
    refused(Trouble::new(code, problem))
}

fn refused(trouble: Trouble) -> Refusal {
    Refusal::EditRefused {
        edit: 0,
        problem: Text::shortened(&trouble.text),
        line: None,
        reason: Some(trouble.into_reason()),
    }
}
