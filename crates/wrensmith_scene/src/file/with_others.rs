// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Random work on a scene while another program writes its file, in any order.
//!
//! The file is a text in memory here. Each text knows which texts of the other program are in it. A save must never
//! replace one of them that the scene does not have, unless the person said so.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use proptest::prelude::*;

use super::{Fingerprint, Recovery, Saved, SceneName, ToSave};
use crate::command::{Author, Command, Edit, Gesture};
use crate::history::{OpenScene, ReadAgainError, StepId};
use crate::join::{Choice, Choices, Side};

#[derive(Clone, Copy, Debug)]
enum Action {
    /// Sets a new size, as a part of a gesture or by itself.
    Edit(Option<u64>),
    /// Takes a gesture back, as Escape does.
    CallOff(u64),
    Undo,
    Redo,
    /// The other program writes a text of its own.
    Outside,
    /// It puts an older file back.
    OlderFile(usize),
    Delete,
    /// The app looks at the file, as it does all the time.
    Look,
    UseTheFile,
    /// Takes the changes of both. Where they meet, the file counts.
    KeepBoth,
    SaveOver,
    /// A save begins. It writes later.
    Save,
    /// The oldest save writes, or is refused.
    Write,
    /// The scene hears that the oldest save worked.
    Hear,
    Crash,
}

fn action() -> impl Strategy<Value = Action> {
    prop_oneof![
        4 => prop::option::of(0_u64..2).prop_map(Action::Edit),
        3 => (0_u64..2).prop_map(Action::CallOff),
        6 => Just(Action::Undo),
        3 => Just(Action::Redo),
        3 => Just(Action::Outside),
        2 => (0_usize..4).prop_map(Action::OlderFile),
        1 => Just(Action::Delete),
        5 => Just(Action::Look),
        2 => Just(Action::UseTheFile),
        2 => Just(Action::KeepBoth),
        1 => Just(Action::SaveOver),
        4 => Just(Action::Save),
        5 => Just(Action::Write),
        4 => Just(Action::Hear),
        1 => Just(Action::Crash),
    ]
}

/// The texts of the other program.
type Work = BTreeSet<String>;

/// A save on its way.
struct Writes {
    save: ToSave,
    work: Work,
    steps: BTreeSet<StepId>,
    touched: usize,
    may_go: Work,
}

struct Desk {
    scene: OpenScene,
    file: Option<String>,
    /// What was taken from the other program in our save that wrote the file. Nothing when the other one touched the
    /// file since that save began.
    ours: Option<BTreeSet<StepId>>,
    /// How often somebody else touched the file, and how often the app saw it.
    touched: usize,
    /// What each text that was in the file has of the other program.
    has: BTreeMap<String, Work>,
    files: Vec<String>,
    /// What each step took from the file.
    taken: BTreeMap<StepId, Work>,
    /// What the person said that a save may take away. It is over when the app hears of that save.
    may_go: Work,
    saves: VecDeque<Writes>,
    written: VecDeque<Saved>,
    /// The newest size. Each one comes once, so a text tells where it is from.
    size: usize,
}

fn text(size: usize) -> String {
    format!("#A Size({size}) Tint(0)\n")
}

fn print(text: &str) -> Fingerprint {
    Fingerprint::of(text.as_bytes())
}

impl Desk {
    fn new() -> Self {
        let first = text(0);
        Self {
            scene: OpenScene::from_file(&first).unwrap(),
            file: Some(first.clone()),
            ours: None,
            touched: 0,
            has: BTreeMap::from([(first.clone(), Work::new())]),
            files: vec![first],
            taken: BTreeMap::new(),
            may_go: Work::new(),
            saves: VecDeque::new(),
            written: VecDeque::new(),
            size: 0,
        }
    }

    /// The steps of the scene now that took something from the other program.
    fn steps(&self) -> BTreeSet<StepId> {
        let steps = self.scene.steps().filter(|step| step.is_done);
        let steps = steps.map(|step| step.id);
        steps.filter(|step| self.taken.contains_key(step)).collect()
    }

    /// What the scene has of the other program now.
    fn work(&self) -> Work {
        let steps = self.steps().into_iter();
        steps.flat_map(|step| self.taken[&step].clone()).collect()
    }

    fn save(&mut self) -> Writes {
        Writes {
            work: self.work(),
            steps: self.steps(),
            touched: self.touched,
            may_go: self.may_go.clone(),
            save: self.scene.to_save(),
        }
    }

    fn put(&mut self, text: String, work: Work) {
        self.has.insert(text.clone(), work);
        self.files.push(text.clone());
        self.file = Some(text);
    }

    /// Reads the file again, and answers whether the person has to choose.
    fn look(&mut self) -> bool {
        let Some(file) = self.file.clone() else {
            // The desk tells it once too.
            if !self.scene.known().has(None) {
                self.scene.file_is_gone();
                self.touched += 1;
            }
            return false;
        };
        if self.scene.known().has(Some(print(&file))) {
            return false;
        }
        self.touched += 1;
        match self.scene.read_again(&file) {
            Ok(done) => {
                self.took(done.step, file);
                false
            }
            Err(ReadAgainError::InTheWay(_)) => {
                assert_ne!(self.ours, Some(self.steps()), "it asks about its own save");
                true
            }
            Err(error) => panic!("{error}"),
        }
    }

    fn took(&mut self, step: Option<StepId>, file: String) {
        if let Some(step) = step {
            let mut work = self.has.get(&file).unwrap().clone();
            work.insert(file);
            self.taken.insert(step, work);
        } else {
            // The scene has the same text, so a save of it takes nothing away.
            self.has.insert(file, self.work());
        }
    }

    fn write(&mut self, writes: Writes) {
        let Writes {
            save,
            work,
            steps,
            touched,
            may_go,
        } = writes;
        if !save.replaces.has(self.file.as_deref().map(print)) {
            return;
        }
        if let Some(file) = &self.file {
            let lost = self.has.get(file).unwrap().iter();
            let lost: Vec<&String> = lost
                .filter(|text| !work.contains(*text) && !may_go.contains(*text))
                .collect();
            assert!(lost.is_empty(), "{:?} replaces {lost:?}", save.text);
        }
        // The same text again changes nothing in the file.
        if self.file.as_ref() != Some(&save.text) {
            self.put(save.text.clone(), work);
            self.ours = (touched == self.touched).then_some(steps);
        }
        self.written.push_back(save.saved);
    }

    fn keep_both(&mut self) {
        let file = self.file.clone().unwrap();
        let compared = self.scene.compare(&file, &Choices::new()).unwrap();
        let choices = compared.clashes.into_iter();
        let choices = choices.map(|clash| {
            (
                (clash.thing, clash.topic),
                Choice {
                    side: Side::File,
                    seen: clash.seen,
                },
            )
        });
        let choices: Choices = choices.collect();
        let done = self.scene.keep_both(&file, &choices).unwrap();
        if done.step.is_none() {
            // The scene has all of it, so a save takes nothing away.
            self.may_go.extend(self.has[&file].clone());
        }
        self.took(done.step, file);
    }

    fn save_over(&mut self) {
        if let Some(file) = self.file.clone() {
            self.may_go.extend(self.has.get(&file).unwrap().clone());
            self.scene.keep_over(print(&file));
            self.may_go.insert(file);
        }
    }

    fn act(&mut self, action: Action) {
        self.size += 1;
        if matches!(
            action,
            Action::Outside | Action::OlderFile(_) | Action::Delete
        ) {
            self.ours = None;
            self.touched += 1;
        }
        match action {
            Action::Edit(gesture) => {
                let edit = Edit::SetValue {
                    things: self.scene.document().all_things(),
                    part: "Size".to_owned(),
                    field: "0".parse().unwrap(),
                    value: self.size.to_string(),
                };
                let mut command = Command::new(Author::Person, vec![edit]);
                command.gesture = gesture.map(Gesture);
                self.scene.run(&command).unwrap();
            }
            Action::CallOff(gesture) => {
                self.scene.cancel(Gesture(gesture)).unwrap();
            }
            Action::Undo => {
                self.scene.undo().unwrap();
            }
            Action::Redo => {
                self.scene.redo().unwrap();
            }
            Action::Outside => {
                // It works with what is there, and changes another value.
                let old = self.file.clone().unwrap_or_else(|| text(0));
                let (start, _) = old.split_once("Tint").unwrap();
                let new = format!("{start}Tint({})\n", self.size);
                let mut work = self.has.get(&old).cloned().unwrap_or_default();
                work.insert(new.clone());
                self.put(new, work);
            }
            Action::OlderFile(back) => {
                let older = self.files.iter().rev().nth(back).cloned();
                self.file = older.or_else(|| self.file.take());
            }
            Action::Delete => self.file = None,
            Action::Look => {
                self.look();
            }
            Action::UseTheFile => {
                if self.look() {
                    let file = self.file.clone().unwrap();
                    let done = self.scene.read_again_over_edits(&file).unwrap();
                    self.took(done.step, file);
                    assert!(!self.look(), "the question is answered");
                }
            }
            Action::KeepBoth => {
                if self.look() {
                    self.keep_both();
                    assert!(!self.look(), "the question is answered");
                }
            }
            Action::SaveOver => {
                if self.look() {
                    self.save_over();
                }
            }
            Action::Save => {
                let save = self.save();
                self.saves.push_back(save);
            }
            Action::Write => {
                if let Some(writes) = self.saves.pop_front() {
                    self.write(writes);
                }
            }
            Action::Hear => {
                if let Some(saved) = self.written.pop_front() {
                    if saved.number >= self.scene.first_save {
                        self.may_go.clear();
                    }
                    self.scene.was_saved(saved);
                }
            }
            Action::Crash => {
                let kept = Recovery::of(&self.scene, &SceneName::new("a.bsn", None));
                self.scene = Recovery::open(kept.bytes()).unwrap().scene;
                self.saves.clear();
                self.written.clear();
            }
        }
    }
}

/// Does all of it. Whatever happened, the person can then look, choose and save.
fn work_on(actions: impl IntoIterator<Item = Action>) {
    let mut desk = Desk::new();
    for action in actions {
        desk.act(action);
    }
    if desk.look() {
        desk.save_over();
    }
    let save = desk.save();
    desk.write(save);
    assert_eq!(desk.file, Some(desk.scene.document().write()));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1024))]

    #[test]
    fn a_save_never_replaces_work_that_nobody_was_asked_about(
        actions in prop::collection::vec(action(), 1..40),
    ) {
        work_on(actions);
    }
}

/// What a review found.
#[test]
fn saves_and_gestures_hide_no_work_of_another_program() {
    use Action::{
        CallOff, Crash, Delete, Edit, Hear, Look, OlderFile, Outside, Redo, Save, Undo, Write,
    };
    let drag = Edit(Some(0));
    // A save that was refused, and then the file goes back to what was in it.
    let refused = [Outside, Look, Outside, Look, Undo, Save, Write];
    for back in [1, 2] {
        let then = [Undo, OlderFile(back), Save, Write];
        work_on(refused.into_iter().chain(then));
        work_on(
            refused
                .into_iter()
                .chain([Undo, OlderFile(back), Look, Redo, Save, Write]),
        );
    }
    // A second save while the first is slow, and after a crash.
    let slow = [Outside, Look, Edit(None), Save, Undo, Undo];
    work_on(slow.into_iter().chain([Save, Write, Write]));
    work_on([
        Outside,
        Look,
        Edit(None),
        Save,
        Write,
        Undo,
        Undo,
        Crash,
        Save,
        Write,
    ]);
    // The file goes during a drag, or a save ends during it, and then somebody calls the drag off.
    work_on([Outside, Look, Undo, drag, Delete, Look, CallOff(0)]);
    work_on(
        slow.into_iter()
            .chain([Write, drag, Hear, CallOff(0), Save, Write]),
    );
}
