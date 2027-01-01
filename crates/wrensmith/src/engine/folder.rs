// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The folder that the engine gets, and how it goes on when that is not there or is another one.

use gpui_kit::{Context, EventEmitter};
use wrensmith_link::app::{AskError, Pending};
use wrensmith_link::message::{
    Input, LoadScene, Loaded, OpenProject, PathInProject, ProjectFolder, Refusal, UnsavedEdits,
};

use super::Engine;
use super::process::Why;
use super::running::{ANSWERS, Stage};

/// How often the engine may miss a folder that is right, before another one starts.
const MOST_MISSES: u8 = 3;

/// Told when the engine did not find the folder that the person trusted. It can be back already, so
/// whoever hears this asks the disk, and then tells [`Engine::folder_is_right`].
pub(crate) struct LacksTheFolder;

/// The folder that the engine did not find.
#[derive(Default)]
pub(super) struct Misses {
    /// Nothing is asked of the engine until somebody looked at the folder.
    waits: bool,
    /// How often it was right after all, since a scene opened.
    pub(super) count: u8,
}

impl EventEmitter<LacksTheFolder> for Engine {}

impl Engine {
    /// Asks the engine for a scene, right after a look at the folder. The first time it opens
    /// the project too.
    pub(super) fn hand_over(
        &mut self,
        folder: ProjectFolder,
        scene: &PathInProject,
        cx: &mut Context<Self>,
    ) -> Option<Pending<Loaded>> {
        let Stage::Runs(running) = &mut self.stage else {
            return None;
        };
        match &running.opens {
            Some((given, _)) if *given != folder => {
                self.begin_with_another_mark(cx);
                return None;
            }
            Some(_) => {}
            None => {
                let question = OpenProject {
                    folder: folder.clone(),
                    unsaved: UnsavedEdits::Keep,
                };
                let opened = running.link.ask(question, ANSWERS);
                let opens = cx.spawn(async move |this, cx| {
                    let answer = opened.await;
                    drop(this.update(cx, |this, cx| match answer {
                        Err(AskError::Refused(why)) if is_about_the_folder(&why) => {
                            this.lack_the_folder(cx);
                        }
                        Err(AskError::Refused(_) | AskError::TimedOut) => {
                            this.gave_up(Some(Why::Project), cx);
                        }
                        // A lost engine says so by itself.
                        _ => {}
                    }));
                });
                running.opens = Some((folder, opens));
            }
        }
        let scene = scene.clone();
        let answer = running.link.ask(LoadScene { scene }, ANSWERS);
        // What went down over the scene before never goes up over this one.
        running.link.input(Input::AllReleased {});
        if let Some(loading) = &mut self.loading {
            loading.is_asked = true;
        }
        Some(answer)
    }

    /// Takes over why a look gave no folder.
    pub(super) fn has_no_folder(&mut self, why: Why, cx: &mut Context<Self>) {
        match why {
            // The project says it, and possibly asks.
            Why::Trust(_) => self.lack_the_folder(cx),
            Why::SilentDisk => {
                self.did_not_join(why, cx);
                // The next look ends when the disk answers.
                self.lack_the_folder(cx);
            }
            _ => self.did_not_join(why, cx),
        }
    }

    /// Waits for somebody who looks at the folder.
    pub(super) fn lack_the_folder(&mut self, cx: &mut Context<Self>) {
        self.misses.waits = true;
        cx.emit(LacksTheFolder);
        cx.notify();
    }

    /// Goes on, because somebody looked and the folder is the trusted one.
    pub(crate) fn folder_is_right(&mut self, cx: &mut Context<Self>) {
        if !std::mem::take(&mut self.misses.waits) {
            return;
        }
        self.misses.count += 1;
        match &self.stage {
            Stage::Rests if self.misses.count > MOST_MISSES => {
                self.misses.count = 0;
                self.gave_up(Some(Why::Project), cx);
            }
            Stage::Rests => self.go_on(cx),
            Stage::Runs(_) if self.misses.count > MOST_MISSES => {
                self.misses.count = 0;
                self.begin_with_another_mark(cx);
            }
            // The scene in front asks for the folder, and that shows whether its mark is still the same.
            Stage::Runs(_) => self.load(cx),
            Stage::GaveUp(Some(Why::SilentDisk)) => {
                self.stage = Stage::Rests;
                self.go_on(cx);
            }
            Stage::Starts { .. } | Stage::GaveUp(_) => {}
        }
        cx.notify();
    }

    /// Ends the engine and starts it with the new mark. It refuses every file with the old one, for
    /// example when Git made the folder of the game anew.
    fn begin_with_another_mark(&mut self, cx: &mut Context<Self>) {
        self.stop(cx);
        self.begin_after_a_pause(Some(Why::Project), cx);
    }
}

/// Whether the engine says that the folder is not the one that it got.
pub(super) const fn is_about_the_folder(why: &Refusal) -> bool {
    matches!(why, Refusal::FolderAway | Refusal::NotTheTrustedFolder)
}
