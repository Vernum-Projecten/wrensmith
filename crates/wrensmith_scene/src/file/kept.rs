// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The form in which an open scene stands on the disk for a crash.
//!
//! It holds the pieces as they lie in memory, and not the commands.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use wrensmith_place::Foreign;

use crate::command::{Author, CommandName};
use crate::document::{Change, Document, List, ListId, Part, Thing, ThingId, Tree, Weight};
use crate::history::{BeforeFile, OpenScene, Step, StepId, Steps};
use crate::join::Start;
use crate::pieces::{Damaged, KeptFrame, KeptPart, text, trivia};

/// An open scene with everything that undo needs.
#[derive(Deserialize, Serialize)]
pub(super) struct KeptScene<'a> {
    #[serde(borrow)]
    pub(super) file: Cow<'a, str>,
    disk: Option<[u8; 32]>,
    saved: Option<usize>,
    forgot_unsaved: bool,
    others_in_file: Option<u64>,
    forgotten: u64,
    next_step: u64,
    next: u64,
    mark: bool,
    top: u64,
    #[serde(borrow)]
    things: Vec<KeptThing<'a>>,
    #[serde(borrow)]
    lists: Vec<KeptList<'a>>,
    #[serde(borrow)]
    /// What was last read from the file or written to it. It is left out when a step leads there, because it is as long
    /// as the scene.
    start: Option<KeptStart<'a>>,
    #[serde(borrow)]
    left_at: Option<(KeptStart<'a>, Option<u64>)>,
    #[serde(borrow)]
    done: Vec<KeptStep<'a>>,
    #[serde(borrow)]
    undone: Vec<KeptStep<'a>>,
    /// What saves on their way write, with their last step and the newest one of another program. After a crash the file
    /// can have any of it.
    saving: Vec<(u64, Option<u64>, [u8; 32])>,
    went_at: Option<u64>,
}

#[derive(Deserialize, Serialize)]
struct KeptThing<'a> {
    id: u64,
    #[serde(borrow)]
    frame: KeptFrame<'a>,
    #[serde(borrow)]
    parts: Vec<KeptPart<'a>>,
}

#[derive(Deserialize, Serialize)]
struct KeptList<'a> {
    id: u64,
    things: Vec<u64>,
    #[serde(borrow)]
    tail: Cow<'a, str>,
}

/// What the scene and the file both had.
#[derive(Deserialize, Serialize)]
struct KeptStart<'a> {
    #[serde(borrow)]
    text: Cow<'a, str>,
    things: Vec<u64>,
}

impl<'a> KeptStart<'a> {
    fn of(start: &'a Start) -> Self {
        Self {
            text: Cow::Borrowed(&start.text),
            things: start.things.iter().map(|thing| thing.0).collect(),
        }
    }

    fn open(&self) -> Arc<Start> {
        Arc::new(Start {
            text: self.text.clone().into_owned(),
            things: self.things.iter().copied().map(ThingId).collect(),
        })
    }
}

#[derive(Deserialize, Serialize)]
struct KeptStep<'a> {
    id: u64,
    #[serde(borrow)]
    name: Cow<'a, str>,
    #[serde(borrow)]
    author: KeptAuthor<'a>,
    things: Vec<u64>,
    count: usize,
    #[serde(borrow)]
    subject: Option<Cow<'a, str>>,
    #[serde(borrow)]
    detail: Option<Cow<'a, str>>,
    #[serde(borrow)]
    changes: Vec<KeptChange<'a>>,
    #[serde(borrow)]
    start: Option<KeptStart<'a>>,
    file_had: Option<u64>,
}

#[derive(Deserialize, Serialize)]
enum KeptAuthor<'a> {
    Person,
    Agent {
        #[serde(borrow)]
        tool: Cow<'a, str>,
        #[serde(borrow)]
        task: Cow<'a, str>,
    },
    AnotherProgram,
}

#[derive(Deserialize, Serialize)]
enum KeptChange<'a> {
    Frame {
        thing: u64,
        #[serde(borrow)]
        frame: KeptFrame<'a>,
    },
    Tail {
        list: u64,
        #[serde(borrow)]
        tail: Cow<'a, str>,
    },
    Parts {
        thing: u64,
        at: usize,
        take: usize,
        #[serde(borrow)]
        put: Vec<KeptPart<'a>>,
    },
    Unlink {
        thing: u64,
    },
    Link {
        thing: u64,
        list: u64,
        before: Option<u64>,
    },
    Mark(bool),
}

impl<'a> KeptAuthor<'a> {
    fn of(author: &'a Author) -> Self {
        match author {
            Author::Person => Self::Person,
            Author::Agent { tool, task } => Self::Agent {
                tool: Cow::Borrowed(tool.raw()),
                task: Cow::Borrowed(task.raw()),
            },
            Author::AnotherProgram => Self::AnotherProgram,
        }
    }

    fn open(&self) -> Author {
        match self {
            Self::Person => Author::Person,
            Self::Agent { tool, task } => Author::Agent {
                tool: Foreign::from(&**tool),
                task: Foreign::from(&**task),
            },
            Self::AnotherProgram => Author::AnotherProgram,
        }
    }
}

impl<'a> KeptChange<'a> {
    fn of(change: &'a Change) -> Self {
        match change {
            Change::Frame { thing, frame } => Self::Frame {
                thing: thing.0,
                frame: KeptFrame::of(frame),
            },
            Change::Tail { list, tail } => Self::Tail {
                list: list.0,
                tail: text(tail),
            },
            Change::Parts {
                thing,
                at,
                take,
                put,
            } => Self::Parts {
                thing: thing.0,
                at: *at,
                take: *take,
                put: put.iter().map(KeptPart::of).collect(),
            },
            Change::Unlink { thing } => Self::Unlink { thing: thing.0 },
            Change::Link {
                thing,
                list,
                before,
            } => Self::Link {
                thing: thing.0,
                list: list.0,
                before: before.map(|before| before.0),
            },
            Change::Mark(mark) => Self::Mark(*mark),
        }
    }

    fn open(&self) -> Result<Change, Damaged> {
        Ok(match self {
            Self::Frame { thing, frame } => Change::Frame {
                thing: ThingId(*thing),
                frame: frame.open()?,
            },
            Self::Tail { list, tail } => Change::Tail {
                list: ListId(*list),
                tail: trivia(tail)?,
            },
            Self::Parts {
                thing,
                at,
                take,
                put,
            } => Change::Parts {
                thing: ThingId(*thing),
                at: *at,
                take: *take,
                put: put.iter().map(KeptPart::open).collect::<Result<_, _>>()?,
            },
            Self::Unlink { thing } => Change::Unlink {
                thing: ThingId(*thing),
            },
            Self::Link {
                thing,
                list,
                before,
            } => Change::Link {
                thing: ThingId(*thing),
                list: ListId(*list),
                before: before.map(ThingId),
            },
            Self::Mark(mark) => Change::Mark(*mark),
        })
    }
}

impl<'a> KeptStep<'a> {
    fn of(step: &'a Step) -> Self {
        let words = |words: &'a Option<Foreign<String>>| {
            words
                .as_ref()
                .map(|words| Cow::Borrowed(words.raw().as_str()))
        };

        Self {
            id: step.id.0,
            name: Cow::Borrowed(step.name.id()),
            author: KeptAuthor::of(&step.author),
            things: step.things.iter().map(|thing| thing.0).collect(),
            count: step.count,
            subject: words(&step.subject),
            detail: words(&step.detail),
            changes: step.changes.iter().map(KeptChange::of).collect(),
            start: step.start.as_deref().map(KeptStart::of),
            file_had: step.file_had.map(|step| step.0),
        }
    }

    fn open(&self) -> Result<Step, Damaged> {
        let words = |words: &Option<Cow<'_, str>>| words.as_deref().map(Foreign::from);
        let changes = self.changes.iter().map(KeptChange::open);

        Ok(Step::kept(
            StepId(self.id),
            CommandName::from_id(&self.name).unwrap_or(CommandName::Several),
            self.author.open(),
            (
                self.things.iter().map(|thing| ThingId(*thing)).collect(),
                self.count,
            ),
            (words(&self.subject), words(&self.detail)),
            changes.collect::<Result<_, _>>()?,
            (
                self.start.as_ref().map(KeptStart::open),
                self.file_had.map(StepId),
            ),
        ))
    }
}

impl<'a> KeptScene<'a> {
    pub(super) fn of(scene: &'a OpenScene, file: &'a str) -> Self {
        let tree = &scene.document.tree;
        // A gesture that goes on is over after a crash.
        let (things_aside, lists_aside) = scene.put_aside();
        let things = tree.things.iter();
        let things = things.filter(|(id, _)| !things_aside.contains(*id));
        let things = things.map(|(id, thing)| KeptThing {
            id: id.0,
            frame: KeptFrame::of(&thing.frame),
            parts: thing.parts.iter().map(KeptPart::of).collect(),
        });
        let lists = tree.lists.iter();
        let lists = lists.filter(|(id, _)| !lists_aside.contains(*id));
        let lists = lists.map(|(id, list)| KeptList {
            id: id.0,
            things: tree.children(*id).map(|thing| thing.0).collect(),
            tail: text(&list.tail),
        });
        let saving = scene.saving.iter().map(|save| {
            let others = save.others.map(|others| others.0);
            (save.moment.0, others, save.fingerprint.0)
        });
        Self {
            file: Cow::Borrowed(file),
            disk: scene.disk.map(|disk| disk.0),
            saved: scene.saved,
            forgot_unsaved: scene.forgot_unsaved,
            others_in_file: scene.others_in_file.map(|step| step.0),
            forgotten: scene.forgotten.0,
            next_step: scene.next_step,
            next: tree.next,
            mark: tree.mark,
            top: tree.top.0,
            things: things.collect(),
            lists: lists.collect(),
            start: scene.saved.is_none().then(|| KeptStart::of(&scene.start)),
            left_at: scene
                .left_at
                .as_ref()
                .map(|left| (KeptStart::of(&left.start), left.others.map(|step| step.0))),
            done: scene.done.iter().map(KeptStep::of).collect(),
            undone: scene.undone.iter().map(KeptStep::of).collect(),
            saving: saving.collect(),
            went_at: scene.went_at.map(|step| step.0),
        }
    }

    /// Puts the scene together again. The steps are not tried yet. Damaged ones are nothing.
    pub(super) fn open(&self) -> Result<(OpenScene, Option<Steps>), Damaged> {
        let tree = self.open_tree()?;
        let text = tree.write();
        let read = Document::read(&text).map_err(|_mistake| Damaged)?;
        if !has_same_shape(&tree, &read.tree) {
            return Err(Damaged);
        }
        let mut tree = tree;
        tree.learn_style(&text);
        tree.weight = tree.weigh_list(tree.top, 0);
        let mut scene = OpenScene::new("").map_err(|_mistake| Damaged)?;
        scene.document = Document { tree };
        scene.disk = self.disk.map(super::Fingerprint);
        scene.start = self.start.as_ref().map(KeptStart::open).unwrap_or_default();
        scene.left_at = self.left_at.as_ref().map(|(start, others)| BeforeFile {
            start: start.open(),
            others: others.map(StepId),
        });
        scene.next_step = self.next_step;
        scene.forgotten = StepId(self.forgotten);
        scene.forgot_unsaved = self.forgot_unsaved;
        scene.went_at = self.went_at.map(StepId);
        for (moment, others, fingerprint) in &self.saving {
            // Nobody tells any more whether it worked.
            scene.saving.push(super::Saved {
                moment: StepId(*moment),
                others: others.map(StepId),
                number: scene.next_save,
                fingerprint: super::Fingerprint(*fingerprint),
                start: Arc::clone(&scene.start),
            });
            scene.next_save = scene.next_save.saturating_add(1);
        }
        let open = |steps: &[KeptStep<'_>]| -> Result<Vec<Step>, Damaged> {
            steps.iter().map(KeptStep::open).collect()
        };
        // Without its steps a scene is still worth having.
        let steps = match (open(&self.done), open(&self.undone)) {
            (Ok(done), Ok(undone)) if self.has_right_steps() => Some(Steps {
                done,
                undone,
                leads_to_start: self.start.is_none(),
            }),
            _ => None,
        };
        let has_it = |others: &u64| self.done.iter().any(|step| step.id == *others);
        let others = self.others_in_file;
        let others = others.filter(|others| steps.is_some() || !has_it(others));
        scene.others_in_file = others.map(StepId);
        let count = self.done.len().saturating_add(self.undone.len());
        scene.saved = self.saved.filter(|saved| *saved <= count);
        Ok((scene, steps))
    }

    /// Whether every step has a number of its own that is no longer free.
    fn has_right_steps(&self) -> bool {
        let steps = self.done.iter().chain(self.undone.iter().rev());
        let mut last = self.forgotten;
        steps.map(|step| step.id).all(|id| {
            let is_right = id > last && id < self.next_step;
            last = id;
            is_right
        })
    }

    fn open_tree(&self) -> Result<Tree, Damaged> {
        let is_known = |id: u64| if id < self.next { Ok(id) } else { Err(Damaged) };
        let mut tree = Tree {
            mark: self.mark,
            things: BTreeMap::new(),
            lists: BTreeMap::new(),
            top: ListId(self.top),
            next: self.next,
            weight: Weight::default(),
            unit: String::new(),
            newline: "\n",
            known: None,
        };
        for kept in &self.things {
            let parts = kept.parts.iter().map(KeptPart::open);
            let thing = Thing {
                frame: kept.frame.open()?,
                parts: parts.collect::<Result<_, _>>()?,
                ..Thing::default()
            };
            let id = ThingId(is_known(kept.id)?);
            if tree.things.insert(id, thing).is_some() {
                return Err(Damaged);
            }
        }
        for kept in &self.lists {
            let id = ListId(is_known(kept.id)?);
            let is_thing = tree.things.contains_key(&ThingId(kept.id));
            let list = List {
                owner: None,
                first: kept.things.first().copied().map(ThingId),
                last: kept.things.last().copied().map(ThingId),
                tail: trivia(&kept.tail)?,
            };
            if is_thing || tree.lists.insert(id, list).is_some() {
                return Err(Damaged);
            }
            let mut before = None;
            let mut after = kept.things.iter().skip(1).copied().map(ThingId);
            for thing in kept.things.iter().copied().map(ThingId) {
                let found = tree.things.get_mut(&thing).ok_or(Damaged)?;
                if found.list.is_some() {
                    return Err(Damaged);
                }
                (found.list, found.before, found.after) = (Some(id), before, after.next());
                before = Some(thing);
            }
        }
        let owners: Vec<(ThingId, ListId)> = tree
            .things
            .iter()
            .flat_map(|(id, thing)| {
                let lists = thing.parts.iter().filter_map(Part::list);
                lists.map(|list| (*id, list))
            })
            .collect();
        for (thing, list) in owners {
            let found = tree.lists.get_mut(&list).ok_or(Damaged)?;
            if found.owner.is_some() || list == tree.top {
                return Err(Damaged);
            }
            found.owner = Some(thing);
        }
        if !tree.lists.contains_key(&tree.top) || has_circle(&tree) {
            return Err(Damaged);
        }
        Ok(tree)
    }
}

/// Whether a thing is inside itself. Then nothing would end.
fn has_circle(tree: &Tree) -> bool {
    let loose_things = tree.things.iter().filter(|(_, thing)| thing.list.is_none());
    let mut waiting: Vec<ThingId> = loose_things.map(|(id, _)| *id).collect();
    let loose_lists = tree.lists.iter().filter(|(_, list)| list.owner.is_none());
    waiting.extend(loose_lists.flat_map(|(id, _)| tree.children(*id)));
    // Each thing has one place, so going down from the loose ones meets everything once.
    let mut met = 0_usize;
    while let Some(id) = waiting.pop() {
        met = met.saturating_add(1);
        let parts = tree.things.get(&id).map_or(&[][..], |thing| &thing.parts);
        for list in parts.iter().filter_map(Part::list) {
            waiting.extend(tree.children(list));
        }
    }
    met != tree.things.len()
}

/// Whether two trees have the same things with the same parts.
fn has_same_shape(one: &Tree, other: &Tree) -> bool {
    let (things, others) = (one.all_of(one.top), other.all_of(other.top));
    let parts = |tree: &Tree, id: ThingId| -> Vec<String> {
        let thing = tree.things.get(&id);
        let parts = thing.map(|thing| thing.parts.iter()).into_iter().flatten();
        parts.map(|part| part.core().to_owned()).collect()
    };
    let depth = |tree: &Tree, id: ThingId| tree.above(id).count();
    let mut pairs = things.iter().zip(&others);
    things.len() == others.len()
        && pairs.all(|(thing, same)| {
            parts(one, *thing) == parts(other, *same) && depth(one, *thing) == depth(other, *same)
        })
        && things.iter().collect::<BTreeSet<_>>().len() == things.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::{Command, Edit};
    use crate::file::Recovery;

    /// A scene with an edit that the file does not have must not look saved.
    #[test]
    fn a_scene_without_its_steps_is_unsaved() {
        let mut scene = OpenScene::from_file("#A B(1)\n").unwrap();
        let things = scene.document().all_things();
        let edit = Edit::Remove { things };
        scene
            .run(&Command::new(Author::Person, vec![edit]))
            .unwrap();
        let mut kept = KeptScene::of(&scene, "a.bsn");
        // No step can have this number.
        kept.next_step = 0;
        let back = Recovery::open(&Recovery::pack(&kept)).unwrap();
        assert!(back.lost_steps);
        assert_eq!(back.scene.document().write(), scene.document().write());
        assert_eq!(back.scene.steps().count(), 0);
        assert!(back.scene.has_unsaved_edits());
        assert!(back.scene.unsaved_edits().and_older);
    }
}
