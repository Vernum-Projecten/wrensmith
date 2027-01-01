// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::path::{Path, PathBuf};

use gpui_kit::SharedString;
use wrensmith_build::computer::{Checked, Part, State, WhyUnknown};
use wrensmith_project::Foreign;

use crate::language::Text;

/// Returns the name of a part.
pub(super) fn name(part: Part) -> Text {
    match part {
        Part::Rust => Text::new("computer.part.rust"),
        Part::AppleTools => Text::new("computer.part.apple_tools"),
        Part::VisualStudio => Text::new("computer.part.visual_studio"),
        Part::CCompiler => Text::new("computer.part.c_compiler"),
        Part::LinuxLibraries => Text::new("computer.part.linux_libraries"),
        Part::Git => Text::new("computer.part.git"),
        _ => Text::new("computer.part.unnamed"),
    }
}

/// Says what a part is for.
pub(super) fn purpose(part: Part) -> Text {
    match part {
        Part::Rust => Text::new("computer.purpose.rust"),
        Part::AppleTools | Part::VisualStudio => Text::new("computer.purpose.linker"),
        Part::CCompiler => Text::new("computer.purpose.c_compiler"),
        Part::LinuxLibraries => Text::new("computer.purpose.linux_libraries"),
        Part::Git => Text::new("computer.purpose.git"),
        _ => Text::new("computer.purpose.unnamed"),
    }
}

/// Says what the check found, in one or two sentences.
pub(crate) fn state(found: &Checked) -> SharedString {
    match &found.state {
        State::Found(Some(version)) => {
            Text::new("computer.state.found_version").with(&[("version", &shown(version))])
        }
        State::Found(None) => Text::new("computer.state.found").into(),
        State::NotUsed => Text::new("computer.state.not_used").into(),
        State::TooOld { found, needed } => Text::new("computer.state.too_old").with(&[
            ("found", &shown(&found.to_string())),
            ("needed", &needed.to_string()),
        ]),
        State::Missing(names) if found.part == Part::VisualStudio => visual_studio(names),
        State::Missing(names) if found.part == Part::LinuxLibraries => {
            Text::new("computer.state.missing_named").with(&[("names", &list(names))])
        }
        State::Missing(_) => Text::new("computer.state.missing").into(),
        State::NotSeen(names) if found.part == Part::LinuxLibraries => {
            Text::new("computer.state.not_seen_named").with(&[("names", &list(names))])
        }
        State::NotSeen(_) => Text::new("computer.state.not_seen").into(),
        State::Unknown(why) => unknown(why),
    }
}

/// Microsoft has these two in one installer, under names of their own.
fn visual_studio(names: &[String]) -> SharedString {
    let has = |name: &str| names.iter().any(|one| one == name);
    match (has("msvc"), has("windows-sdk")) {
        (true, false) => Text::new("computer.state.missing_msvc").into(),
        (false, true) => Text::new("computer.state.missing_sdk").into(),
        _ => Text::new("computer.state.missing_msvc_and_sdk").into(),
    }
}

/// Says that a program which the person chose does not start, and where to choose another one.
pub(crate) fn chosen_does_not_start(file: &Path) -> SharedString {
    let file = Foreign::<PathBuf>::from(file).to_string();
    Text::new("computer.unknown.chosen_does_not_start").with(&[("file", &file)])
}

fn unknown(why: &WhyUnknown) -> SharedString {
    match why {
        WhyUnknown::DidNotStart(reason) => {
            Text::new("computer.unknown.did_not_start_because").with(&[("reason", &shown(reason))])
        }
        WhyUnknown::NotStarted(Some(reason)) => {
            Text::new("computer.unknown.not_started").with(&[("reason", &shown(reason))])
        }
        WhyUnknown::NotStarted(None) => Text::new("computer.unknown.did_not_start").into(),
        WhyUnknown::CannotTell { is_held_up: true } => {
            Text::new("computer.unknown.cannot_tell_held_up").into()
        }
        WhyUnknown::CannotTell { is_held_up: false } => {
            Text::new("computer.unknown.cannot_tell").into()
        }
        WhyUnknown::ChosenDoesNotStart(file) => chosen_does_not_start(file),
        WhyUnknown::HeldUp => Text::new("computer.unknown.held_up").into(),
        WhyUnknown::TookTooLong => Text::new("computer.unknown.took_too_long").into(),
        WhyUnknown::GaveAnError(error) => {
            Text::new("computer.unknown.gave_an_error").with(&[("error", &shown(error))])
        }
        WhyUnknown::LicenceOfXcode => Text::new("computer.unknown.licence_of_xcode").into(),
        WhyUnknown::NoToolchain => Text::new("computer.unknown.no_toolchain").into(),
        WhyUnknown::Libraries(names) => {
            Text::new("computer.unknown.libraries").with(&[("names", &list(names))])
        }
        _ => Text::new("computer.unknown.strange_answer").into(),
    }
}

fn list(names: &[String]) -> String {
    let names: Vec<_> = names.iter().map(|name| shown(name)).collect();
    names.join(", ")
}

/// What a tool says about itself is no text of ours.
fn shown(text: &str) -> String {
    Foreign::<String>::from(text).to_string()
}
