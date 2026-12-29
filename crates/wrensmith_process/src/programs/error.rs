// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::io;
use std::path::PathBuf;

use crate::find::FindError;

/// Says why a program did not start.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum StartError {
    /// There is no such program.
    #[error(transparent)]
    Find(#[from] FindError),
    /// The folder to run in does not exist.
    #[error("the folder {} does not exist", .0.display())]
    NoFolder(PathBuf),
    /// An argument or a variable holds a sign that cannot be passed on.
    #[error("an argument or a variable holds a sign that no program can get")]
    Argument,
    /// A batch file of Windows cannot get this path or argument in a safe way.
    #[error("the batch file {} cannot get these arguments in a safe way", .0.display())]
    Batch(PathBuf),
    /// The system refused to start it.
    #[error("{} did not start", program.display())]
    DidNotStart {
        /// The program.
        program: PathBuf,
        /// What the system said.
        #[source]
        error: io::Error,
    },
    /// The app is closing, so nothing starts any more.
    #[error("the app is closing")]
    Closing,
    /// The system has no thread left.
    #[error("the system cannot do more work in the background")]
    System(#[source] io::Error),
}

/// Says why a program cannot run in the terminal.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum TerminalError {
    /// It could not be started without a terminal either.
    #[error(transparent)]
    Start(#[from] StartError),
    /// The terminal only takes text, and a path or an argument is something else.
    #[error("a path or an argument is not valid text, so the terminal cannot pass it on")]
    NotText,
    /// The program that the terminal started could not be followed.
    #[error("the program in the terminal could not be followed")]
    Follow(#[source] io::Error),
}
