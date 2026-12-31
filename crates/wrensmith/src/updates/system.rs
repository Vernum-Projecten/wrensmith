// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The name of this system. The updater compares numbers, and nobody knows the build of a Windows.

use std::env::consts::OS;

use gpui_kit::SharedString;

use crate::language::Text;

/// The first build of Windows 11. Windows 10 ended with 19045.
///
/// <https://learn.microsoft.com/en-us/windows/release-health/windows11-release-information> and
/// <https://learn.microsoft.com/en-us/windows/release-health/release-information>, read on 2026-12-31.
const WINDOWS_11: u32 = 22_000;

/// How the system calls itself, when it does.
#[derive(Clone, Debug, Default)]
pub(super) struct SystemName(Option<String>);

impl SystemName {
    /// Reads a file or the registry. Call it away from the interface.
    pub(super) fn read() -> Self {
        if cfg!(windows) {
            return Self(sysinfo::System::long_os_version().ok());
        }
        // NOTE: our own design; a system without this file has no name here, and the words say less.
        let files = ["/etc/os-release", "/usr/lib/os-release"].into_iter();
        let mut texts = files.filter_map(|file| std::fs::read_to_string(file).ok());
        Self(texts.next().and_then(|text| pretty(&text)))
    }

    /// Says which system a version needs, and which one is here.
    pub(super) fn too_old(&self, version: &str, oldest: &str, present: &str) -> SharedString {
        self.too_old_on(OS, version, oldest, present)
    }

    fn too_old_on(&self, os: &str, version: &str, oldest: &str, present: &str) -> SharedString {
        let mut values = vec![
            ("version", version),
            ("oldest", oldest),
            ("present", present),
        ];
        match (os, &self.0) {
            ("macos", _) => Text::new("updates.too_old.macos").with(&values),
            ("windows", name) => {
                // A server has builds of its own, and its name says that it is one.
                let is_server = name.as_ref().is_some_and(|name| name.contains("Server"));
                values.push(("needed", windows(oldest, is_server)));
                values.push(("system", windows(present, is_server)));
                Text::new("updates.too_old.windows").with(&values)
            }
            (_, Some(name)) => {
                values.push(("system", name));
                Text::new("updates.too_old.linux").with(&values)
            }
            (_, None) => Text::new("updates.too_old.linux_without_name").with(&values),
        }
    }
}

/// Returns the name of a build of Windows.
fn windows(build: &str, is_server: bool) -> &'static str {
    match build.parse::<u32>() {
        Ok(build) if !is_server && build >= WINDOWS_11 => "Windows 11",
        Ok(_) if !is_server => "Windows 10",
        _ => "Windows",
    }
}

/// Returns the name for people in `os-release`:
/// <https://www.freedesktop.org/software/systemd/man/latest/os-release.html>.
fn pretty(text: &str) -> Option<String> {
    let mut lines = text.lines();
    let value = lines.find_map(|line| line.trim_start().strip_prefix("PRETTY_NAME="))?;
    let value = value.trim().trim_matches(['"', '\'']);
    (!value.is_empty()).then(|| value.to_owned())
}

#[cfg(test)]
mod tests {
    use super::{SystemName, pretty};

    #[test]
    fn a_system_that_is_too_old_has_a_name() {
        let ubuntu = pretty("NAME=\"Ubuntu\"\nPRETTY_NAME=\"Ubuntu 22.04 LTS\"\n");
        let server = Some("Windows Server 2022 Standard".to_owned());
        let home = Some("Windows 10 Home".to_owned());
        for (os, name, oldest, present, expected) in [
            (
                "macos",
                None,
                "15",
                "14.6",
                "needs macOS 15 or newer. You have macOS 14.6.",
            ),
            (
                "windows",
                home,
                "22631",
                "19045",
                "needs Windows 11, build 22631 or newer. You have Windows 10, build 19045.",
            ),
            (
                "windows",
                None,
                "22631",
                "22000",
                "needs Windows 11, build 22631 or newer. You have Windows 11, build 22000.",
            ),
            (
                "windows",
                None,
                "19045",
                "21999",
                "needs Windows 10, build 19045 or newer. You have Windows 10, build 21999.",
            ),
            (
                "windows",
                server,
                "22631",
                "20348",
                "needs Windows, build 22631 or newer. You have Windows, build 20348.",
            ),
            (
                "linux",
                ubuntu,
                "2.39",
                "2.35",
                "needs a newer system, with glibc 2.39. You have Ubuntu 22.04 LTS, with glibc 2.35.",
            ),
            (
                "linux",
                None,
                "2.39",
                "2.35",
                "needs a newer version of your system, with glibc 2.39. You have glibc 2.35.",
            ),
        ] {
            let said = SystemName(name).too_old_on(os, "0.3.0", oldest, present);
            assert_eq!(said, format!("Wrensmith 0.3.0 {expected}"));
        }
    }

    #[test]
    fn only_a_name_that_says_something_counts() {
        for (text, expected) in [
            ("PRETTY_NAME='Arch Linux'", Some("Arch Linux")),
            ("PRETTY_NAME=Fedora", Some("Fedora")),
            ("PRETTY_NAME=\"\"", None),
            ("NAME=Alpine", None),
            ("", None),
        ] {
            assert_eq!(pretty(text).as_deref(), expected, "{text}");
        }
    }
}
