// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The game in its own window, as `cargo run` starts it (FST-2).
//!
//! A build always comes first, so that a person sees how far it is, and a mistake in the code
//! is never told as a crash of the game.

use std::path::PathBuf;
use std::time::Duration;

use gpui_kit::{Action, App, Context, Entity, SystemNotification, Task, Window};
use wrensmith_build::{Failure, GameEnd, RunningGame};
use wrensmith_project::Foreign;

use super::build::{LOOK, Stage, Why, why_not};
use super::{
    BuildGame, Project, RunGame, StopBuild, StopGame, StopTrusting, TakeLibraryBack, UpdateLibrary,
};
use crate::language::Text;
use crate::messages::{self, Topic};
use crate::scenes::before_play::{self, NotReady};
use crate::tools;

/// A game that runs now.
#[derive(Debug)]
pub(crate) struct Playing {
    /// Dropping it ends the game.
    game: RunningGame,
    /// As [`Running::cargo`](super::build::Running).
    pub(super) cargo: Option<PathBuf>,
    pub(super) is_stopping: bool,
}

impl Project {
    /// Saves the open scenes, builds what changed, and then starts the game. It does not start with a scene that could
    /// not be saved, because the player would see an older one without a word.
    pub(crate) fn run_game(project: &Entity<Self>, window: &mut Window, cx: &mut App) {
        let now = project.read(cx);
        if now.is_busy() || now.is_playing() || now.saves_first.is_some() {
            return;
        }
        messages::withdraw(Topic::GameWaits, cx);
        let saved = before_play::save_all(project, window, cx);
        project.update(cx, |this, cx| this.play_when_saved(saved, cx));
    }

    pub(super) fn play_when_saved(
        &mut self,
        saved: Task<Result<(), NotReady>>,
        cx: &mut Context<Self>,
    ) {
        self.saves_first = Some(cx.spawn(async move |this, cx| {
            let saved = saved.await;
            // Fails when the window closed in the meantime.
            drop(this.update(cx, |this, cx| {
                this.saves_first = None;
                cx.notify();
                match saved {
                    Ok(()) => {
                        this.start_build(cx);
                        this.build.runs_after = true;
                    }
                    Err(why) => before_play::tell(why, this, cx),
                }
            }));
        }));
        cx.notify();
    }

    /// Whether the scenes are being saved for a start of the game.
    pub(crate) const fn saves_first(&self) -> bool {
        self.saves_first.is_some()
    }

    /// Starts the game that was built a moment ago.
    pub(super) fn play(&mut self, cx: &mut Context<Self>) {
        let programs = tools::programs(cx);
        self.work = Some(cx.spawn(async move |this, cx| {
            let programs = programs.await;
            let begun = this.update(cx, |this, cx| {
                let (Some(agreed), Some(game)) = (&this.agreed, &this.game) else {
                    return false;
                };
                let cargo = programs.as_ref().and_then(tools::chosen_cargo);
                let game =
                    programs.map(|programs| RunningGame::start(&programs, &agreed.project, game));
                this.stage = match game {
                    None => Stage::GameNotStarted(Why::NoPrograms),
                    Some(Err(error)) => Stage::GameNotStarted(Why::Other(error.to_string().into())),
                    Some(Ok(game)) => Stage::Playing(Playing {
                        game,
                        cargo,
                        is_stopping: false,
                    }),
                };
                this.build.details = Foreign::default();
                cx.notify();
                let runs = matches!(this.stage, Stage::Playing(_));
                if runs {
                    this.runs_in_the_folder();
                }
                runs
            });
            // The window can close at any moment, and the game ends with it.
            let mut goes_on = begun.unwrap_or(false);
            while goes_on {
                cx.background_executor().timer(LOOK).await;
                goes_on = this.update(cx, Self::look_at_the_game).unwrap_or(false);
            }
        }));
    }

    /// Takes what the game wrote, and says whether it still runs.
    fn look_at_the_game(&mut self, cx: &mut Context<Self>) -> bool {
        let Stage::Playing(playing) = &self.stage else {
            return false;
        };
        let end = playing.game.wait(Duration::ZERO);
        let details = playing.game.details();
        if details.raw() != self.build.details.raw() {
            self.build.details = details;
            cx.notify();
        }
        let Some(end) = end else {
            return true;
        };
        self.stage = match end {
            GameEnd::Crashed { last_words } => Stage::Crashed(last_words),
            // The build tells a mistake in the code with its place.
            GameEnd::NotBuilt(Failure::Code) => {
                self.start_build(cx);
                return false;
            }
            GameEnd::NotBuilt(why) => Stage::GameNotStarted(Why::Build(why)),
            GameEnd::NotStarted(why) => Stage::GameNotStarted(why_not(why, cx)),
            // The player closed it, or stopped it here.
            _ => Stage::Built,
        };
        self.tell_about_a_crash(cx);
        self.work = None;
        self.follow_the_folder(cx);
        cx.notify();
        false
    }

    /// Asks the game to end, or calls off one that waits for the scenes. The window says when it did.
    pub(crate) fn stop_game(&mut self, cx: &mut Context<Self>) {
        // The saves go on, and no game follows them.
        if self.saves_first.take().is_some() {
            cx.notify();
        }
        if let Stage::Playing(playing) = &mut self.stage {
            playing.game.stop();
            playing.is_stopping = true;
            cx.notify();
        }
    }

    /// Returns why a command can do nothing now. Its button and the list with commands say this.
    pub(crate) fn why_not(&self, action: &dyn Action) -> Option<Text> {
        let is_stopping = match &self.stage {
            Stage::Building(running) => running.is_stopping,
            Stage::Playing(playing) => playing.is_stopping,
            _ => false,
        };
        let is = |other: &dyn Action| action.partial_eq(other);
        let (is_trusted, is_busy) = (self.agreed.is_some(), self.is_busy());
        if is(&RunGame) || is(&BuildGame) {
            let runs = is(&RunGame);
            let why = |run: Text, build: Text| Some(if runs { run } else { build });
            if !is_trusted {
                why(
                    Text::new("game.run_after_trust"),
                    Text::new("build.after_trust"),
                )
            } else if self.saves_first() {
                Some(Text::new("game.saves_first"))
            } else if is_busy && is_stopping {
                why(
                    Text::new("game.run_after_the_stop"),
                    Text::new("build.after_the_stop"),
                )
            } else if is_busy {
                why(
                    Text::new("game.run_after_build"),
                    Text::new("build.is_running"),
                )
            } else if self.is_playing() {
                why(
                    Text::new("game.runs_already"),
                    Text::new("build.after_the_game"),
                )
            } else {
                None
            }
        } else if is(&StopGame) {
            if self.saves_first() {
                None
            } else if self.is_playing() {
                is_stopping.then(|| Text::new("game.wait_for_the_end"))
            } else {
                Some(Text::new("game.none_runs"))
            }
        } else if is(&StopBuild) {
            if is_busy {
                is_stopping.then(|| Text::new("build.wait_for_the_end"))
            } else {
                Some(Text::new("build.none_runs"))
            }
        } else if is(&StopTrusting) {
            (!is_trusted).then(|| Text::new("project.not_trusted_now"))
        } else if is(&UpdateLibrary) {
            if is_trusted {
                self.library.why_none()
            } else {
                Some(Text::new("project.not_trusted_now"))
            }
        } else if is(&TakeLibraryBack) {
            (!self.library.can_go_back()).then(|| Text::new("library.why.nothing_to_go_back_to"))
        } else {
            None
        }
    }

    pub(crate) fn is_playing(&self) -> bool {
        matches!(self.stage, Stage::Playing(_))
    }

    /// The window of the game was in front, so its end is told where the person sees it.
    fn tell_about_a_crash(&self, cx: &App) {
        if !matches!(self.stage, Stage::Crashed(_)) || cx.active_window().is_some() {
            return;
        }
        cx.show_system_notification(SystemNotification {
            tag: "game".into(),
            title: self.name(),
            body: Text::new("game.told_crashed").into(),
            actions: Vec::new(),
        });
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::{Entity, TestAppContext};
    use wrensmith_project::trust::TrustEnded;

    use crate::project::Project;
    use crate::project::folder::tests::trusted;
    use crate::scenes::before_play::NotReady;

    type Answer = async_channel::Sender<Result<(), NotReady>>;

    /// Starts a game whose scenes are saved when the test says so, as on a slow disk.
    fn begin(project: &Entity<Project>, cx: &mut TestAppContext) -> Answer {
        let (answer, comes) = async_channel::bounded(1);
        project.update(cx, |project, cx| {
            let saved = cx.spawn(async move |_, _| comes.recv().await.unwrap());
            project.play_when_saved(saved, cx);
        });
        cx.run_until_parked();
        answer
    }

    fn runs_after(project: &Entity<Project>, cx: &mut TestAppContext) -> bool {
        cx.run_until_parked();
        project.read_with(cx, |project, _| project.build.runs_after)
    }

    #[gpui_kit::test]
    fn the_game_waits_for_a_slow_disk_and_can_be_called_off(cx: &mut TestAppContext) {
        let (_around, project) = trusted(cx);
        let answer = begin(&project, cx);
        assert!(project.read_with(cx, |it, _| it.saves_first() && !it.is_busy()));
        project.update(cx, Project::stop_game);
        // The save comes to its end all the same.
        drop(answer.try_send(Ok(())));
        assert!(!runs_after(&project, cx));
        assert!(!project.read_with(cx, |it, _| it.saves_first() || it.is_busy()));
    }

    /// A folder that comes back later starts no game that nobody asks for any more.
    #[gpui_kit::test]
    fn no_game_follows_a_trust_that_ended_or_a_folder_that_went_away(cx: &mut TestAppContext) {
        for why in [TrustEnded::Closed, TrustEnded::Unreadable] {
            let mut cx = cx.new_app();
            let (_around, project) = trusted(&mut cx);
            let answer = begin(&project, &mut cx);
            project.update(&mut cx, |project, cx| project.saw(Err(why), cx));
            assert!(!project.read_with(&cx, |it, _| it.saves_first()), "{why:?}");
            drop(answer.try_send(Ok(())));
            assert!(!runs_after(&project, &mut cx), "{why:?}");
        }
    }

    #[gpui_kit::test]
    fn a_project_that_closes_takes_its_start_along(cx: &mut TestAppContext) {
        let (_around, project) = trusted(cx);
        let answer = begin(&project, cx);
        let weak = project.downgrade();
        cx.update(|_| drop(project));
        cx.run_until_parked();
        assert!(weak.upgrade().is_none());
        assert!(answer.is_closed(), "nobody waits any more");
    }
}
