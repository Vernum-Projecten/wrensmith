// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::io;
use std::path::PathBuf;

use crate::find::FindError;
use crate::request::NotForGit;

/// Says why a program did not start.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum StartError {
    /// There is no such program.
    #[error(transparent)]
    Find(#[from] FindError),
    /// The user has to answer about Git in this project first.
    #[error(transparent)]
    Git(#[from] NotForGit),
    /// The folder to run in does not exist.
    #[error("the folder {} does not exist", .0.display())]
    NoFolder(PathBuf),
    /// An argument or a variable holds a sign that cannot be passed on.
    #[error("an argument or a variable holds a sign that no program can get")]
    Argument,
    /// A batch file of Windows cannot get this path or argument in a safe way.
    #[error("the batch file {} cannot get these arguments in a safe way", .0.display())]
    Batch(PathBuf),
    /// Something around the start failed, such as the file of the app or a pipe. That says nothing about the program.
    #[error("the app could not start {}", program.display())]
    CouldNotStart {
        /// The program.
        program: PathBuf,
        /// What went wrong.
        #[source]
        error: io::Error,
    },
    /// The system refused to start this program itself, so it is there and does not work.
    #[error("{} did not start", program.display())]
    DidNotStart {
        /// The program.
        program: PathBuf,
        /// What the system said.
        #[source]
        error: io::Error,
    },
    /// The computer could not start it at this moment, and nothing runs. It is there, so never tell the person to
    /// install it.
    ///
    /// The start took too long, the computer has no memory, process or open file left, or another program holds the
    /// file. Offer to try it again.
    #[error("{} could not start now, so try again in a moment", .0.display())]
    NoAnswer(PathBuf),
    /// The person did not want to wait for it any more.
    #[error("the start was stopped")]
    Stopped,
    /// The file of the app was moved, deleted or replaced while the app runs, on macOS and Linux.
    ///
    /// Nothing can start any more. Tell the user to start the app again.
    #[error("the app was moved or replaced while it runs, so it has to be started again")]
    AppMoved,
    /// The `main` function of the app does not begin with
    /// [`stand_when_asked`](crate::guard::stand_when_asked).
    #[error("the app was started to help another one, and did not ask for that")]
    NotAsked,
    /// The terminal of Windows only takes text, and a path or an argument is something else.
    #[error("a path or an argument is not valid text, so the terminal cannot pass it on")]
    NotText,
    /// The system gave no terminal, or the program in it could not be followed.
    #[error("the system gave no terminal")]
    NoTerminal(#[source] io::Error),
    /// The app is closing, so nothing starts any more.
    #[error("the app is closing")]
    Closing,
    /// The system has no thread left.
    #[error("the system cannot do more work in the background")]
    System(#[source] io::Error),
}
