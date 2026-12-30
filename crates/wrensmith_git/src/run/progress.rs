// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

/// How far a command is. A part that Git did not say is missing.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Progress {
    /// What it does now.
    pub step: Step,
    /// How many things are done.
    pub done: u64,
    /// How many there are, when that is known.
    pub all: Option<u64>,
    /// What came or went so far, as in `1.20 MiB | 3.00 MiB/s`.
    pub amount: Option<String>,
}

/// What Git does. Each has its own count, which starts again at zero.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum Step {
    /// The server or this computer looks for what the other side does not have.
    Counting,
    /// It is made small for the way.
    Compressing,
    /// It comes in.
    Receiving,
    /// It goes out.
    Sending,
    /// What came in is put together and checked.
    PuttingTogether,
    /// Files are written into the project.
    WritingFiles,
    /// Large files come in with Git LFS, or another filter works on files.
    LargeFiles,
    /// One commit after the other gets a new place.
    Rebasing,
}

/// Reads a line such as `Receiving objects:  45% (9/20), 1.20 MiB | 3.00 MiB/s`.
///
/// Git does not promise this form (`progress.c`). A line that is something else counts as words.
pub(super) fn read(line: &str) -> Option<Progress> {
    let line = line.trim_matches(|sign: char| sign.is_whitespace() || sign == '\u{1b}');
    let line = line.strip_suffix("[K").unwrap_or(line);
    let line = line.trim_matches(|sign: char| sign.is_whitespace() || sign == '\u{1b}');
    let line = line.strip_prefix("remote: ").unwrap_or(line);
    if let Some(rest) = line.strip_prefix("Rebasing (") {
        let (done, all) = rest.strip_suffix(')')?.split_once('/')?;
        return Some(Progress {
            step: Step::Rebasing,
            done: done.parse().ok()?,
            all: Some(all.parse().ok()?),
            amount: None,
        });
    }
    let (title, rest) = line.split_once(": ")?;
    let step = match title {
        "Enumerating objects" | "Counting objects" => Step::Counting,
        "Compressing objects" => Step::Compressing,
        "Receiving objects" | "Unpacking objects" => Step::Receiving,
        "Writing objects" => Step::Sending,
        "Resolving deltas" | "Checking objects" | "Checking connectivity" => Step::PuttingTogether,
        "Updating files" | "Checking out files" => Step::WritingFiles,
        "Filtering content" => Step::LargeFiles,
        _ => return None,
    };
    let mut parts = rest.trim().split(", ");
    let count = parts.next()?;
    let (done, all) = match count.split_once("% (") {
        Some((_, count)) => {
            let (done, all) = count.strip_suffix(')')?.split_once('/')?;
            (done.parse().ok()?, Some(all.parse().ok()?))
        }
        None => (count.parse().ok()?, None),
    };
    let amount = parts
        .next()
        .filter(|amount| amount.contains("iB") || amount.contains("bytes"));
    Some(Progress {
        step,
        done,
        all,
        amount: amount.map(ToOwned::to_owned),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_progress_of_git_is_read() {
        for (line, step, done, all, amount) in [
            (
                "Receiving objects:  45% (9/20), 1.20 MiB | 3.00 MiB/s",
                Step::Receiving,
                9,
                Some(20),
                Some("1.20 MiB | 3.00 MiB/s"),
            ),
            (
                "Receiving objects: 100% (4/4), 267 bytes | 267.00 KiB/s, done.",
                Step::Receiving,
                4,
                Some(4),
                Some("267 bytes | 267.00 KiB/s"),
            ),
            (
                "remote: Counting objects: 100% (7/7), done.        ",
                Step::Counting,
                7,
                Some(7),
                None,
            ),
            (
                "Enumerating objects: 12, done.",
                Step::Counting,
                12,
                None,
                None,
            ),
            ("Rebasing (2/3)", Step::Rebasing, 2, Some(3), None),
        ] {
            let amount = amount.map(ToOwned::to_owned);
            let expected = Progress {
                step,
                done,
                all,
                amount,
            };
            assert_eq!(read(line), Some(expected), "{line}");
        }
    }

    #[test]
    fn other_lines_are_words() {
        for line in [
            "",
            "fatal: no",
            "remote: Receiving objects are late",
            "Receiving objects: soon",
            "Receiving objects: 5% (1/",
            "Rebasing (x/y)",
            "Writing objects: 99999999999999999999999",
        ] {
            assert_eq!(read(line), None, "{line}");
        }
    }
}
