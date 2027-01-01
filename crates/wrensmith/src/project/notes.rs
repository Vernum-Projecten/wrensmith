// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a person has to know about an open project besides its build.

use gpui_kit::assets::IconName;
use gpui_kit::base::{LogicalStyledExt, TestSupportExt};
use gpui_kit::component::live_region::LiveRegion;
use gpui_kit::component::{ActiveTheme, Icon, h_flex, v_flex};
use gpui_kit::{
    AnyElement, App, Entity, InteractiveElement, IntoElement, ParentElement, SharedString, Styled,
};
use semver::Version;
use wrensmith_build::RepositoryError;
use wrensmith_project::look::Support;
use wrensmith_project::trust::GitTrust;

use super::library::{self, News};
use super::{Git, Project};
use crate::language::Text;
use crate::opening;
use crate::pieces::{at_start, button, card, mark, text};
use crate::projects::words;
use crate::updates::CheckForUpdates;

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
        notes.extend(self.note_of_the_library(this, cx));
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

    fn note_of_the_library(&self, this: &Entity<Self>, cx: &App) -> Option<AnyElement> {
        let news = self.library.news();
        let (words, acts) = match &news {
            Some(News::Older { from, to }) => {
                let (shows, refuses) = (this.clone(), this.clone());
                let shows = button("see-library", Text::new("library.see"))
                    .on_click(move |_, window, cx| library::ask(&shows, window, cx));
                let refuses = button("refuse-library", Text::new("library.not_now"))
                    .on_click(move |_, _, cx| refuses.update(cx, Self::refuse_the_library));
                (Some(older_library(from, to)), vec![shows, refuses])
            }
            Some(News::Newer { from }) => {
                let words = Text::new("library.newer").with(&[("from", &from.to_string())]);
                let looks = button("look-for-updates", Text::new("about.check_for_updates"))
                    .on_click(|_, window, cx| {
                        window.dispatch_action(Box::new(CheckForUpdates), cx);
                    });
                (Some(words), vec![looks])
            }
            Some(News::Given { to }) => {
                let words = Text::new("library.given").with(&[("to", &to.to_string())]);
                let project = this.clone();
                let back = button("take-library-back", self.library.way_back())
                    .on_click(move |_, _, cx| project.update(cx, Self::take_library_back));
                (Some(words), vec![back])
            }
            None => (None, Vec::new()),
        };
        // A person can close the question before the answer comes.
        let trouble = self.library.trouble();
        let trouble = trouble.filter(|_| !self.library.is_asking());
        let trouble = trouble.map(SharedString::from);
        let words: Vec<_> = trouble.into_iter().chain(words).collect();
        if words.is_empty() {
            return None;
        }
        let acts = h_flex().flex_row_dir(cx).flex_wrap().gap_2().children(acts);
        let is_good = matches!(news, Some(News::Given { .. })) && words.len() == 1;
        let icon = if is_good {
            mark(IconName::CircleCheck).text_color(cx.theme().success)
        } else {
            mark(IconName::TriangleAlert).text_color(cx.theme().warning)
        };
        let words = LiveRegion::new("words", words.join(" "));
        Some(with_mark(
            "note-library",
            icon,
            words,
            Some(acts.into_any_element()),
            cx,
        ))
    }
}

/// Says that the game has an older library than the one of this Wrensmith.
pub(super) fn older_library(from: &Version, to: &Version) -> SharedString {
    let (from, to) = (from.to_string(), to.to_string());
    Text::new("library.older").with(&[("from", &from), ("to", &to)])
}

fn note(id: &'static str, words: SharedString, act: Option<AnyElement>, cx: &App) -> AnyElement {
    let icon = mark(IconName::TriangleAlert).text_color(cx.theme().warning);
    with_mark(id, icon, text("words", words), act, cx)
}

fn with_mark(
    id: &'static str,
    icon: Icon,
    words: impl IntoElement,
    act: Option<AnyElement>,
    cx: &App,
) -> AnyElement {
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
                .child(icon)
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap_2()
                        .child(words)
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
        Git::Known(GitTrust::TookTooLong) => Some(Text::new("project.git.too_long")),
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
