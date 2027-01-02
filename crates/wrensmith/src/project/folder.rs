// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Whether the folder of an open project is still the one that the person trusted (T-26).
//!
//! The app looks when the window comes to the front, before the engine or Cargo gets the folder, when
//! the engine misses it, and again and again while a build or a game runs. When the answer of the
//! person does not hold any more, everything of the project stops, and the window asks. A folder that
//! is only away asks nothing. A build and a game end then too, because another one can come in its
//! place, and the engine waits.

use gpui_kit::{App, AsyncApp, Context, Entity, Subscription, Task, WeakEntity, Window};
use wrensmith_project::trust::TrustEnded;

use super::build::{AtWork, Why as NotStarted};
use super::ended::Why;
use super::{Project, Stage, ended, library};
use crate::engine::Engine;
use crate::language::Text;
use crate::scenes::open::{LeftWork, send_typed};
use crate::tasks::{EVERY, Look};
use crate::{projects, tools};

/// What the app knows about the folder of a trusted project.
#[derive(Default)]
pub(super) struct Follows {
    look: Option<Look>,
    /// Why nobody knows now what is in it, when that can pass: it is away or closed, or the look took too long.
    gone: Option<TrustEnded>,
    /// Whether a build or a game ran since the last look that found the right folder. Both work with names, so
    /// they can have used another folder since then.
    ran: bool,
    /// Takes what a look found, and looks again and again while that matters.
    _work: Option<[Task<()>; 2]>,
}

/// Each time that the window of a project comes to the front, looks at the folder and remembers the window.
pub(crate) fn look_again_with<V: 'static>(
    project: &Entity<Project>,
    window: &mut Window,
    cx: &mut Context<V>,
) -> Subscription {
    let project = project.clone();
    cx.observe_window_activation(window, move |_, window, cx| {
        if !window.is_window_active() {
            return;
        }
        let handle = window.window_handle();
        projects::the(cx).update(cx, |projects, _| projects.is_used(handle));
        if let Some(look) = &project.read(cx).follows.look {
            look.at_once();
        }
        project.update(cx, Project::look_at_the_library);
        let scenes = project.read(cx).engine().read(cx).scenes();
        scenes.read(cx).other_scenes_changed();
        library::renew_menus(cx);
    })
}

/// Whether the answer of the person still counts, and the folder can come back by itself.
const fn can_pass(why: TrustEnded) -> bool {
    matches!(
        why,
        TrustEnded::Away | TrustEnded::Closed | TrustEnded::TookTooLong
    )
}

/// Takes what a look found. It fails when the project is closed.
fn hear(
    this: &WeakEntity<Project>,
    found: Result<(), TrustEnded>,
    cx: &mut AsyncApp,
) -> Result<(), ProjectIsGone> {
    let gone = |_| ProjectIsGone;
    if found.is_err_and(|why| !can_pass(why)) {
        // What a person only typed so far belongs to their work.
        let scenes = this.read_with(cx, |this, cx| this.engine.read(cx).scenes().clone());
        let scenes = scenes.map_err(gone)?;
        cx.update(|cx| drop(send_typed(&scenes, None, cx)));
    }
    this.update(cx, |this, cx| this.saw(found, cx))
        .map_err(gone)
}

/// The window of the project closed in the meantime.
struct ProjectIsGone;

impl Project {
    /// Returns why nothing of the folder can start now, when it can come back by itself.
    pub(crate) const fn gone(&self) -> Option<TrustEnded> {
        self.follows.gone
    }

    /// Returns what a panel without a scene says when one has a tab here. "No scene is open" is not true then.
    pub(crate) fn why_no_scene(&self, cx: &App) -> Option<Text> {
        let engine = self.engine.read(cx);
        if (self.gone().is_some() || self.trusted().is_none()) && engine.has_tabs() {
            return Some(Text::new("scene_tree.waits_for_folder"));
        }
        (engine.lacks_its_scene(cx)).then(|| Text::new("scene_tree.waits_for_file"))
    }

    /// Looks at the folder now, and from now on for the answer that the person gave last.
    ///
    /// The end of a build or a game needs a look too: Cargo possibly found no folder, or worked in another one.
    pub(super) fn follow_the_folder(&mut self, cx: &mut Context<Self>) {
        self.look_anew(false, cx);
    }

    /// Looks because the engine did not find the folder. It can be back since then.
    pub(super) fn engine_lacks_the_folder(&mut self, cx: &mut Context<Self>) {
        // One that is away is looked at already, and a disk that is gone can hold a thread for long.
        if self.gone().is_none() {
            self.look_anew(true, cx);
        }
    }

    fn look_anew(&mut self, was_missing: bool, cx: &mut Context<Self>) {
        let Some(project) = self.trusted().cloned() else {
            self.follows = Follows::default();
            return;
        };
        let mut was_missing = was_missing;
        let disk = tools::disk(cx);
        let find = move |_: Option<&_>, _: &dyn Fn() -> bool| {
            disk.begins();
            if std::mem::take(&mut was_missing) {
                project.note_that_it_was_away();
            }
            project.still_holds()
        };
        // A look tells its first answer, also when that is the same as before.
        let is_cut_off = |found: &Result<(), _>| *found == Err(TrustEnded::TookTooLong);
        let (look, found) = Look::begin("folder", find, is_cut_off, cx);
        let listens = cx.spawn(async move |this, cx| {
            while let Ok(found) = found.recv().await {
                if hear(&this, found, cx).is_err() {
                    return;
                }
            }
        });
        let repeats = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(EVERY).await;
                let asked = this.update(cx, |this, _| {
                    let matters = this.gone().is_some() || this.is_busy() || this.is_playing();
                    if let Some(look) = this.follows.look.as_ref().filter(|_| matters) {
                        look.again();
                    }
                });
                if asked.is_err() {
                    return;
                }
            }
        });
        self.follows = Follows {
            look: Some(look),
            gone: self.follows.gone,
            ran: self.follows.ran,
            _work: Some([listens, repeats]),
        };
    }

    pub(super) fn saw(&mut self, found: Result<(), TrustEnded>, cx: &mut Context<Self>) {
        match found {
            Ok(()) => {
                self.follows.gone = None;
                self.follows.ran = self.runs();
                self.engine.update(cx, Engine::folder_is_right);
                if self.waits_for_the_folder() {
                    self.start_build(cx);
                }
            }
            // It is still the folder that the person trusted, so what runs already goes on.
            Err(TrustEnded::TookTooLong) if self.is_busy() || self.is_playing() => {}
            Err(why) if can_pass(why) => {
                self.follows.gone = Some(why);
                self.saves_first = None;
                if self.is_busy() || self.is_playing() || self.misses_the_folder() {
                    let stage = match self.stage {
                        Stage::Building(_) => Stage::CutOff(AtWork::Build, why),
                        Stage::Playing(_) => Stage::CutOff(AtWork::Game, why),
                        _ => Stage::NotStarted(NotStarted::Gone(why)),
                    };
                    self.let_go_of_the_build();
                    self.stage = stage;
                }
            }
            Err(why) => self.trust_ended(why, cx),
        }
        cx.notify();
    }

    /// Notes that Cargo or the game began.
    pub(super) const fn runs_in_the_folder(&mut self) {
        self.follows.ran = true;
    }

    /// Whether a program works in the folder now.
    const fn runs(&self) -> bool {
        matches!(self.stage, Stage::Building(_) | Stage::Playing(_))
    }

    fn waits_for_the_folder(&self) -> bool {
        matches!(
            self.stage,
            Stage::NotStarted(NotStarted::Gone(_))
                | Stage::GameNotStarted(NotStarted::Gone(_))
                | Stage::CutOff(..)
        )
    }

    /// Whether Cargo or the game found no folder. It can be that of the game alone.
    fn misses_the_folder(&self) -> bool {
        matches!(
            self.stage,
            Stage::NotStarted(NotStarted::FolderGone)
                | Stage::GameNotStarted(NotStarted::FolderGone)
        )
    }

    /// Stops everything of the project, and asks in its window what to do.
    pub(super) fn trust_ended(&mut self, why: TrustEnded, cx: &mut Context<Self>) {
        if self.agreed.is_none() {
            return;
        }
        tracing::warn!(?why, "the answer about a project does not hold any more");
        let ran = self.follows.ran;
        let left = self.forbid(Some(why), cx);
        Self::ask_about_the_end(Why::Ended { why, ran }, left, cx);
    }

    /// Stops everything, because the person wants it. A question comes only when work would be gone.
    pub(super) fn stop_without_trust(&mut self, cx: &mut Context<Self>) {
        if let Some(left) = self.forbid(None, cx) {
            Self::ask_about_the_end(Why::Wanted, Some(left), cx);
        }
    }

    fn ask_about_the_end(why: Why, left: Option<LeftWork>, cx: &mut Context<Self>) {
        let project = cx.entity();
        cx.defer(move |cx| {
            let window = projects::the(cx).read(cx).window_of(&project);
            let asked = window.is_some_and(|window| {
                let asked = window.update(cx, |_, window, cx| {
                    ended::ask(&project, why, left, window, cx);
                });
                asked.is_ok()
            });
            if !asked {
                tracing::warn!(
                    "no window was there for the question, so only the page of the game has it"
                );
            }
        });
    }

    /// Ends everything that needs the trust of the person. Returns the unsaved work of the scenes.
    pub(super) fn forbid(
        &mut self,
        why: Option<TrustEnded>,
        cx: &mut Context<Self>,
    ) -> Option<LeftWork> {
        self.let_go_of_the_build();
        self.saves_first = None;
        let left = self.engine.update(cx, Engine::forbid);
        self.agreed = None;
        self.stage = Stage::NotTrusted(why);
        self.follow_the_folder(cx);
        self.library = library::Known::default();
        library::renew_menus(cx);
        cx.notify();
        left
    }
}

#[cfg(test)]
pub(super) mod tests {
    use std::cell::Cell;
    use std::rc::Rc;
    use std::time::Duration;

    use futures_lite::future::block_on;
    use gpui_kit::{AppContext, Entity, TestAppContext};

    use wrensmith_project::look::{Found as Finds, Game, look_at, look_while};
    use wrensmith_project::trust::{OwnFolders, TrustEnded, TrustFile, TrustQuestion};
    use wrensmith_project::{Build, Folders};

    use super::hear;
    use crate::project::{Agreed, Found, Git, Project, Stage};
    use crate::scenes::open::tests::{game, load, path};
    use crate::scenes::open::{Opened, Sent};

    /// Makes a project that the person trusts. Its game is known, and nothing is built.
    pub(crate) fn trusted(cx: &mut TestAppContext) -> (tempfile::TempDir, Entity<Project>) {
        let around = tempfile::tempdir().unwrap();
        let game = around.path().join("game");
        std::fs::create_dir_all(game.join("src")).unwrap();
        let manifest = "[package]\nname = \"game\"\n[dependencies]\nbevy = \"0.20\"\n";
        std::fs::write(game.join("Cargo.toml"), manifest).unwrap();
        std::fs::write(game.join("src/main.rs"), "fn main() {}\n").unwrap();
        let look = look_at(&game).unwrap();
        let file = TrustFile::new(&Folders::inside(around.path(), Build::Release));
        let question = TrustQuestion::about(&look, &OwnFolders::default());
        let agreed = Agreed {
            project: file.user_trusts(&question).unwrap().project,
            git: Git::NoAnswer,
            question: question.clone().into(),
            new_ai_files: Vec::new(),
        };
        let Finds::Game(game) = &look.found else {
            panic!("there is no game");
        };
        cx.update(crate::start);
        let project = cx.update(|cx| cx.new(|cx| Project::new(question.root.clone(), cx)));
        project.update(cx, |project, _| {
            project.agreed = Some(agreed);
            project.game = Some(Game::clone(game));
            project.stage = Stage::Built;
        });
        (around, project)
    }

    /// A busy computer stops no build and takes back no answer.
    #[gpui_kit::test]
    fn a_look_that_took_too_long_ends_nothing(cx: &mut TestAppContext) {
        let (_around, project) = trusted(cx);
        let late = TrustEnded::TookTooLong;
        project.update(cx, |project, cx| {
            project.stage = Stage::Checking;
            project.saw(Err(late), cx);
            assert!(project.is_busy() && project.gone().is_none());
            project.stage = Stage::Built;
            project.saw(Err(late), cx);
            assert_eq!(project.gone(), Some(late));
            assert!(project.trusted().is_some());
            project.saw(Ok(()), cx);
            assert_eq!(project.gone(), None);
            project.saw(Err(TrustEnded::Unreadable), cx);
            assert!(
                project.trusted().is_none(),
                "a broken file is another thing"
            );
        });
    }

    /// On a slow disk a later look can need more time than the first one. The engine gets it too.
    #[gpui_kit::test]
    fn the_engine_gets_the_time_of_a_later_look_and_closes_no_scene(cx: &mut TestAppContext) {
        cx.executor().allow_parking();
        let (folder, around) = (game(&["a.bsn"]), tempfile::tempdir().unwrap());
        let manifest = "[package]\nname = \"game\"\n[dependencies]\nbevy = \"0.20\"\n";
        std::fs::write(folder.path().join("Cargo.toml"), manifest).unwrap();
        std::fs::create_dir_all(folder.path().join("src")).unwrap();
        std::fs::write(folder.path().join("src/main.rs"), "fn main() {}").unwrap();
        let folders = Folders::inside(around.path(), Build::Release);
        let file = TrustFile::new(&folders);
        let look = look_while(folder.path(), Duration::MAX, &|| true);
        let look = look.unwrap().unwrap();
        let Finds::Game(game) = &look.found else {
            panic!("there is no game");
        };
        let agreed = |seconds, own: &OwnFolders| {
            let time = Duration::from_secs(seconds);
            let question = TrustQuestion::about_while(&look, own, time, &|| true).unwrap();
            Agreed {
                project: file.user_trusts(&question).unwrap().project,
                git: Git::NoAnswer,
                question: question.into(),
                new_ai_files: Vec::new(),
            }
        };
        let own = OwnFolders::default();
        cx.update(crate::start);
        let project = cx.update(|cx| cx.new(|cx| Project::new(look.root.clone(), cx)));
        let engine = project.read_with(cx, |project, _| project.engine().clone());
        let first = agreed(60, &own);
        engine.update(cx, |engine, cx| engine.allow(&first.project, game, cx));
        project.update(cx, |project, _| {
            project.game = Some(Game::clone(game));
            project.agreed = Some(first);
        });
        let scenes = engine.read_with(cx, |engine, _| engine.scenes().clone());
        load(&scenes, &folder, "a.bsn", cx).unwrap();
        let stays = |cx: &mut TestAppContext, seconds| {
            let time = engine.read_with(cx, |engine, _| engine.time_to_look());
            assert_eq!(time, Some(Duration::from_secs(seconds)));
            scenes.read_with(cx, |scenes, _| {
                assert!(matches!(
                    scenes.get(&path("a.bsn")),
                    Some(Opened::IsOpen(_))
                ));
            });
        };
        stays(cx, 60);
        let second = agreed(120, &own);
        engine.update(cx, |engine, cx| engine.allow(&second.project, game, cx));
        stays(cx, 120);
        // The question about Git looks too, and can know more settings of the person by then.
        let knows_more = OwnFolders::of(&folders, Some(around.path()));
        assert_ne!(own, knows_more);
        let found = Found {
            root: look.root.clone(),
            game: Game::clone(game),
            agreed: Some(agreed(240, &knows_more)),
        };
        project.update(cx, |project, cx| project.take_answer_about_git(found, cx));
        stays(cx, 240);

        // A field gives what stands in it to its scene while that is still open.
        let (took, sends) = (Rc::new(Cell::new(false)), scenes.downgrade());
        let tells = Rc::clone(&took);
        scenes.update(cx, |scenes, _| {
            scenes.fields_are_sent_by("test", move |_, cx| {
                let is_open = sends.read_with(cx, |scenes, _| scenes.deciding().is_some());
                tells.set(is_open.unwrap_or_default());
                Sent::default()
            });
        });
        let heard = cx.spawn({
            let project = project.downgrade();
            async move |mut cx| hear(&project, Err(TrustEnded::AnotherFolder), &mut cx).is_ok()
        });
        cx.run_until_parked();
        assert!(block_on(heard) && took.get());
        assert!(scenes.read_with(cx, |scenes, _| scenes.deciding().is_none()));
    }
}
