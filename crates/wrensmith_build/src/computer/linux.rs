// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fs;
use std::path::{Path, PathBuf};

use wrensmith_process::{Program, Programs};

use super::{Answer, Places, State, WhyUnknown, ask_there, of_the_system, version_of};

/// The names that `pkg-config` has for the libraries that Bevy builds with.
///
/// <https://github.com/bevyengine/bevy/blob/v0.20.1/docs/linux_dependencies.md>
const TO_BUILD: [&str; 5] = ["alsa", "libudev", "x11", "wayland-client", "xkbcommon"];

/// A library that a game opens when it starts. Bevy names it for Ubuntu.
const TO_RUN: &str = "libxkbcommon-x11.so.0";

/// Commands from the page of Bevy, with the lines for Wayland, by the `ID` of a distribution.
const COMMANDS: [(&str, &str); 9] = [
    (
        "ubuntu",
        "sudo apt-get install g++ pkg-config libx11-dev libasound2-dev libudev-dev libxkbcommon-x11-0 libwayland-dev libxkbcommon-dev",
    ),
    // Debian has the same names, and Ubuntu comes from it.
    (
        "debian",
        "sudo apt-get install g++ pkg-config libx11-dev libasound2-dev libudev-dev libxkbcommon-x11-0 libwayland-dev libxkbcommon-dev",
    ),
    (
        "fedora",
        "sudo dnf install gcc-c++ libX11-devel alsa-lib-devel systemd-devel wayland-devel libxkbcommon-devel",
    ),
    (
        "arch",
        "sudo pacman -S libx11 pkgconf alsa-lib libxcursor libxrandr libxi",
    ),
    (
        "void",
        "sudo xbps-install -S pkgconf alsa-lib-devel libX11-devel eudev-libudev-devel",
    ),
    (
        "opensuse",
        "sudo zypper install libudev-devel gcc-c++ alsa-lib-devel",
    ),
    ("gentoo", "sudo emerge --ask libX11 pkgconf alsa-lib"),
    (
        "clear-linux-os",
        "sudo swupd bundle-add devpkg-alsa-lib devpkg-libgudev",
    ),
    (
        "alpine",
        "sudo apk add gcc libc-dev pkgconf libx11-dev alsa-lib-dev eudev-dev",
    ),
];

/// `rustc` puts a program together with `cc`.
pub(super) fn compiler(programs: &Programs, places: &Places) -> State {
    let answer = ask_there(programs, places, Program::named("cc"), &["--version"]);
    version_of(&answer, "cc")
}

pub(super) fn libraries(programs: &Programs, places: &Places) -> State {
    let mut missing = Vec::new();
    let mut unknown = Vec::new();
    for name in TO_BUILD {
        let asks = Program::named("pkg-config");
        match ask_there(programs, places, asks, &["--exists", name]) {
            Answer::Said { ended, .. } if ended.went_well() => {}
            Answer::Said { .. } => missing.push(name.to_owned()),
            // The crates of Bevy ask it too, so nothing builds without it.
            Answer::NotFound => return State::Missing(vec!["pkg-config".to_owned()]),
            Answer::NotSeen => return State::NotSeen(vec!["pkg-config".to_owned()]),
            Answer::NotStarted(_) | Answer::ChosenDoesNotStart(_) | Answer::TookTooLong => {
                unknown.push(name.to_owned());
            }
        }
    }
    match can_be_opened(programs, places, TO_RUN) {
        Some(true) => {}
        Some(false) => missing.push(TO_RUN.to_owned()),
        None => unknown.push(TO_RUN.to_owned()),
    }
    if !missing.is_empty() {
        State::Missing(missing)
    } else if unknown.is_empty() {
        State::Found(None)
    } else {
        State::Unknown(WhyUnknown::Libraries(unknown))
    }
}

/// Asks the system for the libraries that a program can open. Not every Linux can tell.
fn can_be_opened(programs: &Programs, places: &Places, library: &str) -> Option<bool> {
    // The folder of this program is not in the `PATH` of every user.
    let fixed = of_the_system(Path::new("/sbin/ldconfig"));
    [Some(Program::named("ldconfig")), fixed]
        .into_iter()
        .flatten()
        .find_map(
            |program| match ask_there(programs, places, program, &["-p"]) {
                Answer::Said { ended, text, .. } if ended.went_well() => {
                    Some(text.contains(library))
                }
                Answer::Said { .. }
                | Answer::NotFound
                | Answer::NotSeen
                | Answer::NotStarted(_)
                | Answer::ChosenDoesNotStart(_)
                | Answer::TookTooLong => None,
            },
        )
}

/// Returns the command of Bevy for this Linux, or for the one that it comes from.
pub(super) fn command(os_release: &[PathBuf]) -> Option<&'static str> {
    let text = os_release
        .iter()
        .find_map(|file| fs::read_to_string(file).ok())?;
    let field = |name: &str| {
        let mut lines = text.lines();
        let value = lines.find_map(|line| line.strip_prefix(name)?.strip_prefix('='));
        value.unwrap_or_default().trim().trim_matches(['"', '\''])
    };
    let like = field("ID_LIKE").split_whitespace();
    std::iter::once(field("ID")).chain(like).find_map(|id| {
        let known = |(name, _): &&(&str, &str)| {
            // openSUSE has `opensuse-leap` and `opensuse-tumbleweed`.
            id == *name
                || id
                    .strip_prefix(name)
                    .is_some_and(|rest| rest.starts_with('-'))
        };
        COMMANDS.iter().find(known).map(|(_, command)| *command)
    })
}

#[cfg(test)]
#[expect(
    clippy::panic_in_result_fn,
    reason = "a test uses `?` for its setup and an assertion for its answer"
)]
mod tests {
    use super::command;

    #[test]
    fn each_linux_gets_its_own_command() -> std::io::Result<()> {
        let folder = tempfile::tempdir()?;
        let file = folder.path().join("os-release");
        for (text, start) in [
            (
                "NAME=\"Ubuntu\"\nID=ubuntu\nID_LIKE=debian\n",
                Some("sudo apt-get "),
            ),
            (
                "ID=linuxmint\nID_LIKE=\"ubuntu debian\"\n",
                Some("sudo apt-get "),
            ),
            ("ID=fedora\n", Some("sudo dnf ")),
            (
                "ID=\"rocky\"\nID_LIKE=\"rhel centos fedora\"",
                Some("sudo dnf "),
            ),
            ("ID=manjaro\nID_LIKE=arch", Some("sudo pacman ")),
            ("ID=\"opensuse-tumbleweed\"", Some("sudo zypper ")),
            ("ID=alpine", Some("sudo apk ")),
            ("ID=nixos", None),
            ("", None),
        ] {
            std::fs::write(&file, text)?;
            let found = command(&[folder.path().join("missing"), file.clone()]);
            match start {
                Some(start) => assert!(found.is_some_and(|found| found.starts_with(start))),
                None => assert_eq!(found, None, "{text}"),
            }
        }
        assert_eq!(command(&[]), None);
        Ok(())
    }
}
