// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use wrensmith_project::Foreign;

/// How far a build is.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Progress {
    /// What Cargo does now.
    pub phase: Phase,
    /// The parts that are done, among them those that were done before.
    pub done: u64,
    /// All parts, or nothing while Cargo has not said it.
    pub total: Option<u64>,
    /// The parts that are being built now. It does not have to be all of them.
    pub now: Vec<Foreign<String>>,
    /// The mistakes in the code so far.
    pub errors: u64,
    /// The warnings so far.
    pub warnings: u64,
}

/// What Cargo does.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[non_exhaustive]
pub enum Phase {
    /// Cargo starts, reads the project and chooses versions.
    #[default]
    Preparing,
    /// Another Cargo works in the same folder, and this one waits for it.
    Waiting,
    /// Another Cargo on this computer uses the packages that all projects share, and this one waits for it.
    WaitingForPackages,
    /// It gets crates from the internet.
    Downloading,
    /// It builds.
    Building,
}

/// What a line of the error output is about.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum Line {
    /// The bar with how far the build is.
    Bar {
        done: u64,
        total: u64,
        now: Vec<Foreign<String>>,
    },
    /// Something that Cargo starts to do.
    Phase(Phase),
    /// Words for people.
    Words,
}

/// Reads a line of Cargo. What it does not know are words.
///
/// The bar looks like `Building [=====>    ] 7/16: serde_core, regex-syntax(build.rs)`.
// NOTE: Cargo 1.101 `src/util/progress.rs` draws it. No JSON message has these numbers.
pub(super) fn read(line: &str) -> Line {
    let line = line.trim();
    if let Some(bar) = bar(line) {
        return bar;
    }
    let mut words = line.split_whitespace();
    let phase = match (words.next(), words.next()) {
        // NOTE: Cargo 1.101 `src/util/flock.rs` writes it. The locks of a folder are "build directory" and "artifact
        // directory". Those of `src/util/cache_lock.rs` all have "package cache" in their name.
        (Some("Blocking"), Some("waiting")) if line.contains("package cache") => {
            Phase::WaitingForPackages
        }
        (Some("Blocking"), Some("waiting")) => Phase::Waiting,
        (Some("Updating" | "Locking" | "Adding"), Some(_)) => Phase::Preparing,
        (Some("Downloading" | "Downloaded"), Some(_)) => Phase::Downloading,
        (Some("Compiling" | "Checking" | "Fresh"), Some(_)) => Phase::Building,
        _ => return Line::Words,
    };
    Line::Phase(phase)
}

fn bar(line: &str) -> Option<Line> {
    let rest = line.strip_prefix("Building [")?;
    let (drawn, rest) = rest.split_once("] ")?;
    if !drawn.chars().all(|sign| matches!(sign, '=' | '>' | ' ')) {
        return None;
    }
    let (numbers, names) = rest.split_once(": ").unwrap_or((rest, ""));
    let (done, total) = numbers.trim().split_once('/')?;
    let (done, total) = (done.parse().ok()?, total.parse().ok()?);
    (done <= total).then(|| Line::Bar {
        done,
        total,
        now: names
            .split(", ")
            // The last name is cut when there is no room for it.
            .filter(|name| !name.ends_with("...") && !name.ends_with('…'))
            .map(|name| name.split_once('(').map_or(name, |(name, _)| name).trim())
            .filter(|name| !name.is_empty())
            .map(Foreign::from)
            .collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bar_of_cargo_is_read() {
        let line = "    Building [=======>                    ] 5/16: aho-corasick, serde_json(build.rs), regex-sy...      ";
        assert_eq!(
            read(line),
            Line::Bar {
                done: 5,
                total: 16,
                now: vec!["aho-corasick".into(), "serde_json".into()]
            }
        );
        let end = "Building [===] 16/16";
        assert!(matches!(read(end), Line::Bar { done: 16, total: 16, now } if now.is_empty()));
    }

    #[test]
    fn what_looks_like_a_bar_and_is_none_changes_nothing() {
        for line in [
            "Building [x] 1/2: a",
            "Building [=] 3/2: a",
            "Building [=] 1/99999999999999999999999: a",
            "Building [=] -1/2",
            "Building a house",
            "warning: unused variable",
            "",
        ] {
            assert_eq!(read(line), Line::Words, "{line}");
        }
    }

    #[test]
    fn each_phase_has_its_words() {
        for (line, phase) in [
            ("    Updating crates.io index", Phase::Preparing),
            (
                "    Blocking waiting for file lock on build directory",
                Phase::Waiting,
            ),
            (
                "    Blocking waiting for file lock on artifact directory",
                Phase::Waiting,
            ),
            (
                "    Blocking waiting for file lock on package cache",
                Phase::WaitingForPackages,
            ),
            (
                "    Blocking waiting for file lock on shared package cache",
                Phase::WaitingForPackages,
            ),
            (
                " Downloading 8 crates, remaining bytes: 826.7KiB",
                Phase::Downloading,
            ),
            ("   Compiling memchr v2.8.4", Phase::Building),
        ] {
            assert_eq!(read(line), Line::Phase(phase), "{line}");
        }
    }
}
