// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the bar at the bottom says while a game is built that was never finished before.
//!
//! It takes minutes, and somebody new looks for the reason why the button for playing is grey.

use gpui_kit::base::{LogicalStyledExt, TestSupportExt};
use gpui_kit::component::h_flex;
use gpui_kit::{
    App, InteractiveElement, IntoElement, ParentElement, RenderOnce, Role, SharedString,
    StatefulInteractiveElement, Styled, Window, div, rems,
};
use wrensmith_build::{Phase, Progress};

use super::build::Running;
use super::words;
use crate::language::Text;
use crate::pieces::tip;

/// The height of the line, in root sizes. What has no room in it goes below, where nobody sees it.
const LINE: f32 = 1.25;

#[derive(IntoElement)]
pub(super) struct FirstBuild {
    progress: SharedString,
    /// The progress with the widest number that it can get. Its room is there from the start, so nothing moves.
    widest: SharedString,
    then: Option<SharedString>,
}

impl FirstBuild {
    /// `runs_after` says whether the game starts by itself when it is built.
    pub(super) fn of(running: &Running, runs_after: bool) -> Self {
        if running.is_stopping {
            let progress = SharedString::from(Text::new("build.stopping"));
            return Self {
                widest: progress.clone(),
                progress,
                then: None,
            };
        }
        let (progress, widest) = says(&running.progress);
        // That sentence ends with what comes after the other build.
        let waits = matches!(
            running.progress.phase,
            Phase::Waiting | Phase::WaitingForPackages
        );
        let then = if runs_after {
            Text::new("build.in_the_bar.then_it_starts")
        } else {
            Text::new("build.in_the_bar.then")
        };
        Self {
            progress,
            widest,
            then: (!waits).then(|| then.into()),
        }
    }
}

/// Returns how far the build is, and the same with the widest number.
fn says(progress: &Progress) -> (SharedString, SharedString) {
    let same = |words: SharedString| (words.clone(), words);
    match (progress.phase, progress.total) {
        (Phase::Waiting | Phase::WaitingForPackages, _) => same(words::progress(progress)),
        (Phase::Building, Some(total)) => {
            let total = total.to_string();
            let with = |done: &str| {
                let values = [("done", done), ("total", &total)];
                Text::new("build.in_the_bar.building").with(&values)
            };
            (
                with(&progress.done.to_string()),
                with(&"0".repeat(total.len())),
            )
        }
        _ => same(Text::new("build.in_the_bar.begins").into()),
    }
}

impl RenderOnce for FirstBuild {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let all = match &self.then {
            Some(then) => SharedString::from(format!("{} {then}", self.progress)),
            None => self.progress.clone(),
        };
        let words = all.clone();
        h_flex()
            .id("project-state")
            .test_support()
            .role(Role::Label)
            .aria_label(all)
            .flex_row_dir(cx)
            .min_w_0()
            .mx_2()
            .gap_x_1()
            .flex_wrap()
            .h(rems(LINE))
            .line_height(rems(LINE))
            .overflow_hidden()
            .tooltip(move |window, cx| tip(words.clone()).build(window, cx))
            .child(
                div()
                    .id("build-progress")
                    .test_support()
                    .relative()
                    .min_w_0()
                    .max_w_full()
                    .child(div().truncate().invisible().child(self.widest))
                    .child(div().absolute().inset_0().truncate().child(self.progress)),
            )
            .children(self.then.map(|then| {
                div()
                    .id("then-run")
                    .test_support()
                    .flex_shrink_0()
                    .whitespace_nowrap()
                    .child(then)
            }))
    }
}

#[cfg(test)]
mod tests {
    use wrensmith_build::{Phase, Progress};

    use super::says;

    fn at(phase: Phase, done: u64, total: Option<u64>) -> (String, String) {
        let progress = Progress {
            phase,
            done,
            total,
            ..Progress::default()
        };
        let (now, widest) = says(&progress);
        (now.to_string(), widest.to_string())
    }

    #[test]
    fn the_number_has_its_room_from_the_start() {
        let room = "Building, 000 of 391.".to_owned();
        for done in [4, 21, 214, 391] {
            let now = format!("Building, {done} of 391.");
            assert_eq!(at(Phase::Building, done, Some(391)), (now, room.clone()));
        }
        assert_eq!(at(Phase::Downloading, 0, None).0, "Building.");
        let waits = "Another build works in this folder. This one goes on after it.";
        assert_eq!(at(Phase::Waiting, 0, None).0, waits);
    }
}
