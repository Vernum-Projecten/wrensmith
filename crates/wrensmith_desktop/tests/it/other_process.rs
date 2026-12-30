// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Another process that runs one step of a test.

use std::env;
use std::io::{self, BufRead as _, BufReader, Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, ExitStatus, Stdio};

use wrensmith_project::{Build, Folders};

use crate::{Outcome, crashes, runs, starts};

const STEP: &str = "WRENSMITH_TEST_STEP";
const FOLDER: &str = "WRENSMITH_TEST_FOLDER";

/// The process that the other tests start. On its own it does nothing.
#[test]
#[ignore = "other tests start it"]
fn runs_one_step() -> Outcome {
    let (Ok(step), Some(folder)) = (env::var(STEP), env::var_os(FOLDER)) else {
        return Ok(());
    };
    let folders = Folders::inside(Path::new(&folder), Build::Release);
    match step.as_str() {
        "runs_and_waits" => runs::runs_and_waits(&folders),
        "runs_and_ends_well" => runs::runs_and_ends_well(&folders),
        "panics_with_a_secret" => crashes::panics_with_a_secret(Path::new(&folder)),
        "is_the_first" => starts::is_the_first(&folders),
        "hangs_as_the_first" => starts::hangs_as_the_first(&folders),
        other => Err(format!("no such step: {other}").into()),
    }
}

/// Tells the test that a step reached a point.
pub(crate) fn tell(what: &str) -> io::Result<()> {
    let mut output = io::stdout().lock();
    writeln!(output, "\nTOLD {what}")?;
    output.flush()
}

/// Waits until the test closes the input, or for ever when the test kills this process.
pub(crate) fn wait() -> io::Result<()> {
    io::stdin().read_to_end(&mut Vec::new()).map(|_| ())
}

pub(crate) struct Other {
    process: Child,
    input: Option<ChildStdin>,
    output: BufReader<ChildStdout>,
}

impl Other {
    #[expect(
        clippy::disallowed_types,
        reason = "a test starts itself a second time"
    )]
    pub(crate) fn start(step: &str, folder: &Path) -> io::Result<Self> {
        let mut process = std::process::Command::new(env::current_exe()?)
            .args(["other_process::runs_one_step", "--exact", "--ignored"])
            .arg("--nocapture")
            .env(STEP, step)
            .env(FOLDER, folder)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let input = process.stdin.take();
        let output = process.stdout.take().ok_or(io::ErrorKind::BrokenPipe)?;
        Ok(Self {
            process,
            input,
            output: BufReader::new(output),
        })
    }

    /// Waits for the next thing that the process [tells](tell).
    pub(crate) fn hear(&mut self) -> io::Result<String> {
        let mut line = String::new();
        loop {
            line.clear();
            if self.output.read_line(&mut line)? == 0 {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            if let Some(what) = line.trim_end().strip_prefix("TOLD ") {
                return Ok(what.to_owned());
            }
        }
    }

    pub(crate) fn kill(mut self) -> io::Result<ExitStatus> {
        self.process.kill()?;
        self.process.wait()
    }

    /// Lets the process go on to its end, and returns what it wrote as errors.
    pub(crate) fn finish(mut self) -> io::Result<(ExitStatus, String)> {
        drop(self.input.take());
        let mut errors = String::new();
        if let Some(mut stderr) = self.process.stderr.take() {
            stderr.read_to_string(&mut errors)?;
        }
        Ok((self.process.wait()?, errors))
    }

    #[cfg(unix)]
    #[expect(clippy::disallowed_types, reason = "a test stops its own process")]
    pub(crate) fn freeze(&self) -> io::Result<()> {
        let process = self.process.id().to_string();
        let status = std::process::Command::new("kill")
            .args(["-STOP", &process])
            .status()?;
        if status.success() {
            Ok(())
        } else {
            Err(io::Error::other("the process was not stopped"))
        }
    }
}

/// Lists the files in the logs folder.
pub(crate) fn log_files(folders: &Folders) -> io::Result<Vec<PathBuf>> {
    let mut files = std::fs::read_dir(folders.logs())?
        .map(|entry| Ok(entry?.path()))
        .collect::<io::Result<Vec<_>>>()?;
    files.sort();
    Ok(files)
}
