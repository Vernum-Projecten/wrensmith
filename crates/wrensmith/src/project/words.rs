// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What happened in a build, and what helps. Nothing here says more than the app knows.

use gpui_kit::SharedString;
use wrensmith_build::{Failure, Phase, Progress};
use wrensmith_project::trust::TrustEnded;

use super::build::{AtWork, Why};
use crate::language::Text;

/// What the person can do from the card.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Way {
    BuildAgain,
    /// The person can also look at the project and decide about it anew.
    BuildOrDecide,
    RunAgain,
    ShowComputer,
}

/// Says what a build that failed needs.
pub(super) fn failure(failure: &Failure) -> (SharedString, Way) {
    match failure {
        Failure::Code => (Text::new("build.failed.code").into(), Way::BuildAgain),
        Failure::NoNetwork => (Text::new("build.failed.no_network").into(), Way::BuildAgain),
        Failure::DiskFull => (Text::new("build.failed.disk_full").into(), Way::BuildAgain),
        Failure::SeveralPrograms => (
            Text::new("build.failed.several_programs").into(),
            Way::RunAgain,
        ),
        Failure::ReadOnly => (Text::new("build.failed.read_only").into(), Way::BuildAgain),
        Failure::ToolchainMissing(name) => (
            Text::new("build.failed.toolchain").with(&[("name", &name.to_string())]),
            Way::BuildAgain,
        ),
        Failure::LinkerMissing => (Text::new("build.failed.linker").into(), Way::ShowComputer),
        Failure::Linking => (Text::new("build.failed.linking").into(), Way::BuildAgain),
        Failure::LibraryMissing(name) => (
            Text::new("build.failed.library").with(&[("name", &name.to_string())]),
            Way::ShowComputer,
        ),
        _ => (Text::new("build.failed.unclear").into(), Way::BuildAgain),
    }
}

/// Says why Cargo did not start.
pub(super) fn not_started(why: &Why) -> (SharedString, Way) {
    match why {
        Why::Gone(why @ TrustEnded::Closed) => (trust_ended(*why).into(), Way::BuildOrDecide),
        Why::Gone(why) => (trust_ended(*why).into(), Way::BuildAgain),
        Why::FolderGone => (
            Text::new("build.not_started.folder_gone").into(),
            Way::BuildAgain,
        ),
        Why::Build(why) => failure(why),
        Why::NoCargo => (
            Text::new("build.not_started.no_cargo").into(),
            Way::ShowComputer,
        ),
        Why::NoPrograms => (
            Text::new("build.not_started.no_programs").into(),
            Way::BuildAgain,
        ),
        Why::NotLooked => (
            Text::new("build.not_started.not_looked").into(),
            Way::BuildAgain,
        ),
        Why::HeldUp => (
            Text::new("build.not_started.held_up").into(),
            Way::BuildAgain,
        ),
        Why::Other(words) => (
            Text::new("build.not_started.system").with(&[("reason", words)]),
            Way::BuildAgain,
        ),
    }
}

/// Says what ended because nobody can look into the folder of the project.
pub(super) fn cut_off(at_work: AtWork) -> Text {
    match at_work {
        AtWork::Build => Text::new("build.title.cut_off"),
        AtWork::Game => Text::new("game.title.cut_off"),
    }
}

/// Says why the answer about trust does not hold any more.
pub(crate) fn trust_ended(why: TrustEnded) -> Text {
    match why {
        TrustEnded::ProgramsChanged => Text::new("trust.ended.programs_changed"),
        TrustEnded::GitChanged => Text::new("trust.ended.git_changed"),
        TrustEnded::NoAnswers => Text::new("trust.ended.no_answers"),
        TrustEnded::TakenBack => Text::new("trust.ended.taken_back"),
        TrustEnded::AnotherRepository => Text::new("trust.ended.another_repository"),
        TrustEnded::GitRefuses => Text::new("trust.ended.git_refuses"),
        TrustEnded::Unreadable => Text::new("trust.ended.unreadable"),
        TrustEnded::TookTooLong => Text::new("trust.ended.too_long"),
        TrustEnded::AnotherFolder => Text::new("trust.ended.another_folder"),
        TrustEnded::Away => Text::new("trust.ended.away"),
        TrustEnded::Closed => Text::new("trust.ended.closed"),
        TrustEnded::DiskWasAway => Text::new("trust.ended.disk_was_away"),
        _ => Text::new("trust.ended.changed"),
    }
}

/// Says how far a build is, as far as Cargo tells it.
pub(crate) fn progress(progress: &Progress) -> SharedString {
    match (progress.phase, progress.total) {
        (Phase::Waiting, _) => Text::new("build.step.waiting").into(),
        (Phase::WaitingForPackages, _) => Text::new("build.step.waiting_for_packages").into(),
        (Phase::Downloading, _) => Text::new("build.step.downloading").into(),
        (Phase::Building, Some(total)) => Text::new("build.step.building").with(&[
            ("done", &progress.done.to_string()),
            ("total", &total.to_string()),
        ]),
        (Phase::Building, None) => {
            Text::new("build.step.building_without_total").count(progress.done, &[])
        }
        _ => Text::new("build.step.preparing").into(),
    }
}

/// Returns how much of a build is done, from 0 to 100, or nothing while nobody knows.
#[expect(
    clippy::cast_precision_loss,
    clippy::as_conversions,
    reason = "a bar on the screen needs no more than a few digits"
)]
pub(super) fn percent(progress: &Progress) -> Option<f32> {
    let total = progress.total.filter(|total| *total > 0)?;
    (progress.phase == Phase::Building).then_some(progress.done as f32 / total as f32 * 100.)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use gpui_kit::SharedString;
    use wrensmith_build::{Phase, Progress};
    use wrensmith_project::trust::TrustEnded;

    use super::{percent, progress, trust_ended};

    #[test]
    fn each_end_of_trust_has_words_of_its_own() {
        let ends = [
            TrustEnded::ProgramsChanged,
            TrustEnded::GitChanged,
            TrustEnded::NoAnswers,
            TrustEnded::TakenBack,
            TrustEnded::AnotherRepository,
            TrustEnded::GitRefuses,
            TrustEnded::Unreadable,
            TrustEnded::TookTooLong,
            TrustEnded::AnotherFolder,
            TrustEnded::Away,
            TrustEnded::Closed,
            TrustEnded::DiskWasAway,
        ];
        let words: BTreeSet<_> = ends.map(|end| SharedString::from(trust_ended(end))).into();
        assert_eq!(words.len(), ends.len());
    }

    /// Cargo knows the number of parts only once it builds, and it never knows the time.
    #[test]
    fn a_build_says_only_what_cargo_knows() {
        let at = |phase, done, total| Progress {
            phase,
            done,
            total,
            ..Progress::default()
        };
        let building = at(Phase::Building, 214, Some(391));
        assert_eq!(progress(&building), "214 of 391 parts");
        assert!(percent(&building).is_some_and(|part| (54. ..55.).contains(&part)));
        for early in [
            at(Phase::Preparing, 0, None),
            at(Phase::Downloading, 0, None),
            at(Phase::Building, 3, None),
            at(Phase::Building, 0, Some(0)),
        ] {
            assert_eq!(percent(&early), None, "{early:?}");
        }
    }
}
