// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use wrensmith_project::System;

use super::{Part, Places, State, WhyUnknown, linux};

/// A way to get what is missing. The app shows it, and the user decides and does it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Help {
    /// An official page.
    Page(&'static str),
    /// An official command, for a terminal.
    Command(&'static str),
}

const RUST_PAGE: Help = Help::Page("https://rust-lang.org/tools/install/");
const RUST_COMMAND: Help =
    Help::Command("curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh");
/// <https://rust-lang.github.io/rustup/basics.html>
const RUST_NEWER: Help = Help::Command("rustup update stable");
const RUST_CHOOSE: Help = Help::Command("rustup default stable");

/// Bevy names this command for macOS. Apple describes it in Technical Note TN2339.
const APPLE_COMMAND: Help = Help::Command("xcode-select --install");
const APPLE_PAGE: Help =
    Help::Page("https://bevy.org/learn/quick-start/getting-started/setup/#macos");
const APPLE_LICENCE: Help = Help::Command("sudo xcodebuild -license");

const VISUAL_STUDIO_PAGE: Help =
    Help::Page("https://rust-lang.github.io/rustup/installation/windows-msvc.html");

/// The page of Bevy for Linux, which has every distribution that it knows.
pub(super) const LINUX_PAGE: &str =
    "https://github.com/bevyengine/bevy/blob/v0.20.1/docs/linux_dependencies.md";

pub(super) fn for_part(part: Part, state: &State, places: &Places) -> Vec<Help> {
    match (part, state) {
        // It is there, so nobody has to get it. One that the person chose has no other in its place either.
        (
            _,
            State::Unknown(
                WhyUnknown::ChosenDoesNotStart(_)
                | WhyUnknown::DidNotStart(_)
                | WhyUnknown::NotStarted(_)
                | WhyUnknown::HeldUp
                | WhyUnknown::TookTooLong,
            ),
        ) => Vec::new(),
        (Part::Rust, State::TooOld { .. }) => vec![RUST_NEWER, RUST_PAGE],
        (Part::Rust, State::Unknown(WhyUnknown::NoToolchain)) => vec![RUST_CHOOSE, RUST_PAGE],
        (Part::Rust, _) => match places.system {
            System::Windows => vec![RUST_PAGE],
            System::MacOs | System::Linux => vec![RUST_COMMAND, RUST_PAGE],
        },
        (Part::AppleTools | Part::Git, State::Unknown(WhyUnknown::LicenceOfXcode)) => {
            vec![APPLE_LICENCE]
        }
        (Part::AppleTools, _) => vec![APPLE_COMMAND, APPLE_PAGE],
        (Part::VisualStudio, _) => vec![VISUAL_STUDIO_PAGE],
        (Part::CCompiler | Part::LinuxLibraries, _) => linux::command(&places.os_release)
            .map(Help::Command)
            .into_iter()
            .chain([Help::Page(LINUX_PAGE)])
            .collect(),
        (Part::Git, _) => vec![Help::Page(match places.system {
            System::Windows => "https://git-scm.com/install/windows",
            System::MacOs => "https://git-scm.com/install/mac",
            System::Linux => "https://git-scm.com/install/linux",
        })],
    }
}

#[cfg(test)]
mod tests {
    use wrensmith_project::bevy;

    use super::LINUX_PAGE;

    #[test]
    fn the_page_is_for_the_supported_bevy() {
        assert!(LINUX_PAGE.contains(&format!("/v{}/", bevy::SUPPORTED)));
    }
}
