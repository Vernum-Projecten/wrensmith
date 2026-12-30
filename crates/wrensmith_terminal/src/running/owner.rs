// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, TryRecvError};
use std::time::{Duration, Instant};

use async_channel::Sender;
use gpui_kit::{Keystroke, Modifiers};
use wrensmith_process::{Ended, StartError, TerminalSize};

use super::activity::Activity;
use super::pasting::Pasting;
use super::pipes::{self, Pipes};
use super::{Command, Happening, Message};
use crate::input::{self, Button, Mouse, Movement, Pasted};
use crate::look::Palette;
use crate::screen::{Frame, Place, Screen};

/// How long a change waits for the next one while more comes, so that a frame shows less often half of
/// it. It is well below the 8 ms of a screen with 120 pictures in a second, so that none is missed.
const TOGETHER: Duration = Duration::from_millis(3);
/// How long the last output may take after a program ended, when something else holds its terminal.
const LAST_WORDS: Duration = Duration::from_millis(500);
/// How long a program may save its work after its terminal was closed.
const GOODBYE: Duration = Duration::from_secs(2);

/// Is where the interface hears from this thread.
pub(super) struct Interface {
    pub(super) frames: Sender<Arc<Frame>>,
    pub(super) happenings: Sender<Happening>,
}

impl Interface {
    fn tell(&self, happening: Happening) {
        // NOTE: an interface that is gone does not need to know it.
        drop(self.happenings.try_send(happening));
    }
}

/// Serves one terminal until it is closed.
pub(super) fn run(
    pipes: Result<Pipes, StartError>,
    messages: &Receiver<Message>,
    interface: Interface,
    was_drawn: Arc<AtomicBool>,
    size: TerminalSize,
    palette: Palette,
) {
    let pipes = match pipes {
        Ok(pipes) => pipes,
        Err(error) => return interface.tell(Happening::CouldNotStart(error)),
    };
    interface.tell(Happening::Started);
    let mut owner = Owner {
        screen: Screen::new(size, palette),
        pipes,
        interface,
        size,
        wanted_size: None,
        activity: Activity::default(),
        pasting: Pasting::default(),
        is_deaf: false,
        changed: Some(Instant::now()),
        was_drawn,
        ended: None,
        output_ended: false,
        is_over: false,
    };
    owner.serve(messages);
    pipes::end(&owner.pipes.terminal, GOODBYE);
}

struct Owner {
    screen: Screen,
    pipes: Pipes,
    interface: Interface,
    size: TerminalSize,
    /// The last size of many while a person drags the edge of a window.
    wanted_size: Option<TerminalSize>,
    activity: Activity,
    pasting: Pasting,
    /// The program did not read for so long that typed text is lost.
    is_deaf: bool,
    /// When the first change came that no frame has yet.
    changed: Option<Instant>,
    /// The interface is ready for a new frame.
    was_drawn: Arc<AtomicBool>,
    ended: Option<(Ended, Instant)>,
    output_ended: bool,
    /// The interface knows that the program ended.
    is_over: bool,
}

impl Owner {
    fn serve(&mut self, messages: &Receiver<Message>) {
        loop {
            let message = match messages.try_recv() {
                Ok(message) => Some(message),
                Err(TryRecvError::Disconnected) => return,
                Err(TryRecvError::Empty) => {
                    self.resize();
                    self.publish();
                    match self.sleep(messages) {
                        Ok(message) => Some(message),
                        Err(RecvTimeoutError::Timeout) => None,
                        Err(RecvTimeoutError::Disconnected) => return,
                    }
                }
            };
            match message {
                Some(Message::Close) => return,
                Some(message) => self.take(message),
                None => {}
            }
            self.look_at_the_clock();
        }
    }

    /// Waits for the next message, or until there is something to do without one.
    fn sleep(&self, messages: &Receiver<Message>) -> Result<Message, RecvTimeoutError> {
        let last_words = self
            .ended
            .filter(|_| !self.is_over)
            .and_then(|(_, at)| at.checked_add(LAST_WORDS));
        let next = [
            self.screen.waits_until(),
            self.activity.looks_at(),
            last_words,
        ];
        match next.into_iter().flatten().min() {
            Some(at) => messages.recv_timeout(at.saturating_duration_since(Instant::now())),
            // Nothing at all happens at rest, so this costs no time of the processor.
            None => messages
                .recv()
                .map_err(|_closed| RecvTimeoutError::Disconnected),
        }
    }

    fn look_at_the_clock(&mut self) {
        let now = Instant::now();
        if self.screen.waits_until().is_some_and(|until| until <= now) {
            self.screen.wait_no_longer();
            self.look_for_pasting();
            self.has_changed();
        }
        if self.activity.looks(now) {
            self.interface.tell(Happening::Quiet);
        }
        if let Some((ended, at)) = self.ended
            && !self.is_over
            && (self.output_ended || now.saturating_duration_since(at) >= LAST_WORDS)
        {
            self.is_over = true;
            self.publish();
            self.interface.tell(Happening::Ended(ended));
            self.pipes.end_the_rest(GOODBYE);
        }
        // A program that never pauses still gets its frames.
        if self
            .changed
            .is_some_and(|changed| now.saturating_duration_since(changed) >= TOGETHER)
        {
            self.publish();
        }
    }

    fn has_changed(&mut self) {
        self.changed.get_or_insert_with(Instant::now);
    }

    fn publish(&mut self) {
        if self.changed.is_none() || !self.was_drawn.swap(false, Ordering::Relaxed) {
            return;
        }
        let frame = Arc::new(self.screen.frame());
        self.changed = None;
        // NOTE: an interface that is gone does not need a frame.
        drop(self.interface.frames.force_send(frame));
    }

    fn take(&mut self, message: Message) {
        match message {
            Message::Output(part, read) => {
                self.resize();
                self.pasting.sees(self.pipes.terminal.foreground());
                self.screen.feed(part.get(..read).unwrap_or_default());
                self.look_for_pasting();
                self.pipes.give_back(part);
                self.pipes.type_in(self.screen.take_replies());
                if self.screen.take_bell() {
                    self.interface.tell(Happening::Bell);
                }
                if self.activity.wrote(Instant::now()) {
                    self.interface.tell(Happening::Busy);
                }
                // Until then the screen stays as it is.
                if self.screen.waits_until().is_none() {
                    self.has_changed();
                }
            }
            Message::OutputEnded => self.output_ended = true,
            Message::Ended(ended) => self.ended = Some((ended, Instant::now())),
            Message::Command(command) => self.obey(command),
            Message::Close => {}
        }
    }

    fn resize(&mut self) {
        let Some(size) = self.wanted_size.take().filter(|size| *size != self.size) else {
            return;
        };
        self.size = size;
        self.screen.resize(size);
        self.has_changed();
        if self.ended.is_none()
            && let Err(error) = self.pipes.terminal.resize(size)
        {
            tracing::warn!(%error, "a program does not know the size of its terminal");
        }
    }

    fn obey(&mut self, command: Command) {
        match command {
            // It only wakes this thread.
            Command::Drawn => return,
            Command::Resize(size) => {
                self.wanted_size = Some(size);
                return;
            }
            Command::Key(key) => self.key(&key),
            Command::Text(text) => self.type_in(text.into_bytes()),
            Command::Paste { text, agreed } => self.paste(&text, agreed),
            Command::Mouse(mouse) => self.mouse(mouse),
            Command::Wheel {
                lines,
                columns,
                at,
                with,
            } => self.wheel(lines, columns, at, with),
            Command::Focus(has_focus) => {
                if self.screen.modes().wants_focus() {
                    let report: &[u8] = if has_focus { b"\x1b[I" } else { b"\x1b[O" };
                    self.send(report.to_vec());
                }
            }
            Command::Copy { is_marked } => {
                if let Some(text) = self.screen.selected() {
                    self.interface.tell(Happening::Copied { text, is_marked });
                }
            }
            other => self.change_the_screen(other),
        }
        self.has_changed();
    }

    /// Does what only changes how the person sees the screen.
    fn change_the_screen(&mut self, command: Command) {
        let screen = &mut self.screen;
        match command {
            Command::Look(palette) => screen.set_palette(palette),
            Command::Scroll(lines) => screen.scroll(lines),
            Command::ScrollToTop => screen.scroll_to_the_top(),
            Command::ScrollToBottom => screen.scroll_to_the_bottom(),
            Command::ScrollTo(below) => screen.scroll_to(below),
            Command::Select { unit, at, right } => screen.select(unit, at, right),
            Command::SelectTo { at, right } => screen.select_to(at, right),
            Command::SelectAll => screen.select_all(),
            Command::Mark(on) => screen.mark(on),
            Command::MarkTo { motion, extends } => screen.mark_to(motion, extends),
            Command::Search(text) => screen.search(&text),
            Command::SearchFurther { up } => screen.search_further(up),
            Command::Forget => screen.forget_the_lines_above(),
            _ => {}
        }
    }

    fn key(&mut self, key: &Keystroke) {
        if let Some(bytes) = input::bytes_of(key, self.screen.modes()) {
            self.type_in(bytes);
        }
    }

    fn look_for_pasting(&mut self) {
        if self.screen.takes_pasting() {
            self.pasting.is_asked_for();
        }
    }

    fn paste(&mut self, text: &str, agreed: bool) {
        self.pasting.sees(self.pipes.terminal.foreground());
        let agreed = agreed || self.pasting.is_known() && self.screen.modes().knows_pasting();
        match input::prepare(text, self.screen.modes(), agreed) {
            Pasted::Ready(bytes) => self.type_in(bytes),
            Pasted::WouldRun(text) => self.interface.tell(Happening::PasteWouldRun(text)),
            Pasted::TooLong => self.interface.tell(Happening::PasteTooLong),
        }
    }

    /// Sends what a person typed, and shows the place where it goes.
    fn type_in(&mut self, bytes: Vec<u8>) {
        if self.ended.is_some() {
            return;
        }
        self.activity.typed(Instant::now());
        self.screen.select_nothing();
        self.screen.scroll_to_the_bottom();
        self.pasting.sees(self.pipes.terminal.foreground());
        self.pasting.tells(&bytes);
        let is_deaf = !self.pipes.type_in(bytes);
        if is_deaf != self.is_deaf {
            self.is_deaf = is_deaf;
            self.interface.tell(Happening::Deaf(is_deaf));
        }
    }

    fn send(&self, bytes: Vec<u8>) {
        if self.ended.is_none() {
            self.pipes.type_in(bytes);
        }
    }

    fn mouse(&mut self, mouse: Mouse) {
        if let Some(report) = input::report(mouse, self.screen.modes()) {
            self.activity.typed(Instant::now());
            self.send(report);
        }
    }

    fn wheel(&mut self, lines: i32, columns: i32, at: Place, with: Modifiers) {
        let modes = self.screen.modes();
        let times = |count: i32| {
            usize::try_from(count.unsigned_abs())
                .unwrap_or_default()
                .min(MOST_LINES)
        };
        if modes.wants_mouse() && !with.shift {
            let down = if lines > 0 {
                Button::WheelUp
            } else {
                Button::WheelDown
            };
            let across = if columns > 0 {
                Button::WheelLeft
            } else {
                Button::WheelRight
            };
            for (button, count) in [(down, times(lines)), (across, times(columns))] {
                for _ in 0..count {
                    self.mouse(Mouse {
                        button,
                        movement: Movement::Pressed,
                        place: at,
                        modifiers: with,
                    });
                }
            }
        } else if modes.scrolls_with_arrows() && !with.shift {
            let key = Keystroke {
                key: if lines > 0 { "up" } else { "down" }.into(),
                ..Keystroke::default()
            };
            let arrow = input::bytes_of(&key, modes).unwrap_or_default();
            self.send(arrow.repeat(times(lines)));
        } else {
            self.screen.scroll(lines);
        }
    }
}

/// How many lines one turn of the wheel can move a program.
const MOST_LINES: usize = 100;
