// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The terminal as a panel of the main window.
//!
//! - `commands`: what a person can do with it, and the keys
//! - `cursor`: blinking, and telling a program about the focus
//! - `finding`: the bar that searches
//! - `news`: what a screen reader says while a program writes
//! - `pointer`: the mouse
//! - `questions`: what a person has to agree with, before text is pasted or an address opens
//! - `reading`: the text of the screen for a screen reader
//! - `running`: starts the program and hears from it
//! - `scrolling`: the bar at the right
//! - `state`: what the terminal does now, in words
//! - `typing`: the keyboard and input methods

mod commands;
mod cursor;
mod finding;
mod news;
mod pointer;
mod questions;
mod reading;
mod running;
mod scrolling;
mod state;
mod typing;

use std::sync::Arc;

use gpui_kit::TestSupportExt as _;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::scroll::Scrollbar;
use gpui_kit::prelude::*;
use gpui_kit::{
    App, Context, CursorStyle, EventEmitter, FocusHandle, Focusable, MouseButton, Pixels, Role,
    SharedString, Subscription, Task, Window, div,
};
use wrensmith_process::{Ended, Programs, Start};

use crate::look::{self, Palette};
use crate::paint::{Cells, Grid};
use crate::running::{Command, Session};
use crate::screen::{Frame, Place};
use crate::words::Words;

pub(crate) use commands::bind;
pub use commands::{
    Find, FindNext, FindPrevious, ForgetLinesAbove, OpenLink, SelectWithKeyboard, StartAgain,
};
pub use state::State;
pub(crate) use typing::TypedText;

/// Names what runs in a terminal, and how to start it.
#[derive(Clone)]
pub struct Run {
    programs: Arc<Programs>,
    name: SharedString,
    start: Arc<dyn Fn() -> Start + Send + Sync>,
}

impl Run {
    /// Describes a program for a terminal.
    ///
    /// `name` is what the person reads, such as `Terminal`. `start` is asked in the background each
    /// time that the program starts. Input and output of the [`Start`] do not count.
    pub fn new(
        programs: Arc<Programs>,
        name: impl Into<SharedString>,
        start: impl Fn() -> Start + Send + Sync + 'static,
    ) -> Self {
        Self {
            programs,
            name: name.into(),
            start: Arc::new(start),
        }
    }
}

impl std::fmt::Debug for Run {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Run")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

/// Is something that happened in a terminal. None of it holds text of the program.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum TerminalEvent {
    /// The program runs.
    Started,
    /// The program did not start. [`TerminalPanel::state`] has the reason.
    CouldNotStart,
    /// The program ended.
    Ended(Ended),
    /// The program goes on writing, so it works on something.
    Busy,
    /// A busy program wrote nothing for a second. It is done or waits.
    Quiet,
    /// The program asked for attention. Tools do that when they wait for an answer.
    Bell,
}

/// Is a terminal with one program in it. Dropping it closes the terminal and ends the program.
///
/// The program starts when the panel is drawn for the first time, because it has to know how large
/// its screen is.
#[derive(Debug)]
pub struct TerminalPanel {
    run: Run,
    state: State,
    session: Option<Session>,
    frame: Option<Arc<Frame>>,
    /// The thread with the screen may make the next frame.
    is_drawn: bool,
    cells: Option<Cells>,
    palette: Option<Palette>,
    focus: FocusHandle,
    typing: typing::Typing,
    pointer: pointer::Pointer,
    blink: cursor::Blink,
    finding: Option<finding::Finding>,
    reader: news::Reader,
    bar: scrolling::Bar,
    is_busy: bool,
    rang: bool,
    hears: Vec<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<TerminalEvent> for TerminalPanel {}

impl Focusable for TerminalPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl TerminalPanel {
    /// Makes a panel for a program.
    pub fn new(run: Run, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle().tab_stop(true);
        let subscriptions = vec![
            Self::hear_keys(window, cx),
            cx.on_focus(&focus, window, Self::focus_changed),
            cx.on_blur(&focus, window, Self::focus_changed),
            cx.observe_window_activation(window, Self::focus_changed),
        ];
        Self {
            run,
            state: State::Starting,
            session: None,
            frame: None,
            is_drawn: false,
            cells: None,
            palette: None,
            focus,
            typing: typing::Typing::default(),
            pointer: pointer::Pointer::default(),
            blink: cursor::Blink::default(),
            finding: None,
            reader: news::Reader::default(),
            bar: scrolling::Bar::default(),
            is_busy: false,
            rang: false,
            hears: Vec::new(),
            _subscriptions: subscriptions,
        }
    }

    /// Returns the name of what runs here.
    #[must_use]
    pub fn name(&self) -> &SharedString {
        &self.run.name
    }

    /// Returns what the program does now.
    #[must_use]
    pub fn state(&self) -> &State {
        &self.state
    }

    /// Says whether the program is writing something longer than a prompt.
    #[must_use]
    pub fn is_busy(&self) -> bool {
        self.is_busy
    }

    /// Says whether the program asked for attention since the person was here last.
    #[must_use]
    pub fn wants_attention(&self) -> bool {
        self.rang
    }

    pub(crate) fn frame(&self) -> Option<Arc<Frame>> {
        self.frame.clone()
    }

    pub(crate) fn composing(&self) -> Option<SharedString> {
        self.typing.composing.clone()
    }

    pub(crate) fn marked_link(&self) -> &[Place] {
        self.pointer.marked_link()
    }

    pub(crate) fn is_cursor_away(&self) -> bool {
        self.blink.is_away()
    }

    /// Hears how many cells fit, and starts the program the first time.
    pub(crate) fn has_room(&mut self, cells: &Cells, window: &Window, cx: &mut Context<Self>) {
        let before = self.cells.replace(cells.clone());
        if self.session.is_none() && matches!(self.state, State::Starting) {
            self.start(cells.terminal(), window, cx);
        } else if before.is_none_or(|before| before.terminal() != cells.terminal()) {
            self.send(Command::Resize(cells.terminal()));
        }
    }

    /// Hears that the frame is on the window.
    pub(crate) fn was_drawn(&mut self) {
        if self.frame.is_some() && !self.is_drawn {
            self.is_drawn = true;
            self.send(Command::Drawn);
        }
    }

    pub(crate) fn send(&self, command: Command) {
        if let Some(session) = &self.session {
            session.send(command);
        }
    }

    /// Tells the screen when the theme of the app has other colors.
    fn follow_the_theme(&mut self, cx: &App) {
        let palette = look::of_the_theme(cx);
        if self.palette.as_ref() != Some(&palette) {
            self.send(Command::Look(palette.clone()));
            self.palette = Some(palette);
        }
    }
}

impl Render for TerminalPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.follow_the_theme(cx);
        if let Some(below) = self.bar.take_wanted() {
            self.send(Command::ScrollTo(below));
        }
        let ground = self
            .frame
            .as_ref()
            .map_or(cx.theme().background, |frame| look::shown(frame.ground));
        let is_focused = self.focus.is_focused(window);
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(ground)
            .key_context(commands::CONTEXT)
            .map(|this| Self::with_commands(this, cx))
            .children(self.find_bar(window, cx))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .border_1()
                    // A ring shows where the keyboard is, as around a field.
                    .border_color(if is_focused && window.last_input_was_keyboard() {
                        cx.theme().ring
                    } else {
                        ground
                    })
                    .child(self.screen(window, cx))
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .child(Scrollbar::vertical(&self.bar).id("terminal-scrollbar")),
                    ),
            )
            .children(self.note(cx))
            .child({
                let listener = match (window.is_a11y_active(), self.is_here(window)) {
                    (false, _) => news::Hears::Nobody,
                    (true, true) => news::Hears::Here,
                    (true, false) => news::Hears::Elsewhere,
                };
                let frame = self.frame.as_deref();
                self.reader.region(frame, listener)
            })
    }
}

impl TerminalPanel {
    /// Returns the part with the text of the program.
    fn screen(&mut self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let runs = window
            .is_a11y_active()
            .then(|| {
                let (frame, without, goes_on) = self.reader.step(self.frame.as_ref()?);
                if goes_on {
                    window.request_animation_frame();
                }
                reading::Runs::new(&frame, &without, self.cells.as_ref()?)
            })
            .flatten();
        let style = if !self.pointer.marked_link().is_empty() {
            CursorStyle::PointingHand
        } else if self
            .frame
            .as_ref()
            .is_some_and(|frame| frame.modes.wants_mouse())
        {
            CursorStyle::Arrow
        } else {
            CursorStyle::IBeam
        };
        div()
            .id("terminal")
            .role(Role::Terminal)
            .aria_label(self.run.name.clone())
            .aria_description(Words::new("terminal.reader.help"))
            .test_support()
            .track_focus(&self.focus)
            .size_full()
            .pl_1()
            .cursor(style)
            .when_some(runs, |this, runs| {
                this.a11y_synthetic_children(move |builder| runs.push(builder))
            })
            .on_key_down(cx.listener(Self::key_down))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::pressed))
            .on_mouse_down(MouseButton::Middle, cx.listener(Self::pressed))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::pressed))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::released))
            .on_mouse_up(MouseButton::Middle, cx.listener(Self::released))
            .on_mouse_up(MouseButton::Right, cx.listener(Self::released))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::released))
            .on_mouse_move(cx.listener(Self::moved))
            .on_modifiers_changed(cx.listener(Self::modifiers_changed))
            .on_scroll(cx.listener(Self::turned))
            .child(Grid::new(cx.entity(), self.focus.clone()))
    }
}

/// Returns a size of the designs at the size of the interface, for parts that take pixels only.
fn scaled(pixels: f32, cx: &App) -> Pixels {
    /// The root size of the app at 100 percent, in the designs.
    const ROOT: f32 = 13. / 0.875;
    cx.theme().font_size * (pixels / ROOT)
}
