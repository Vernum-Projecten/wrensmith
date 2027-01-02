// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a person does right behind a click in the 3D view, until the engine says what that click chose.
//!
//! Only then it is clear what Delete is for. So the commands wait in one short row, and then all go to the desk, which
//! keeps their order. Mostly the row is empty, and a command goes at once.

use std::collections::{BTreeSet, VecDeque};
use std::time::Duration;

use async_channel::{Receiver, Sender};
use gpui_kit::{App, AsyncApp, Context, Entity, FutureExt, WeakEntity, Window};
use wrensmith_link::message::{PathInProject, ReadSelection, ThingNumber};

use super::Engine;
use crate::language::Text;
use crate::scenes::open::OpenScenes;
use crate::scenes::reasons::{self, CLICK_UNCLEAR, TOO_SLOW};

/// How long the engine has for a click. After that nobody knows what it chose.
const LIMIT: Duration = Duration::from_secs(2);

type Does = Box<dyn FnOnce(&mut App)>;

/// The scene that did not get a change.
type Lost = (Entity<OpenScenes>, PathInProject);

#[derive(Default)]
pub(super) struct Row {
    waits: VecDeque<Waiting>,
    clicks: u64,
    /// The scenes in which nobody knows what the last click chose.
    unclear: BTreeSet<PathInProject>,
    /// A command did nothing because of that, and what stands behind it does nothing either.
    is_refused: bool,
    /// The row goes on now, or waits for what its last command changes.
    is_going: bool,
    /// Each ends when something is done that the next command can need.
    holds: Vec<Receiver<()>>,
}

enum Waiting {
    Click {
        number: u64,
        scene: PathInProject,
        answer: Option<Answer>,
    },
    Command {
        needs: Needs,
        does: Does,
    },
}

enum Answer {
    Chose(Vec<ThingNumber>),
    Unclear,
}

/// What a command needs of those before it, and the scene that it is for.
pub(crate) enum Needs {
    /// It always runs, such as a save.
    Nothing,
    /// It does not run behind one that did nothing. Undo would take back something older then.
    TheOneBefore(PathInProject),
    /// It also needs what a copy brings into the clipboard, when one is on its way.
    TheText(PathInProject),
    /// It also needs to know what is chosen in this scene.
    Choice(PathInProject),
    /// The same for what changes nothing in the scene, such as a copy, so nothing is lost without it.
    Look(PathInProject),
}

impl Needs {
    /// Returns the scene that misses a change when the command does not run.
    const fn changes(&self) -> Option<&PathInProject> {
        match self {
            Self::Nothing | Self::Look(_) => None,
            Self::TheOneBefore(scene) | Self::TheText(scene) | Self::Choice(scene) => Some(scene),
        }
    }
}

impl Engine {
    /// Whether a click has no answer yet, so nobody knows what will be chosen and what there is to undo.
    pub(crate) fn is_waiting(&self) -> bool {
        self.row.is_going || !self.row.waits.is_empty()
    }

    /// Whether something can be chosen in a scene that is not known here. The keys for it count then, and wait or say
    /// why they do nothing.
    pub(crate) fn can_be_chosen(&self, scene: &PathInProject) -> bool {
        self.is_waiting() || self.row.unclear.contains(scene)
    }

    /// Notes that nobody knows what a click chose.
    pub(crate) fn click_is_lost(&mut self, scene: PathInProject, cx: &mut Context<Self>) {
        self.row.unclear.insert(scene);
        cx.notify();
    }

    /// Lets what stands in the row wait until the sender is dropped, two seconds at most.
    pub(crate) fn hold_the_row(&mut self) -> Sender<()> {
        let (until, ends) = async_channel::bounded(1);
        self.row.holds.retain(|it| !it.is_closed());
        self.row.holds.push(ends);
        until
    }

    /// Asks what a click chose, right behind the click itself. Call it when the left button went up in the view.
    pub(crate) fn click_goes(&mut self, scene: &PathInProject, cx: &mut Context<Self>) {
        let Some(link) = self.link() else {
            return;
        };
        self.row.clicks = self.row.clicks.wrapping_add(1);
        let number = self.row.clicks;
        self.row.waits.push_back(Waiting::Click {
            number,
            scene: scene.clone(),
            answer: None,
        });
        // The commands for things count from now on, also when nothing was chosen before.
        cx.notify();
        let scene = scene.clone();
        let chosen = link.ask(ReadSelection { scene }, LIMIT);
        cx.spawn(async move |this, cx| {
            let chosen = chosen.await;
            let chosen = chosen.map_or(Answer::Unclear, |it| Answer::Chose(it.things));
            // Fails when the window closed in the meantime.
            drop(this.update(cx, |this, _| this.row.hears(number, chosen)));
            go_on(&this, cx).await;
        })
        .detach();
    }

    /// Notes that somebody chose something in a scene, so it is clear again.
    pub(super) fn is_clear_again(&mut self, scene: &PathInProject) {
        self.row.unclear.remove(scene);
    }

    /// Returns what goes next, or nothing while a click has no answer.
    fn next_in_row(&mut self, cx: &mut Context<Self>) -> Option<Does> {
        if let Some(Waiting::Click { answer: None, .. }) = self.row.waits.front() {
            self.row.is_going = false;
            return None;
        }
        let Some(next) = self.row.waits.pop_front() else {
            (self.row.is_refused, self.row.is_going) = (false, false);
            cx.notify();
            return None;
        };
        let (needs, does) = match next {
            Waiting::Click { scene, answer, .. } => {
                if let Some(Answer::Chose(things)) = answer {
                    // The person began anew, so what stands behind it counts.
                    self.row.is_refused = false;
                    self.hear_of_a_click(scene, things, cx);
                } else {
                    self.row.unclear.insert(scene);
                }
                return Some(Box::new(|_| {}));
            }
            Waiting::Command { needs, does } => (needs, does),
        };
        let runs = match needs {
            Needs::Nothing => true,
            _ if self.row.is_refused => false,
            Needs::TheOneBefore(_) | Needs::TheText(_) => true,
            Needs::Choice(_) | Needs::Look(_) => {
                if self.row.is_unclear_for(&needs) {
                    self.row.is_refused = true;
                    let lost = self.lost(needs.changes());
                    return Some(Box::new(move |cx| say(lost, CLICK_UNCLEAR, cx)));
                }
                true
            }
        };
        if runs {
            return Some(does);
        }
        // The corner says already why the one before did nothing. What stood behind it is lost too.
        let lost = self.lost(needs.changes());
        Some(Box::new(move |cx| note(lost, TOO_SLOW, cx)))
    }
}

impl Engine {
    /// Nobody knows what the next key is for, such as Delete behind a copy that is not there yet.
    fn hold_took_too_long(&mut self, cx: &mut Context<Self>) {
        let is_for_it = |it: &Waiting| matches!(it, Waiting::Command { needs, .. } if !matches!(needs, Needs::Nothing));
        if self.row.waits.iter().any(is_for_it) && !self.row.is_refused {
            self.row.is_refused = true;
            // Each of them notes by itself what is lost, when it is its turn.
            cx.defer(|cx| say(None, TOO_SLOW, cx));
        }
    }

    /// The person can be in another scene when a command of this one does not run.
    fn lost(&self, scene: Option<&PathInProject>) -> Option<Lost> {
        Some((self.scenes().clone(), scene?.clone()))
    }
}

impl Row {
    /// Whether a command has to wait, also when no click does.
    fn holds(&self, needs: &Needs) -> bool {
        let needs_an_answer =
            matches!(needs, Needs::TheText(_) | Needs::Choice(_) | Needs::Look(_));
        needs_an_answer && self.holds.iter().any(|it| !it.is_closed())
    }

    fn is_unclear_for(&self, needs: &Needs) -> bool {
        matches!(needs, Needs::Choice(scene) | Needs::Look(scene) if self.unclear.contains(scene))
    }

    fn hears(&mut self, click: u64, chosen: Answer) {
        let found = self.waits.iter_mut().find_map(|it| match it {
            Waiting::Click { number, answer, .. } if *number == click => Some(answer),
            _ => None,
        });
        if let Some(answer) = found {
            *answer = Some(chosen);
        }
    }
}

/// Lets everything go that waits for no click any more. What one changes is known everywhere before the next one goes.
async fn go_on(engine: &WeakEntity<Engine>, cx: &mut AsyncApp) {
    let begins = engine.update(cx, |engine, _| {
        !std::mem::replace(&mut engine.row.is_going, true)
    });
    if !begins.unwrap_or(false) {
        return;
    }
    let clock = cx.background_executor().clone();
    let mut late = Vec::new();
    loop {
        let holds = engine.update(cx, |engine, _| std::mem::take(&mut engine.row.holds));
        for one in holds.unwrap_or_default() {
            // Nobody sends anything, so this is the end.
            if one.recv().with_timeout(LIMIT, &clock).await.is_err() {
                // Fails when the window closed in the meantime.
                drop(engine.update(cx, Engine::hold_took_too_long));
                late.push(one);
            }
        }
        let Ok(Some(does)) = engine.update(cx, Engine::next_in_row) else {
            // Until its answer is here, the next key waits for it too.
            drop(engine.update(cx, |engine, _| engine.row.holds.append(&mut late)));
            return;
        };
        cx.update(does);
    }
}

/// Says why a command did nothing, and takes along what stands behind it.
pub(crate) fn refuse(engine: &Entity<Engine>, scene: &PathInProject, why: Text, cx: &mut App) {
    engine.update(cx, |engine, _| engine.row.is_refused = engine.row.is_going);
    let lost = engine.read(cx).lost(Some(scene));
    say(lost, why, cx);
}

fn refuse_unclear(engine: &Entity<Engine>, needs: &Needs, cx: &mut App) {
    if let Some(scene) = needs.changes() {
        refuse(engine, scene, CLICK_UNCLEAR, cx);
    } else {
        say(None, CLICK_UNCLEAR, cx);
    }
}

/// Says it in the corner. With a scene it is a change that is lost, and the question says it too when something closes.
fn say(lost: Option<Lost>, why: Text, cx: &mut App) {
    note(lost, why, cx);
    reasons::say_not_changed(why.into(), cx);
}

fn note(lost: Option<Lost>, why: Text, cx: &mut App) {
    if let Some((scenes, scene)) = lost {
        let why = reasons::in_the_question(&why.into());
        scenes.update(cx, |scenes, _| scenes.did_not_take(scene, why));
    }
}

/// Does something behind the clicks that have no answer yet, which is mostly at once.
pub(crate) fn in_order(
    engine: &Entity<Engine>,
    needs: Needs,
    cx: &mut App,
    does: impl FnOnce(&mut App) + 'static,
) {
    let now = engine.read(cx);
    let begins = !now.is_waiting();
    if begins && !now.row.holds(&needs) {
        let is_unclear = now.row.is_unclear_for(&needs);
        return if is_unclear {
            refuse_unclear(engine, &needs, cx);
        } else {
            does(cx);
        };
    }
    engine.update(cx, |engine, cx| {
        let does = Box::new(does);
        engine.row.waits.push_back(Waiting::Command { needs, does });
        if begins {
            cx.spawn(async move |this, cx| go_on(&this, cx).await)
                .detach();
        }
    });
}

/// Does the same with the window in which the person is.
pub(crate) fn in_order_with(
    engine: &Entity<Engine>,
    needs: Needs,
    window: &mut Window,
    cx: &mut App,
    does: impl FnOnce(&mut Window, &mut App) + 'static,
) {
    let now = engine.read(cx);
    if !now.is_waiting() && !now.row.holds(&needs) {
        let is_unclear = now.row.is_unclear_for(&needs);
        return if is_unclear {
            refuse_unclear(engine, &needs, cx);
        } else {
            does(window, cx);
        };
    }
    let own = window.window_handle();
    in_order(engine, needs, cx, move |cx| {
        // Fails when the window closed in the meantime.
        drop(own.update(cx, |_, window, cx| does(window, cx)));
    });
}

/// Ends when everything in the row went to the desk.
pub(crate) fn when_all_went(engine: &Entity<Engine>, cx: &mut App) -> Receiver<()> {
    let (tells, hears) = async_channel::bounded(1);
    in_order(engine, Needs::Nothing, cx, move |_| drop(tells));
    hears
}

#[cfg(test)]
mod tests {
    use gpui_kit::{AppContext, TestAppContext};
    use wrensmith_project::ProjectRoot;

    use super::*;
    use crate::project::Project;
    use crate::scenes::open::tests::path;

    /// A code file or another scene can be in front when the row gives up.
    #[gpui_kit::test]
    fn what_does_not_run_is_noted_for_its_own_scene(cx: &mut TestAppContext) {
        let folder = tempfile::tempdir().unwrap();
        cx.update(crate::start);
        let root = ProjectRoot::open(folder.path()).unwrap();
        let project = cx.update(|cx| cx.new(|cx| Project::new(root, cx)));
        let engine = project.read_with(cx, |project, _| project.engine().clone());
        let until = engine.update(cx, |engine, _| engine.hold_the_row());
        cx.update(|cx| {
            for needs in [
                Needs::Choice(path("a.bsn")),
                Needs::Look(path("b.bsn")),
                Needs::TheOneBefore(path("c.bsn")),
                Needs::TheText(path("d.bsn")),
            ] {
                in_order(&engine, needs, cx, |_| panic!("it ran"));
            }
        });
        cx.executor().advance_clock(LIMIT);
        cx.run_until_parked();
        drop(until);
        let scenes = engine.read_with(cx, |engine, _| engine.scenes().clone());
        scenes.read_with(cx, |scenes, _| {
            let noted: Vec<_> = scenes.not_taken_in().cloned().collect();
            assert_eq!(noted, ["a.bsn", "c.bsn", "d.bsn"].map(path));
        });
    }
}
