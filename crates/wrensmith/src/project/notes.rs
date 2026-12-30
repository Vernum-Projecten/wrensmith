// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a person has to know about an open project besides its build.

use gpui_kit::assets::IconName;
use gpui_kit::base::{LogicalStyledExt, TestSupportExt};
use gpui_kit::component::{ActiveTheme, h_flex, v_flex};
use gpui_kit::{
    AnyElement, App, Entity, InteractiveElement, IntoElement, ParentElement, SharedString, Styled,
};
use wrensmith_build::RepositoryError;
use wrensmith_project::look::Support;
use wrensmith_project::trust::GitTrust;

use super::{Git, Project};
use crate::language::Text;
use crate::opening;
use crate::pieces::{at_start, button, card, mark, text};
use crate::projects::words;

/// So many names of files stand in one note.
const MOST_NAMES: usize = 5;

impl Project {
    /// Returns a box for each thing that the person has to know.
    pub(super) fn notes(&self, this: &Entity<Self>, cx: &App) -> Vec<AnyElement> {
        let mut notes = Vec::new();
        if let Some(words) = self.support().and_then(support) {
            notes.push(note("note-bevy", words.into(), None, cx));
        }
        if let Some(why) = self.no_repository {
            notes.push(note("note-repository", no_repository(why).into(), None, cx));
        }
        let Some(agreed) = &self.agreed else {
            return notes;
        };
        if let Some(words) = git(&agreed.git) {
            let project = this.clone();
            let look =
                button("look-at-git", Text::new("project.git.look")).on_click(move |_, _, cx| {
                    let project = project.clone();
                    // The dialog opens in this window, which is busy with the click.
                    cx.defer(move |cx| opening::ask_about_git(&project, cx));
                });
            notes.push(note(
                "note-git",
                words.into(),
                Some(look.into_any_element()),
                cx,
            ));
        }
        if !agreed.new_ai_files.is_empty() {
            let count = u64::try_from(agreed.new_ai_files.len()).unwrap_or(u64::MAX);
            let names = agreed.new_ai_files.iter().take(MOST_NAMES);
            let names: Vec<_> = names
                .map(|file| words::folder(file.raw(), None).to_string())
                .collect();
            let words =
                Text::new("project.new_ai_files").count(count, &[("names", &names.join(", "))]);
            notes.push(note("note-ai-files", words, None, cx));
        }
        notes
    }
}

fn note(id: &'static str, words: SharedString, act: Option<AnyElement>, cx: &App) -> AnyElement {
    card(cx)
        .id(id)
        .test_support()
        .px_4()
        .py_3()
        .child(
            h_flex()
                .flex_row_dir(cx)
                .w_full()
                .items_start()
                .gap_3()
                .child(mark(IconName::TriangleAlert).text_color(cx.theme().warning))
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap_2()
                        .child(text("words", words))
                        .children(act.map(|act| at_start(act, cx))),
                ),
        )
        .into_any_element()
}

/// Says what is special about the Bevy of a game that opens all the same.
pub(crate) fn support(support: Support) -> Option<Text> {
    match support {
        Support::Supported => None,
        Support::TestVersion => Some(Text::new("project.bevy.test_version")),
        Support::NotPublished => Some(Text::new("project.bevy.not_published")),
        Support::PartsOnly => Some(Text::new("project.bevy.parts_only")),
        // A game with another line of Bevy does not open.
        Support::Unknown | Support::TooOld | Support::TooNew => {
            Some(Text::new("project.bevy.unknown"))
        }
    }
}

/// Says why the app does not use Git in the project, when that is so.
fn git(git: &Git) -> Option<Text> {
    match git {
        Git::NoAnswer => Some(Text::new("project.git.no_answer")),
        Git::Known(GitTrust::Trusted(_)) => None,
        Git::Known(GitTrust::Changed) => Some(Text::new("project.git.changed")),
        Git::Known(GitTrust::Unreadable) => Some(Text::new("project.git.unreadable")),
        Git::Known(GitTrust::Refused(_)) => Some(Text::new("project.git.refused")),
    }
}

fn no_repository(why: RepositoryError) -> Text {
    match why {
        RepositoryError::NoGit => Text::new("project.no_repository.no_git"),
        RepositoryError::AnotherOwner => Text::new("project.no_repository.another_owner"),
        _ => Text::new("project.no_repository.no_answer"),
    }
}
