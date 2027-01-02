// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the question says for each way to close.

use gpui_kit::{App, Entity, SharedString};

use super::{Closes, Question};
use crate::language::{Text, all_of};
use crate::process;
use crate::project::Project;

impl Closes {
    /// Returns what ends the app, when that is what was asked for.
    pub(super) fn ends(&self) -> Option<fn(&mut App)> {
        match self {
            Self::Tab(_) | Self::Project | Self::Delete(_) => None,
            Self::App => Some(process::quit),
            Self::Restart => Some(process::restart),
        }
    }

    pub(super) const fn without(&self) -> Text {
        match self {
            Self::Tab(_) | Self::Project => Text::new("unsaved.without"),
            Self::Delete(_) => Text::new("unsaved.without_delete"),
            Self::App => Text::new("unsaved.without_quit"),
            Self::Restart => Text::new("unsaved.without_restart"),
        }
    }
}

impl Question {
    /// Whether something is not in a file yet, also what only stands in a field.
    pub(super) const fn has_work(&self) -> bool {
        !self.rows.is_empty() || self.has_loose_work()
    }

    const fn has_loose_work(&self) -> bool {
        self.is_on_its_way || !self.no_value.is_empty() || !self.not_taken.is_empty()
    }

    /// Whether each scene that is left has its work in a copy, and nothing else can get lost.
    pub(super) fn is_safe(&self) -> bool {
        let all_have_one = self.rows.iter().all(|row| row.copy.is_some());
        !self.rows.is_empty() && all_have_one && !self.has_loose_work()
    }

    /// Returns the projects whose games run and would stop.
    pub(super) fn playing(&self, cx: &App) -> Vec<Entity<Project>> {
        let games = self.games.iter();
        let games = games.filter(|project| project.read(cx).is_playing());
        games.cloned().collect()
    }

    pub(super) const fn title(&self) -> Text {
        match (&self.closes, self.only_game) {
            (Closes::Tab(_) | Closes::Project, false) => Text::new("unsaved.title"),
            // No game stops for it.
            (Closes::Delete(_), _) => Text::new("unsaved.title_delete"),
            (Closes::App, false) => Text::new("unsaved.title_quit"),
            (Closes::Restart, false) => Text::new("unsaved.title_restart"),
            (Closes::Tab(_) | Closes::Project, true) => Text::new("unsaved.game.title"),
            (Closes::App, true) => Text::new("unsaved.game.title_quit"),
            (Closes::Restart, true) => Text::new("unsaved.game.title_restart"),
        }
    }

    /// Returns the words of the main button.
    pub(super) fn go_words(&self) -> Text {
        let [save, stop, close] = match self.closes {
            Closes::Tab(_) | Closes::Project => [
                Text::new("unsaved.save"),
                Text::new("unsaved.game.stop"),
                Text::new("unsaved.close"),
            ],
            Closes::Delete(_) => [
                Text::new("unsaved.save_delete"),
                Text::new("things.delete"),
                Text::new("things.delete"),
            ],
            Closes::App => [
                Text::new("unsaved.save_quit"),
                Text::new("unsaved.game.stop_quit"),
                Text::new("unsaved.quit"),
            ],
            Closes::Restart => [
                Text::new("unsaved.save_restart"),
                Text::new("unsaved.game.stop_restart"),
                Text::new("unsaved.restart"),
            ],
        };
        if self.only_game {
            stop
        } else if self.is_done || self.is_safe() {
            close
        } else {
            save
        }
    }

    /// Says which games run, when the question is only about them. Nothing when they ended by themselves.
    pub(super) fn about_games(
        &self,
        playing: &[Entity<Project>],
        cx: &App,
    ) -> Option<SharedString> {
        if playing.is_empty() {
            return None;
        }
        let names = playing.iter().map(|project| project.read(cx).name());
        let names = all_of(&names.collect::<Vec<_>>());
        let count = u64::try_from(playing.len()).unwrap_or(u64::MAX);
        let text = match self.closes {
            Closes::Tab(_) | Closes::Delete(_) | Closes::Project => Text::new("unsaved.game.runs"),
            Closes::App => Text::new("unsaved.game.runs_quit"),
            Closes::Restart => Text::new("unsaved.game.runs_restart"),
        };
        Some(text.count(count, &[("names", &names)]))
    }
}
