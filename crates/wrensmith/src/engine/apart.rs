// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a person hid or locked in a scene while they work.
//!
//! The scene and its list of undo have nothing of it. It stays while the engine starts again, and the data folder of the
//! app keeps it for the next time. A thing is found again by its place and its name at each level, and one
//! without a name by its first part. When these do not fit any more, it shows and can be clicked. When another program
//! changed the file while the app was closed, two things of one name can have changed places, and then the other one is
//! hidden. Its eye shows that.

use std::collections::{BTreeSet, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use gpui_kit::{App, AppContext as _, Context};
use wrensmith_link::app::Engine as Link;
use wrensmith_link::message::{
    HideAndLock, PathInProject, ReadTree, SceneText, ThingInTree, ThingNumber,
};
use wrensmith_project::scenes::{HiddenOrLocked, SceneFile, WayToThing};

use super::Engine;
use super::running::{ANSWERS, Has, Stage};
use crate::saving::Inbox;
use crate::scenes::open::Opened;
use crate::{tasks, tools};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Apart {
    Hidden,
    Locked,
}

/// What is hidden or locked in one scene. Some of these things can be gone, and undo brings them back.
#[derive(Debug, Default)]
pub(super) struct OfScene {
    hidden: BTreeSet<ThingNumber>,
    locked: BTreeSet<ThingNumber>,
    /// What they hide and lock, with everything inside them.
    all_hidden: BTreeSet<ThingNumber>,
    all_locked: BTreeSet<ThingNumber>,
    /// The things with something hidden inside them.
    around_hidden: BTreeSet<ThingNumber>,
    groups: Vec<Taken>,
    /// Whether nothing at all shows.
    is_empty: bool,
    /// The revision of the scene for which the ways to them were found.
    revision: Option<u64>,
}

/// A group that a person took apart. Its things are hidden and locked as it was, as long as it is gone.
#[derive(Debug)]
struct Taken {
    group: ThingNumber,
    things: Vec<ThingNumber>,
    is_gone: bool,
    /// What they got from it, and did not have before.
    hidden: Vec<ThingNumber>,
    locked: Vec<ThingNumber>,
}

impl Taken {
    fn new(tree: &[ThingInTree], group: ThingNumber) -> Self {
        let mut rows = tree.iter().skip_while(|row| row.info.thing != group);
        let depth = rows.next().map_or(0, |row| row.depth);
        let inside = rows.take_while(|row| row.depth > depth);
        let things = inside.filter(|row| row.depth == depth.saturating_add(1));
        Self {
            group,
            things: things.map(|row| row.info.thing).collect(),
            is_gone: false,
            hidden: Vec::new(),
            locked: Vec::new(),
        }
    }
}

/// What to do once the tree of the scene is here.
enum Work {
    Find,
    Turn(Vec<ThingNumber>, Apart),
    TurnOne(ThingNumber, Apart),
    /// This group is about to be taken apart.
    TakeApart(ThingNumber),
    ShowAll,
    Keep,
}

struct Change {
    game: PathBuf,
    scene: PathInProject,
    things: HiddenOrLocked,
}

/// What still has to be saved, in the order in which it happened.
pub(super) struct Unsaved(Arc<Inbox<Change>>);

impl Unsaved {
    pub(super) fn new() -> Self {
        Self(Arc::new(Inbox::new()))
    }

    fn save(&self, change: Change, cx: &mut App) {
        let Some(folders) = tools::folders(cx) else {
            return;
        };
        self.0.add(change);
        let wanted = Arc::clone(&self.0);
        let work = cx.background_spawn(async move {
            let file = SceneFile::new(&folders);
            wanted.empty(|changes| {
                for Change {
                    game,
                    scene,
                    things,
                } in changes
                {
                    let saved = file.keep_hidden_or_locked(&game, scene.as_str(), &things);
                    // The next start then shows everything, and nothing of the scene is lost.
                    if saved.is_err() {
                        tracing::warn!("what is hidden or locked was not saved");
                    }
                }
            });
        });
        tasks::keep(work, cx);
    }
}

impl OfScene {
    const fn of(&self, how: Apart) -> &BTreeSet<ThingNumber> {
        match how {
            Apart::Hidden => &self.hidden,
            Apart::Locked => &self.locked,
        }
    }

    const fn of_mut(&mut self, how: Apart) -> &mut BTreeSet<ThingNumber> {
        match how {
            Apart::Hidden => &mut self.hidden,
            Apart::Locked => &mut self.locked,
        }
    }

    /// Hides or locks these things, or takes that back when all of them are so already.
    fn turn(&mut self, tree: &[ThingInTree], things: &[ThingNumber], how: Apart) {
        let named = self.of_mut(how);
        let (mut ways, mut way) = (Vec::new(), Vec::new());
        for row in tree {
            way.truncate(depth(row));
            way.push(row.info.thing);
            if things.contains(&row.info.thing) {
                ways.push(way.clone());
            }
        }
        let is_so = |way: &Vec<ThingNumber>| way.iter().any(|thing| named.contains(thing));
        if ways.iter().all(is_so) {
            // What a thing is in can be the one that hides it.
            for thing in ways.into_iter().flatten() {
                named.remove(&thing);
            }
        } else {
            named.extend(things);
        }
    }

    /// Gives the marks of a group to its things when it went, and takes them back when undo brings it back. Returns
    /// whether something changed.
    fn hand_on(&mut self, tree: &[ThingInTree]) -> bool {
        let mut is_changed = false;
        for taken in &mut self.groups {
            let is_gone = !tree.iter().any(|row| row.info.thing == taken.group);
            if is_gone == taken.is_gone {
                continue;
            }
            taken.is_gone = is_gone;
            for (named, given) in [
                (&mut self.hidden, &mut taken.hidden),
                (&mut self.locked, &mut taken.locked),
            ] {
                if !is_gone {
                    is_changed |= !given.is_empty();
                    for thing in given.drain(..) {
                        named.remove(&thing);
                    }
                } else if named.contains(&taken.group) {
                    let new = taken.things.iter().copied();
                    given.extend(new.filter(|thing| named.insert(*thing)));
                    is_changed |= !given.is_empty();
                }
            }
        }
        is_changed
    }

    fn find(&mut self, tree: &[ThingInTree], kept: &HiddenOrLocked) {
        let (hidden, locked): (HashSet<_>, HashSet<_>) =
            (kept.hidden.iter().collect(), kept.locked.iter().collect());
        for_each_way(tree, |thing, way| {
            if hidden.contains(way) {
                self.hidden.insert(thing);
            }
            if locked.contains(way) {
                self.locked.insert(thing);
            }
        });
    }

    /// Notes what is in what now, and returns the ways to keep.
    fn look(&mut self, tree: &[ThingInTree]) -> HiddenOrLocked {
        let mut now = HiddenOrLocked::default();
        self.around_hidden.clear();
        let mut around = Vec::new();
        for row in tree {
            around.truncate(depth(row));
            if self.hidden.contains(&row.info.thing) {
                self.around_hidden.extend(&around);
            }
            around.push(row.info.thing);
        }
        for_each_way(tree, |thing, way| {
            if self.hidden.contains(&thing) {
                now.hidden.push(way.clone());
            }
            if self.locked.contains(&thing) {
                now.locked.push(way.clone());
            }
        });
        self.all_hidden = with_inside(tree, &self.hidden);
        self.all_locked = with_inside(tree, &self.locked);
        let mut outer = tree.iter().filter(|row| row.depth == 0);
        self.is_empty =
            !tree.is_empty() && outer.all(|row| self.all_hidden.contains(&row.info.thing));
        now
    }
}

/// Returns these things with everything inside them.
fn with_inside(tree: &[ThingInTree], things: &BTreeSet<ThingNumber>) -> BTreeSet<ThingNumber> {
    let mut around = None;
    let all = tree.iter().filter(|row| {
        around = around.filter(|around| row.depth > *around);
        if things.contains(&row.info.thing) {
            around = around.or(Some(row.depth));
        }
        around.is_some()
    });
    all.map(|row| row.info.thing).collect()
}

fn depth(row: &ThingInTree) -> usize {
    usize::try_from(row.depth).unwrap_or(usize::MAX)
}

/// Goes through a tree with the way to each thing.
fn for_each_way(tree: &[ThingInTree], mut does: impl FnMut(ThingNumber, &WayToThing)) {
    let mut way = WayToThing::new();
    for row in tree {
        let name = row.info.name.as_ref().or(row.info.parts.first());
        let name = name.map_or("", SceneText::as_str);
        way.truncate(depth(row).saturating_add(1));
        if way.len() > depth(row)
            && let Some((before, last)) = way.last_mut()
        {
            *before = before.saturating_add(1);
            name.clone_into(last);
        } else {
            way.push((0, name.to_owned()));
        }
        does(row.info.thing, &way);
    }
}

impl Engine {
    /// Whether a person hid or locked this very thing. It can also be inside another one.
    pub(crate) fn is_apart(&self, scene: &PathInProject, thing: ThingNumber, how: Apart) -> bool {
        let of_scene = self.apart.get(scene);
        of_scene.is_some_and(|it| it.of(how).contains(&thing))
    }

    /// Returns the things that a person hid and locked themselves.
    pub(crate) fn all_apart(&self, scene: &PathInProject) -> [BTreeSet<ThingNumber>; 2] {
        let of_scene = self.apart.get(scene);
        of_scene.map_or_else(Default::default, |it| {
            [it.hidden.clone(), it.locked.clone()]
        })
    }

    /// Whether one of these things is hidden or locked, also because of what it is in.
    pub(crate) fn has_one_apart(
        &self,
        scene: &PathInProject,
        things: &[ThingNumber],
        how: Apart,
    ) -> bool {
        let of_scene = self.apart.get(scene);
        of_scene.is_some_and(|it| {
            let all = match how {
                Apart::Hidden => &it.all_hidden,
                Apart::Locked => &it.all_locked,
            };
            things.iter().any(|thing| all.contains(thing))
        })
    }

    /// Whether something hidden is in one of these things, which shows itself.
    pub(crate) fn has_hidden_inside(&self, scene: &PathInProject, things: &[ThingNumber]) -> bool {
        self.apart.get(scene).is_some_and(|it| {
            let is_around =
                |thing| it.around_hidden.contains(thing) && !it.all_hidden.contains(thing);
            things.iter().any(is_around)
        })
    }

    /// Whether the picture of a scene is empty because a person hid everything.
    pub(crate) fn is_all_hidden(&self, scene: &PathInProject) -> bool {
        self.apart.get(scene).is_some_and(|it| it.is_empty)
    }

    pub(crate) fn show_all(&self, scene: &PathInProject, cx: &Context<Self>) {
        self.work_on_apart(scene, Work::ShowAll, cx);
    }

    /// Hides or locks a thing itself, or takes that back. What it is in stays as it is.
    pub(crate) fn turn_one_apart(
        &self,
        scene: &PathInProject,
        thing: ThingNumber,
        how: Apart,
        cx: &Context<Self>,
    ) {
        // In the first moment nobody knows yet what was hidden before.
        if self.apart.contains_key(scene) {
            self.work_on_apart(scene, Work::TurnOne(thing, how), cx);
        }
    }

    /// Notes what is in a group. Ask it right before the group is taken apart.
    pub(crate) fn is_taken_apart(
        &self,
        scene: &PathInProject,
        group: ThingNumber,
        cx: &Context<Self>,
    ) {
        if self.apart.contains_key(scene) {
            self.work_on_apart(scene, Work::TakeApart(group), cx);
        }
    }

    /// Hides or locks things, or takes that back when all of them are so already.
    pub(crate) fn turn_apart(
        &self,
        scene: &PathInProject,
        things: Vec<ThingNumber>,
        how: Apart,
        cx: &Context<Self>,
    ) {
        // In the first moment nobody knows yet what was hidden before.
        if self.apart.contains_key(scene) {
            self.work_on_apart(scene, Work::Turn(things, how), cx);
        }
    }

    /// Finds what was hidden or locked in a scene the last time. Returns whether that is known, so that the engine can
    /// draw the scene and nobody sees for a moment what is hidden.
    pub(super) fn find_apart(&mut self, scene: &PathInProject, cx: &Context<Self>) -> bool {
        let opened = self.scenes.read(cx).get(scene);
        if self.apart.contains_key(scene) {
            return true;
        }
        if !self.knows_left_closed || !matches!(opened, Some(Opened::IsOpen(_))) {
            return false;
        }
        if self.kept_apart.contains_key(scene) && self.work_on_apart(scene, Work::Find, cx) {
            return false;
        }
        self.apart.insert(scene.clone(), OfScene::default());
        true
    }

    /// Whether the engine has to wait with a scene, because it is not known yet which things in it are hidden.
    pub(super) fn has_to_find_apart(&self, scene: &PathInProject) -> bool {
        !self.apart.contains_key(scene) && self.kept_apart.contains_key(scene)
    }

    /// Keeps the new places of what is hidden or locked after an edit.
    pub(super) fn follow_apart(&mut self, cx: &Context<Self>) {
        // The desk counts the things of a scene anew when it opens again, so the old numbers are for others then.
        let scenes = self.scenes.read(cx);
        let is_open = |scene: &PathInProject| matches!(scenes.get(scene), Some(Opened::IsOpen(_)));
        self.apart.retain(|scene, _| is_open(scene));
        // An edit empties the list, and undoing that edit does not fill it again.
        self.lost.retain(|scene, all| match scenes.get(scene) {
            Some(Opened::IsOpen(state)) => all.last().is_some_and(|last| last.step == state.undo),
            _ => false,
        });
        let mut changed = Vec::new();
        for (scene, of_scene) in &mut self.apart {
            let opened = self.scenes.read(cx).get(scene);
            if let Some(Opened::IsOpen(state)) = opened
                && of_scene.revision != Some(state.revision)
            {
                of_scene.revision = Some(state.revision);
                if !of_scene.hidden.is_empty() || !of_scene.locked.is_empty() {
                    changed.push(scene.clone());
                }
            }
        }
        for scene in changed {
            self.work_on_apart(&scene, Work::Keep, cx);
        }
    }

    /// Does something with the tree of a scene as it is now. Returns whether it comes.
    fn work_on_apart(&self, scene: &PathInProject, work: Work, cx: &Context<Self>) -> bool {
        let question = ReadTree {
            scene: scene.clone(),
        };
        let Some(tree) = self.scenes.read(cx).ask(question) else {
            return false;
        };
        let scene = scene.clone();
        cx.spawn(async move |this, cx| {
            // A scene that closed meanwhile has no tree.
            let tree = tree.answer().await.unwrap_or_default();
            // Fails when the window closed in the meantime.
            drop(this.update(cx, |this, cx| this.take_apart(&scene, work, &tree, cx)));
        })
        .detach();
        true
    }

    fn take_apart(
        &mut self,
        scene: &PathInProject,
        work: Work,
        tree: &[ThingInTree],
        cx: &mut Context<Self>,
    ) {
        let opened = self.scenes.read(cx).get(scene);
        if !self.tabs.contains(scene) || !matches!(opened, Some(Opened::IsOpen(_))) {
            return;
        }
        let kept = self.kept_apart.get(scene).cloned().unwrap_or_default();
        let is_new = !self.apart.contains_key(scene);
        let of_scene = self.apart.entry(scene.clone()).or_default();
        if is_new {
            of_scene.find(tree, &kept);
        } else if matches!(work, Work::Find) {
            return;
        }
        let is_edit = matches!(work, Work::Keep);
        match work {
            Work::Turn(things, how) => of_scene.turn(tree, &things, how),
            Work::TurnOne(thing, how) => {
                let named = of_scene.of_mut(how);
                if !named.remove(&thing) {
                    named.insert(thing);
                }
            }
            Work::TakeApart(group) => of_scene.groups.push(Taken::new(tree, group)),
            Work::ShowAll => of_scene.hidden.clear(),
            Work::Find | Work::Keep => {}
        }
        let is_handed_on = of_scene.hand_on(tree);
        let was_empty = of_scene.is_empty;
        let things = of_scene.look(tree);
        let is_other = of_scene.is_empty != was_empty;
        if let Some(game) = self
            .game
            .as_ref()
            .filter(|_| things != kept && !tree.is_empty())
        {
            if things == HiddenOrLocked::default() {
                self.kept_apart.remove(scene);
            } else {
                self.kept_apart.insert(scene.clone(), things.clone());
            }
            let (game, scene) = (game.place.clone(), scene.clone());
            self.unsaved_apart.save(
                Change {
                    game,
                    scene,
                    things,
                },
                cx,
            );
        }
        if !is_edit || is_handed_on {
            match &self.stage {
                Stage::Runs(running) if running.has == Has::Scene => {
                    self.give_apart(scene, &running.link);
                }
                // An engine gets it with the scene.
                _ => self.draw(cx),
            }
        }
        if !is_edit || is_handed_on || is_other {
            cx.notify();
        }
    }

    /// Lets what is hidden, locked and selected go along with a scene that got another name. Its things keep their
    /// numbers.
    pub(crate) fn is_renamed(
        &mut self,
        from: &PathInProject,
        to: &PathInProject,
        cx: &mut Context<Self>,
    ) {
        if let Some(of_scene) = self.apart.remove(from) {
            self.apart.insert(to.clone(), of_scene);
        }
        if let Some(things) = self.selected.remove(from) {
            self.selected.insert(to.clone(), things);
        }
        // The desk tells what is wrong with it again, under the new name.
        self.of_scenes.forget(from);
        // An engine that starts later gets it with the scene.
        if let Stage::Runs(running) = &self.stage {
            self.give_apart(to, &running.link);
        }
        let things = self.kept_apart.remove(from);
        // A scene that had this name before can have left something.
        let of_another = self.kept_apart.remove(to);
        if things.is_none() && of_another.is_none() {
            return;
        }
        if let Some(things) = &things {
            self.kept_apart.insert(to.clone(), things.clone());
        }
        let Some(game) = self.game.as_ref().map(|game| game.place.clone()) else {
            return;
        };
        let moves = [(from, None), (to, things)];
        for (scene, things) in moves {
            let change = Change {
                game: game.clone(),
                scene: scene.clone(),
                things: things.unwrap_or_default(),
            };
            self.unsaved_apart.save(change, cx);
        }
    }

    /// Gives an engine what is hidden and locked in every scene.
    pub(super) fn give_all_apart(&self, link: &Link) {
        for scene in self.apart.keys() {
            self.give_apart(scene, link);
        }
    }

    fn give_apart(&self, scene: &PathInProject, link: &Link) {
        if let Some(of_scene) = self.apart.get(scene) {
            let question = HideAndLock {
                scene: scene.clone(),
                hidden: of_scene.hidden.iter().copied().collect(),
                locked: of_scene.locked.iter().copied().collect(),
            };
            link.ask(question, ANSWERS).let_go();
        }
    }
}
