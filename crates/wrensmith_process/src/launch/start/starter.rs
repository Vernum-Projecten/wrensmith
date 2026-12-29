// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::ffi::OsString;
use std::fs::File;
use std::io::{self, Write as _};
use std::os::fd::RawFd;
use std::path::PathBuf;

/// The argument that makes the app start a program in its own place.
pub(crate) const ARGUMENT: &str = "--wrensmith-becomes-program";
/// The number of the file where the new process says why it did not become the program.
pub(super) const REPORT: RawFd = 3;

/// Goes to a folder and becomes a program there. Both stand in `arguments`.
///
/// It only comes back when that failed, and then the app knows why.
pub(crate) fn become_program(arguments: impl Iterator<Item = OsString>) {
    let Ok(mut report) = report() else {
        // Nobody asked for this from inside the app.
        return;
    };
    let error = become_program_or_say_why(arguments);
    let number = error
        .raw_os_error()
        .unwrap_or(rustix::io::Errno::INVAL.raw_os_error());
    // NOTE: an app that is gone does not need to know it.
    drop(report.write_all(&number.to_ne_bytes()));
}

/// Opens the report again, because the program may not get it and the standard library closes
/// its own files for that.
fn report() -> io::Result<File> {
    let report = File::options()
        .write(true)
        .open(format!("/dev/fd/{REPORT}"))?;
    nix::unistd::close(REPORT)?;
    Ok(report)
}

#[expect(
    clippy::disallowed_types,
    reason = "this is the one place that starts programs"
)]
fn become_program_or_say_why(mut arguments: impl Iterator<Item = OsString>) -> io::Error {
    use std::os::unix::process::CommandExt as _;
    let (Some(folder), Some(program)) = (arguments.next(), arguments.next()) else {
        return io::ErrorKind::InvalidInput.into();
    };
    if let Err(error) = std::env::set_current_dir(PathBuf::from(folder)) {
        return error;
    }
    std::process::Command::new(program).args(arguments).exec()
}
