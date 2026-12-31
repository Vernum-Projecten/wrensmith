// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fs::File;
use std::io;
#[expect(clippy::disallowed_types, reason = "see `run_after_this`")]
use std::os::windows::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{ChildStdin, Stdio};
use std::sync::{Mutex, PoisonError};

/// Holds the pipes and files that end with this program. Nothing takes one out.
static UNTIL_THE_END: Mutex<Vec<(ChildStdin, File)>> = Mutex::new(Vec::new());

/// Runs a batch file as soon as this program has ended, without a window of its own.
///
/// This is the one program that outlives the app, and it is there for the installer of an update. The file
/// is one that the app wrote itself, in a folder that only its user can change. It starts in the folder of
/// Windows, so that no project is around it.
///
/// `held` stays open until this program ends. Whoever opened it said what others may do with that file.
///
/// # Errors
///
/// Returns the error of the system when nothing could be started.
#[expect(
    clippy::disallowed_types,
    reason = "every other program ends with the app, and this one starts then"
)]
pub fn run_after_this(file: &Path, held: File) -> io::Result<()> {
    // https://learn.microsoft.com/en-us/windows/win32/procthread/process-creation-flags
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    // `set /p` waits for a line of input. The input is a pipe of this program and brings none, and Windows
    // closes it when this program ends. The path comes from a variable, so that no letter in it is read as a
    // part of the command.
    const COMMAND: &str = r#"/d /v:off /s /c "set /p ended= & "%WRENSMITH_AFTER%"""#;

    let windows = std::env::var_os("SystemRoot").map(PathBuf::from);
    let windows = windows.ok_or_else(|| io::Error::other("nobody knows the folder of Windows"))?;
    let mut waiting = std::process::Command::new(windows.join(r"System32\cmd.exe"))
        .raw_arg(COMMAND)
        .env("WRENSMITH_AFTER", file)
        .current_dir(windows)
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let mut all = UNTIL_THE_END.lock().unwrap_or_else(PoisonError::into_inner);
    all.extend(waiting.stdin.take().map(|pipe| (pipe, held)));
    Ok(())
}
