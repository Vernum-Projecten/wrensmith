// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Compares the system of this computer with the oldest one that a version needs.

use wrensmith_process::Programs;

use crate::Fits;

/// Compares with `oldest`, which is a version of macOS, a build of Windows, or a version of glibc.
pub(crate) fn fits(oldest: Option<&str>, programs: &Programs) -> Fits {
    oldest.map_or(Fits::Unknown, |oldest| compare(oldest, present(programs)))
}

fn compare(oldest: &str, present: Option<String>) -> Fits {
    let Some(present) = present else {
        return Fits::Unknown;
    };
    match (numbers(oldest), numbers(&present)) {
        (Some(needed), Some(there)) if needed <= there => Fits::Yes,
        (Some(_), Some(_)) => Fits::Needs {
            oldest: oldest.to_owned(),
            present,
        },
        _ => Fits::Unknown,
    }
}

/// Splits `15.2` in its numbers, without zeros at the end.
pub(crate) fn numbers(version: &str) -> Option<Vec<u32>> {
    let mut numbers = version
        .trim()
        .split('.')
        .map(|part| part.parse().ok())
        .collect::<Option<Vec<u32>>>()?;
    while numbers.last() == Some(&0) {
        numbers.pop();
    }
    Some(numbers)
}

#[cfg(target_os = "macos")]
fn present(_programs: &Programs) -> Option<String> {
    sysinfo::System::os_version().ok()
}

#[cfg(windows)]
fn present(_programs: &Programs) -> Option<String> {
    sysinfo::System::kernel_version().ok()
}

/// Asks for the C library, because a program of a newer one does not start.
#[cfg(target_os = "linux")]
fn present(programs: &Programs) -> Option<String> {
    use std::path::Path;
    use std::time::Duration;
    use wrensmith_process::{Folder, Output, Program, Start, Word};

    const LIMIT: Duration = Duration::from_secs(5);
    let start = Start::new(
        Program::named("getconf"),
        Folder::elsewhere(Path::new("/")).ok()?,
    )
    .argument(Word::fixed("GNU_LIBC_VERSION"))
    .output(Output::Keep { bytes: 256 });
    // NOTE: our own design; a system without glibc or this tool is an unknown one, and that is said.
    let running = programs.start(start).ok()?;
    let ended = running.wait(LIMIT)?;
    let output = running.output()?;
    let _ended: bool = output.wait_for_the_end(LIMIT);
    let said = output.take().text;
    let version = said.trim().strip_prefix("glibc ")?;
    ended.went_well().then(|| version.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(oldest: &str, present: &str) -> Fits {
        compare(oldest, Some(present.into()))
    }

    #[test]
    fn numbers_decide_and_not_letters() {
        for (oldest, present) in [
            ("15", "15.0"),
            ("15.0", "15"),
            ("9", "10"),
            ("2.35", "2.39"),
        ] {
            assert_eq!(of(oldest, present), Fits::Yes, "{oldest} {present}");
        }
        assert_eq!(
            of("15.1", "15.0.9"),
            Fits::Needs {
                oldest: "15.1".into(),
                present: "15.0.9".into()
            }
        );
        assert_eq!(of("fifteen", "15"), Fits::Unknown);
        assert_eq!(of("15", "new"), Fits::Unknown);
        assert_eq!(compare("15", None), Fits::Unknown);
    }
}
