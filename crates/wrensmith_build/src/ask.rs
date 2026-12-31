// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Asks a program one short question, such as its version.

use std::path::PathBuf;
use std::time::Duration;

use wrensmith_process::{
    Ended, Folder, Output, Program, Programs, Running, Start, StartError, Word,
};

/// A program that takes longer than this for its version hangs.
const LIMIT: Duration = Duration::from_secs(20);

/// The time that a program gets to end after that.
const ENDING: Duration = Duration::from_secs(1);

/// More than any of these programs says.
const MOST: usize = 256 * 1024;

/// What came of a question.
#[derive(Debug)]
pub(crate) enum Answer {
    Said {
        ended: Ended,
        text: String,
        errors: String,
    },
    /// There is no such program.
    NotFound,
    /// The user chose this file, and it does not start.
    ChosenDoesNotStart(PathBuf),
    /// It did not start, for this reason.
    NotStarted(String),
    /// It did not start or did not end in time.
    TookTooLong,
}

/// Starts a program with fixed arguments and waits for its answer.
pub(crate) fn ask(
    programs: &Programs,
    program: Program,
    folder: Folder,
    arguments: &[&'static str],
) -> Answer {
    let chosen = programs.chosen_place(&program);
    let start = Start::new(program, folder);
    let start = start
        .arguments(arguments.iter().copied().map(Word::fixed))
        // Tools translate what they say, and we read it.
        .set("LC_ALL", Word::fixed("C"))
        // `rustup` would download a toolchain that is missing, and we install nothing.
        .set("RUSTUP_AUTO_INSTALL", Word::fixed("0"))
        .output(Output::Keep { bytes: MOST })
        .errors(Output::Keep { bytes: MOST });
    match (answer(programs.start(start)), chosen) {
        (Answer::NotFound | Answer::NotStarted(_), Some(place)) => {
            Answer::ChosenDoesNotStart(place)
        }
        (answer, _) => answer,
    }
}

/// Waits for the answer of a program that keeps its output.
pub(crate) fn answer(started: Result<Running, StartError>) -> Answer {
    let mut running = match started {
        Ok(running) => running,
        Err(StartError::Find(_)) => return Answer::NotFound,
        Err(error @ StartError::NoAnswer(_)) => {
            tracing::warn!(%error, "a tool of the computer did not start in time");
            return Answer::TookTooLong;
        }
        Err(error) => {
            tracing::warn!(%error, "a tool of the computer did not start");
            let why = std::error::Error::source(&error).map(ToString::to_string);
            let why = why.map_or_else(|| error.to_string(), |why| format!("{error}: {why}"));
            return Answer::NotStarted(why);
        }
    };
    let Some(ended) = running.wait(LIMIT) else {
        if let Err(error) = running.end(ENDING) {
            tracing::warn!(%error, "a tool of the computer does not end");
        }
        return Answer::TookTooLong;
    };
    let said = |kept: Option<&wrensmith_process::Kept>| {
        kept.map_or_default(|kept| {
            // Something that the program left behind can keep the output open.
            let _ended: bool = kept.wait_for_the_end(ENDING);
            kept.take().text
        })
    };
    Answer::Said {
        ended,
        text: said(running.output()),
        errors: said(running.errors()),
    }
}
