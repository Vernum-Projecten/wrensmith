// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::sync::Arc;

use futures_lite::future::yield_now;
use gpui_kit::{ClipboardItem, Context, Window};
use wrensmith_process::{StartError, TerminalSize};

use super::{StartAgain, State, TerminalEvent, TerminalPanel, questions};
use crate::look;
use crate::running::{Happening, Session};
use crate::screen::Frame;

impl TerminalPanel {
    /// Starts the program in the background.
    pub(super) fn start(&mut self, size: TerminalSize, window: &Window, cx: &mut Context<Self>) {
        let palette = look::of_the_theme(cx);
        let start = Arc::clone(&self.run.start);
        let programs = Arc::clone(&self.run.programs);
        let session = match Session::start(programs, move || start(), size, palette.clone()) {
            Ok(session) => session,
            Err(error) => {
                self.state = State::CouldNotStart(Arc::new(StartError::NoTerminal(error)));
                cx.emit(TerminalEvent::CouldNotStart);
                return;
            }
        };
        self.palette = Some(palette);
        let frames = session.frames.clone();
        let happenings = session.happenings.clone();
        self.session = Some(session);
        self.hears = vec![
            cx.spawn_in(window, async move |this, cx| {
                while let Ok(frame) = frames.recv().await {
                    if this.update(cx, |this, cx| this.show(frame, cx)).is_err() {
                        return;
                    }
                    // The window of a test draws at once, so the next frame can be there already.
                    // Keys get their turn before it.
                    yield_now().await;
                }
            }),
            cx.spawn_in(window, async move |this, cx| {
                while let Ok(happening) = happenings.recv().await {
                    let heard = this.update_in(cx, |this, window, cx| {
                        this.hear(happening, window, cx);
                    });
                    if heard.is_err() {
                        return;
                    }
                }
            }),
        ];
    }

    /// Starts the program again after it ended.
    pub(super) fn start_again(
        &mut self,
        _: &StartAgain,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if matches!(self.state, State::Starting | State::Running) {
            return;
        }
        self.session = None;
        self.frame = None;
        self.finding = None;
        self.typing.is_deaf = false;
        self.reader.forget();
        self.state = State::Starting;
        window.focus(&self.focus, cx);
        cx.notify();
    }

    pub(super) fn show(&mut self, frame: Arc<Frame>, cx: &mut Context<Self>) {
        self.bar.follow(&frame, self.cells.as_ref());
        self.pointer.forget_the_link();
        self.reader.has_news(&frame, cx);
        self.frame = Some(frame);
        self.is_drawn = false;
        cx.notify();
    }

    pub(super) fn hear(
        &mut self,
        happening: Happening,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match happening {
            Happening::Started => {
                self.state = State::Running;
                cx.emit(TerminalEvent::Started);
            }
            Happening::CouldNotStart(error) => {
                self.state = State::CouldNotStart(Arc::new(error));
                cx.emit(TerminalEvent::CouldNotStart);
            }
            Happening::Ended(ended) => {
                self.state = State::Ended(ended);
                self.is_busy = false;
                self.typing.is_deaf = false;
                cx.emit(TerminalEvent::Ended(ended));
            }
            Happening::Busy => {
                self.is_busy = true;
                cx.emit(TerminalEvent::Busy);
            }
            Happening::Quiet => {
                self.is_busy = false;
                cx.emit(TerminalEvent::Quiet);
            }
            Happening::Bell => {
                // Nobody has to be called to the terminal that they are in.
                self.rang = !self.is_here(window);
                cx.emit(TerminalEvent::Bell);
            }
            Happening::Copied { text, is_marked } => {
                let item = ClipboardItem::new_string(text);
                if is_marked {
                    #[cfg(target_os = "linux")]
                    cx.write_to_primary(item);
                } else {
                    cx.write_to_clipboard(item);
                }
                return;
            }
            Happening::PasteWouldRun(text) => {
                self.reader.was_not_written();
                self.ask_to_paste(text, window, cx);
            }
            Happening::Deaf(is_deaf) => self.typing.is_deaf = is_deaf,
            Happening::PasteTooLong => {
                self.reader.was_not_written();
                questions::refuse_to_paste(window, cx);
            }
        }
        cx.notify();
    }
}
