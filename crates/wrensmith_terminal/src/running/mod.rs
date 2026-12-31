// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Runs a program and its screen on threads of their own, so that the interface never waits.
//!
//! - `activity`: whether the program is busy or quiet
//! - `owner`: the thread that has the screen, and nobody else touches it
//! - `pasting`: which program can tell pasted text from typed text
//! - `pipes`: the threads that read, write and wait for the end
//!
//! The interface sends a [`Command`] and gets frames and a [`Happening`]. A frame is only made
//! after the last one was drawn, so a program that never stops writing costs one frame for each
//! picture of the window, and a terminal that nobody sees costs none.

mod activity;
mod owner;
mod pasting;
mod pipes;

use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};

use gpui_kit::{Keystroke, Modifiers};
use wrensmith_process::{Ended, Programs, Start, StartError, TerminalSize};

use crate::input::Mouse;
use crate::look::Palette;
use crate::screen::{Frame, Motion, Place, Unit};

/// Is what a person or the window wants from the terminal.
pub(crate) enum Command {
    /// The last frame is on the screen, so the next one can come.
    Drawn,
    Key(Keystroke),
    Text(String),
    Paste {
        text: String,
        agreed: bool,
    },
    Mouse(Mouse),
    /// The wheel moved so many lines up and columns to the left, or the other way below zero.
    Wheel {
        lines: i32,
        columns: i32,
        at: Place,
        with: Modifiers,
    },
    Focus(bool),
    Resize(TerminalSize),
    Look(Palette),
    Scroll(i32),
    ScrollToTop,
    ScrollToBottom,
    /// Shows this many lines below the lowest place.
    ScrollTo(usize),
    Select {
        unit: Unit,
        at: Place,
        right: bool,
    },
    SelectTo {
        at: Place,
        right: bool,
    },
    SelectAll,
    /// Asks for the text that is selected. `is_marked` says that it only goes where the middle
    /// button of the mouse pastes, as on Linux.
    Copy {
        is_marked: bool,
    },
    /// Begins or ends selecting with the keyboard.
    Mark(bool),
    MarkTo {
        motion: Motion,
        extends: bool,
    },
    Search(String),
    SearchFurther {
        up: bool,
    },
    Forget,
}

/// Is something that the interface has to know.
pub(crate) enum Happening {
    Started,
    CouldNotStart(StartError),
    Ended(Ended),
    /// The program goes on writing.
    Busy,
    /// A busy program stopped writing.
    Quiet,
    Bell,
    Copied {
        text: String,
        is_marked: bool,
    },
    /// The person has to agree with this text first.
    PasteWouldRun(String),
    PasteTooLong,
    /// The program does not read, so typed text is lost. Or it is no longer lost.
    Deaf(bool),
}

/// Names what it is, without the text of a person, which can be a password.
impl fmt::Debug for Command {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Key(_) => "Key",
            Self::Text(_) => "Text",
            Self::Paste { .. } => "Paste",
            Self::Search(_) => "Search",
            _ => "Command",
        })
    }
}

/// Names what it is, without the text of a person or of the program.
impl fmt::Debug for Happening {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CouldNotStart(error) => f.debug_tuple("CouldNotStart").field(error).finish(),
            Self::Ended(ended) => f.debug_tuple("Ended").field(ended).finish(),
            Self::Copied { .. } => f.write_str("Copied"),
            Self::PasteWouldRun(_) => f.write_str("PasteWouldRun"),
            _ => f.write_str("Happening"),
        }
    }
}

/// Is what reaches the thread with the screen.
enum Message {
    Command(Command),
    /// So many bytes of this buffer came from the program.
    Output(Vec<u8>, usize),
    OutputEnded,
    Ended(Ended),
    Close,
}

/// Is a program in a terminal, seen from the interface. Dropping it closes the terminal.
pub(crate) struct Session {
    messages: Sender<Message>,
    /// The next frame can come. It does not wait behind the output that is on its way.
    was_drawn: Arc<AtomicBool>,
    pub(crate) frames: async_channel::Receiver<Arc<Frame>>,
    pub(crate) happenings: async_channel::Receiver<Happening>,
}

impl Session {
    /// Starts a program in the background.
    pub(crate) fn start(
        programs: Arc<Programs>,
        start: impl FnOnce() -> Start + Send + 'static,
        size: TerminalSize,
        palette: Palette,
    ) -> std::io::Result<Self> {
        let (messages, received) = mpsc::channel();
        // Only the newest frame is of any use.
        let (give_frame, frames) = async_channel::bounded(1);
        let (tell, happenings) = async_channel::unbounded();
        let to_itself = messages.clone();
        let was_drawn = Arc::new(AtomicBool::new(true));
        let theirs = Arc::clone(&was_drawn);
        std::thread::Builder::new()
            .name("terminal screen".into())
            .spawn(move || {
                let interface = owner::Interface {
                    frames: give_frame,
                    happenings: tell,
                };
                let pipes = pipes::open(&programs, start(), size, &to_itself);
                // The program does not keep the list of all programs alive.
                drop((programs, to_itself));
                owner::run(pipes, &received, interface, theirs, size, palette);
            })?;
        Ok(Self {
            messages,
            was_drawn,
            frames,
            happenings,
        })
    }

    /// Returns a session without a program, and what gives the commands that it got.
    #[cfg(test)]
    pub(crate) fn without_a_program() -> (Self, impl FnOnce() -> Vec<Command>) {
        let (messages, received) = mpsc::channel();
        let session = Self {
            messages,
            was_drawn: Arc::default(),
            frames: async_channel::bounded(1).1,
            happenings: async_channel::bounded(1).1,
        };
        let commands = move || {
            let commands = received.try_iter().filter_map(|message| match message {
                Message::Command(command) => Some(command),
                _ => None,
            });
            commands.collect()
        };
        (session, commands)
    }

    pub(crate) fn send(&self, command: Command) {
        if matches!(command, Command::Drawn) {
            self.was_drawn.store(true, Ordering::Relaxed);
        }
        // NOTE: the thread is only gone when it failed to start the program.
        drop(self.messages.send(Message::Command(command)));
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        drop(self.messages.send(Message::Close));
    }
}

impl fmt::Debug for Session {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Session").finish_non_exhaustive()
    }
}
