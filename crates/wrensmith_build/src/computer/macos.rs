// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::{Answer, State, Tools, WhyUnknown, of_the_system, version_of, without_helper};

/// What `xcrun` ends with when nobody agreed to the licence of Xcode yet.
const LICENCE: wrensmith_process::Ended = wrensmith_process::Ended::Code(69);

/// Looks for the command line tools, without the window that macOS opens when they are missing.
///
/// Every tool in `/usr/bin` opens that window. `xcode-select -p` only says where the tools are.
pub(super) fn tools(tools: Tools<'_>) -> State {
    let Some(select) = of_the_system(&tools.places.apple.join("xcode-select")) else {
        return State::Unknown(WhyUnknown::CannotTell { is_held_up: false });
    };
    let answer = tools.ask(select, &["-p"]);
    let folder = match &answer {
        Answer::Said { ended, text, .. } if ended.went_well() => text.trim(),
        Answer::Said { .. } => return State::Missing(vec!["clang".to_owned()]),
        other => return State::Unknown(without_helper(other)),
    };
    // The folder stays chosen when somebody deletes Xcode.
    if !std::path::Path::new(folder).is_dir() {
        return State::Missing(vec!["clang".to_owned()]);
    }
    let Some(run) = of_the_system(&tools.places.apple.join("xcrun")) else {
        return State::Unknown(WhyUnknown::CannotTell { is_held_up: false });
    };
    match tools.ask(run, &["clang", "--version"]) {
        Answer::Said { ended: LICENCE, .. } => State::Unknown(WhyUnknown::LicenceOfXcode),
        Answer::Said { ended, .. } if !ended.went_well() => {
            State::Missing(vec!["clang".to_owned()])
        }
        answer @ Answer::Said { .. } => version_of(&answer, "clang"),
        other => State::Unknown(without_helper(&other)),
    }
}
