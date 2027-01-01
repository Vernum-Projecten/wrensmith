// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::io::{self, Read};
use std::path::Path;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use wrensmith_process::{Folder, Output, Program, Programs, Running, Start, StartError, Word};
use wrensmith_project::look::Game;
use wrensmith_project::trust::TrustedProject;

use super::shared::Shared;
use super::{NotStarted, Outcome, lines, messages, progress};

/// How often to look whether Cargo ended. A request to stop is heard at once.
const LOOK: Duration = Duration::from_millis(100);

/// The time that Cargo and the compilers get to end by themselves.
const ENDING: Duration = Duration::from_secs(5);

/// How long to wait for the rest of the output. A tool that Cargo started and left behind, such as
/// a cache for the compiler, can hold it open for ever.
const REST: Duration = Duration::from_secs(2);

/// How long the last line of Cargo can take on a very busy computer, after Cargo ended well.
const LAST_LINE: Duration = Duration::from_secs(60);

/// Does all the work of a build in threads of its own.
pub(super) fn in_the_background(
    programs: &Arc<Programs>,
    project: &TrustedProject,
    game: &Game,
    shared: &Arc<Shared>,
) -> io::Result<()> {
    let (programs, project, game) = (Arc::clone(programs), project.clone(), game.clone());
    let shared = Arc::clone(shared);
    thread::Builder::new()
        .name("build".into())
        .spawn(move || {
            let outcome = run(&programs, &project, &game, &shared);
            shared.finish(outcome.unwrap_or_else(Outcome::NotStarted));
        })
        .map(drop)
}

fn run(
    programs: &Programs,
    project: &TrustedProject,
    game: &Game,
    shared: &Arc<Shared>,
) -> Result<Outcome, NotStarted> {
    if shared.must_stop() {
        return Ok(Outcome::Stopped);
    }
    may_start(project, game)?;
    let manifest = game.manifest.absolute();
    let started = programs.start_while(cargo(project, game), &|| !shared.must_stop());
    let mut running = match started {
        Err(StartError::Stopped) => return Ok(Outcome::Stopped),
        started => started?,
    };
    let output = running.take_output();
    let errors = running.take_errors();
    listen("messages of Cargo", output, shared, |shared, line| {
        if let Some(said) = messages::read(line) {
            shared.take(said);
        }
    })?;
    listen("words of Cargo", errors, shared, |shared, line| {
        shared.hear(line, progress::read(line));
    })?;
    Ok(wait(&mut running, manifest, game, shared))
}

/// Looks again whether a game may start, shortly before it does.
pub(crate) fn may_start(project: &TrustedProject, game: &Game) -> Result<(), NotStarted> {
    let folder = project.root().folder();
    if !game.manifest.absolute().starts_with(folder) {
        return Err(NotStarted::OtherProject);
    }
    // Without it the answer about trust would only say that something else is in its place.
    if !folder.is_dir() {
        return Err(NotStarted::FolderGone);
    }
    Ok(project.still_holds()?)
}

/// Describes the start of Cargo. A variable counts more than a settings file of the project.
fn cargo(project: &TrustedProject, game: &Game) -> Start {
    Start::new(Program::named("cargo"), Folder::project(project))
        .arguments(["build", "--message-format=json", "--manifest-path"].map(Word::fixed))
        .argument(Word::in_project(&game.manifest))
        .set("CARGO_TERM_PROGRESS_WHEN", Word::fixed("always"))
        // Wide enough for some names after the bar.
        .set("CARGO_TERM_PROGRESS_WIDTH", Word::fixed("200"))
        .set("CARGO_TERM_PROGRESS_TERM_INTEGRATION", Word::fixed("false"))
        .set("CARGO_TERM_COLOR", Word::fixed("never"))
        .set("CARGO_TERM_QUIET", Word::fixed("false"))
        .set("CARGO_TERM_VERBOSE", Word::fixed("false"))
        // The app never installs something by itself, so a missing toolchain is an answer.
        .set("RUSTUP_AUTO_INSTALL", Word::fixed("0"))
        .output(Output::Direct)
        .errors(Output::Direct)
}

fn listen(
    name: &str,
    pipe: Option<impl Read + Send + 'static>,
    shared: &Arc<Shared>,
    hear: fn(&Shared, &str),
) -> Result<(), NotStarted> {
    let shared = Arc::clone(shared);
    thread::Builder::new()
        .name(name.into())
        .spawn(move || {
            if let Some(pipe) = pipe {
                lines::each(pipe, |line| hear(&shared, line));
            }
            shared.an_output_ended();
        })
        .map(drop)
        .map_err(NotStarted::System)
}

fn wait(running: &mut Running, manifest: &Path, game: &Game, shared: &Shared) -> Outcome {
    let ended = loop {
        if let Some(ended) = running.ended() {
            break Some(ended);
        }
        if shared.wait_for_stop(LOOK) {
            break match running.end(ENDING) {
                Ok(ended) => Some(ended),
                Err(error) => {
                    tracing::warn!(%error, "a build does not stop");
                    None
                }
            };
        }
    };
    shared.wait_for_the_outputs(REST);
    if !ended.is_some_and(wrensmith_process::Ended::went_well) {
        return if shared.must_stop() {
            Outcome::Stopped
        } else {
            Outcome::Failed(shared.failure())
        };
    }
    match shared.last_line(LAST_LINE) {
        Some(true) => Outcome::Succeeded {
            program: shared.program(
                manifest,
                game.default_program
                    .as_ref()
                    .map(|name| name.raw().as_str()),
            ),
        },
        Some(false) => Outcome::Failed(shared.failure()),
        None if shared.must_stop() => Outcome::Stopped,
        None => Outcome::Unheard,
    }
}
