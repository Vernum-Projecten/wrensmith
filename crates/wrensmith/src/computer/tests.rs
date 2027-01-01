// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::path::PathBuf;
use std::sync::Mutex;

use wrensmith_build::computer::{Checked, Part, State, WhyUnknown};

use super::note;

/// The jobs that start the installed app read these lines.
#[test]
fn the_log_names_a_tool_and_its_version_and_no_path() {
    let log = tempfile::NamedTempFile::new().unwrap();
    let listener = tracing_subscriber::fmt()
        .with_writer(Mutex::new(log.reopen().unwrap()))
        .with_ansi(false)
        .without_time()
        .with_target(false)
        .finish();
    let chosen = PathBuf::from("/home/ada/bin/git");
    tracing::subscriber::with_default(listener, || {
        for (part, state) in [
            (Part::Git, State::Found(Some("2.43.0".into()))),
            (Part::LinuxLibraries, State::Found(None)),
            (
                Part::Rust,
                State::TooOld {
                    found: semver::Version::new(1, 80, 0),
                    needed: semver::Version::new(1, 95, 0),
                },
            ),
            (Part::CCompiler, State::Missing(vec!["cc".into()])),
            (Part::VisualStudio, State::NotUsed),
            (
                Part::Git,
                State::Unknown(WhyUnknown::ChosenDoesNotStart(chosen)),
            ),
        ] {
            note(&Checked {
                part,
                state,
                help: Vec::new(),
            });
        }
    });
    let said = std::fs::read_to_string(log.path()).unwrap();
    let lines: Vec<_> = said.lines().map(str::trim).collect();
    assert_eq!(
        lines,
        [
            "INFO a tool was found part=Git version=\"2.43.0\"",
            "INFO a tool was found part=LinuxLibraries version=\"none\"",
            "INFO a tool is too old part=Rust version=1.80.0",
            "INFO a tool is missing part=CCompiler",
            "INFO a tool is not used part=VisualStudio",
            "INFO a tool gave no answer part=Git",
        ]
    );
}
