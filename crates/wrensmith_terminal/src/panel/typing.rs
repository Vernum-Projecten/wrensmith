// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::ops::Range;

use gpui_kit::{
    App, Bounds, Context, InputHandler, InputPreference, KeyDownEvent, Keystroke, Pixels, Point,
    SharedString, Subscription, UTF16Selection, WeakEntity, Window,
};

use super::{State, TerminalPanel};
use crate::input::{Belongs, belongs};
use crate::paint::Cells;
use crate::preferences::Preferences;
use crate::running::Command;
use crate::screen::Motion;

/// Holds what the keyboard did, and did not finish.
#[derive(Debug, Default)]
pub(super) struct Typing {
    /// What an input method shows, and has not written yet.
    pub(super) composing: Option<SharedString>,
    /// The program does not read, and typed text is lost.
    pub(super) is_deaf: bool,
}

impl TerminalPanel {
    /// Gets the keys before the commands of the app, because a program needs almost all of them.
    pub(super) fn hear_keys(window: &Window, cx: &mut Context<Self>) -> Subscription {
        let this = cx.weak_entity();
        let here = window.window_handle();
        cx.intercept_keystrokes(move |event, window, cx| {
            if window.window_handle() != here {
                return;
            }
            let writes = event.input_preference == InputPreference::CharacterInput;
            let is_taken = this.update(cx, |this, cx| {
                this.focus.is_focused(window) && this.take_key(&event.keystroke, writes, cx)
            });
            if is_taken.unwrap_or_default() {
                cx.stop_propagation();
            }
        })
    }

    /// Takes a key when it is not for the app, and says whether it did.
    pub(super) fn take_key(
        &mut self,
        key: &Keystroke,
        writes: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.frame.as_ref().is_some_and(|frame| frame.is_marking) {
            return self.mark_with(key);
        }
        if !matches!(self.state, State::Running | State::Starting) {
            return false;
        }
        let option_types = Preferences::of(cx).option_types();
        match belongs(key, option_types) {
            Belongs::Program if !writes => {
                self.press(key, cx);
                true
            }
            _ => false,
        }
    }

    fn press(&mut self, key: &Keystroke, cx: &mut Context<Self>) {
        self.reader.pressed(key);
        self.send(Command::Key(key.clone()));
        self.blink_again(cx);
    }

    /// Gets a key for which the app had no command. The program may still know it.
    pub(super) fn key_down(
        &mut self,
        event: &KeyDownEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = &event.keystroke;
        let is_text = event.prefer_character_input
            || belongs(key, Preferences::of(cx).option_types()) == Belongs::Text;
        // Command and the Windows key are never for a program in a terminal.
        if !is_text && !key.modifiers.platform && !key.is_modifier_key() {
            self.press(key, cx);
            cx.stop_propagation();
        }
    }

    /// Selects with the keyboard. Every key is taken, so that none of them reaches the program.
    fn mark_with(&self, key: &Keystroke) -> bool {
        if key.modifiers.platform || key.is_modifier_key() {
            return false;
        }
        let by_word = key.modifiers.control || key.modifiers.alt;
        let motion = match key.key.as_str() {
            "up" => Motion::Up,
            "down" => Motion::Down,
            "left" if by_word => Motion::WordLeft,
            "right" if by_word => Motion::WordRight,
            "left" => Motion::Left,
            "right" => Motion::Right,
            "pageup" => Motion::PageUp,
            "pagedown" => Motion::PageDown,
            "home" if by_word => Motion::Top,
            "end" if by_word => Motion::Bottom,
            "home" => Motion::LineStart,
            "end" => Motion::LineEnd,
            "enter" => {
                self.send(Command::Copy { is_marked: false });
                self.send(Command::Mark(false));
                return true;
            }
            "escape" => {
                self.send(Command::Mark(false));
                return true;
            }
            // The keys that lead out of the terminal and the commands go on working.
            _ => return belongs(key, true) != Belongs::App,
        };
        self.send(Command::MarkTo {
            motion,
            extends: key.modifiers.shift,
        });
        true
    }

    fn write(&mut self, text: &str, cx: &mut Context<Self>) {
        self.typing.composing = None;
        let text: String = text.chars().filter(|sign| !sign.is_control()).collect();
        let is_marking = self.frame.as_ref().is_some_and(|frame| frame.is_marking);
        if !text.is_empty() && !is_marking {
            self.reader.wrote(&text, cx);
            self.send(Command::Text(text));
            self.blink_again(cx);
        }
        cx.notify();
    }

    fn compose(&mut self, text: &str, cx: &mut Context<Self>) {
        self.typing.composing = (!text.is_empty()).then(|| text.to_owned().into());
        cx.notify();
    }
}

/// Gives the text of the keyboard and of input methods to the terminal.
///
/// The system asks it as if it were a field that is always empty, because the text on the screen
/// belongs to the program. So a system that corrects words cannot change what was typed.
pub(crate) struct TypedText {
    /// The window keeps this for longer than the panel may live.
    panel: WeakEntity<TerminalPanel>,
    cells: Cells,
}

impl TypedText {
    pub(crate) fn new(panel: WeakEntity<TerminalPanel>, cells: Cells) -> Self {
        Self { panel, cells }
    }
}

impl InputHandler for TypedText {
    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut App,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: 0..0,
            reversed: false,
        })
    }

    fn marked_text_range(&mut self, _: &mut Window, cx: &mut App) -> Option<Range<usize>> {
        let text = self.panel.upgrade()?.read(cx).composing()?;
        Some(0..text.encode_utf16().count())
    }

    fn text_for_range(
        &mut self,
        _: Range<usize>,
        _: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut App,
    ) -> Option<String> {
        None
    }

    fn replace_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut App,
    ) {
        // NOTE: a terminal that was closed takes no text.
        drop(self.panel.update(cx, |panel, cx| panel.write(text, cx)));
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        _: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut App,
    ) {
        drop(self.panel.update(cx, |panel, cx| panel.compose(text, cx)));
    }

    /// Ends the composing and keeps its text, for example at a click. In a terminal, text is only
    /// kept when the program has it.
    fn unmark_text(&mut self, _: &mut Window, cx: &mut App) {
        drop(self.panel.update(cx, |panel, cx| {
            if let Some(text) = panel.composing() {
                panel.write(&text, cx);
            }
        }));
    }

    fn bounds_for_range(
        &mut self,
        _: Range<usize>,
        _: &mut Window,
        cx: &mut App,
    ) -> Option<Bounds<Pixels>> {
        let cursor = self.panel.upgrade()?.read(cx).frame()?.cursor?;
        Some(self.cells.bounds(cursor.place, 1))
    }

    fn character_index_for_point(
        &mut self,
        _: Point<Pixels>,
        _: &mut Window,
        _: &mut App,
    ) -> Option<usize> {
        None
    }

    fn accepts_text_input(&mut self, _: &mut Window, cx: &mut App) -> bool {
        self.panel
            .upgrade()
            .is_some_and(|panel| matches!(panel.read(cx).state(), State::Running | State::Starting))
    }

    /// A held key repeats, as programs such as `vim` and `less` expect.
    fn apple_press_and_hold_enabled(&mut self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use gpui_kit::test::TestInput;
    use gpui_kit::{TestAppContext, VisualTestContext};
    use wrensmith_process::{Environment, Folder, Program, Programs, Setup, Start};

    use super::*;
    use crate::panel::Run;
    use crate::running::Session;

    /// Uses the keyboard on a terminal whose program is a list, and returns what it got.
    fn written(cx: &mut TestAppContext, act: impl FnOnce(&mut TestInput<'_>, &mut App)) -> String {
        let own = tempfile::tempdir().unwrap();
        let app = std::env::current_exe().unwrap();
        let mut setup = Setup::new(Environment::default(), app, own.path().join("records"));
        // No program runs here, and the shell that is asked would outlive the test.
        setup.asks_the_system = false;
        let programs = Arc::new(Programs::open(setup).unwrap());
        let folder = Folder::elsewhere(own.path()).unwrap();
        let run = Run::new(programs, "Test", move || {
            Start::new(Program::shell_of_the_user(), folder.clone())
        });
        let (session, commands) = Session::without_a_program();
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::init(cx);
        });
        let (panel, cx): (_, &mut VisualTestContext) = cx.add_window_view(|window, cx| {
            let mut panel = TerminalPanel::new(run, window, cx);
            panel.session = Some(session);
            panel.state = State::Running;
            panel
        });
        cx.update(|window, cx| {
            let cells = panel.read(cx).cells.clone().unwrap();
            let typed = TypedText::new(panel.downgrade(), cells);
            act(&mut TestInput::new(typed, window), cx);
        });
        commands()
            .into_iter()
            .filter_map(|command| match command {
                Command::Text(text) => Some(text),
                _ => None,
            })
            .collect()
    }

    #[gpui_kit::test]
    fn a_program_gets_a_word_only_when_it_is_ready(cx: &mut TestAppContext) {
        let text = written(cx, |input, cx| {
            input.compose_text(None, "に", None, cx);
            input.compose_text(None, "にほ", None, cx);
            assert_eq!(input.marked_text_range(cx), Some(0..2));
            input.commit_text("日本", cx);
            assert_eq!(input.marked_text_range(cx), None);
        });
        assert_eq!(text, "日本");
    }

    #[gpui_kit::test]
    fn a_dead_key_and_a_letter_are_one_sign(cx: &mut TestAppContext) {
        let text = written(cx, |input, cx| {
            input.compose_text(None, "´", None, cx);
            input.commit_text("é", cx);
        });
        assert_eq!(text, "é");
    }

    #[gpui_kit::test]
    fn a_word_that_is_taken_back_is_not_written(cx: &mut TestAppContext) {
        let text = written(cx, |input, cx| {
            input.compose_text(None, "にほ", None, cx);
            input.compose_text(None, "", None, cx);
            input.unmark_text(cx);
        });
        assert_eq!(text, "");
    }

    #[gpui_kit::test]
    fn a_click_keeps_the_word(cx: &mut TestAppContext) {
        let text = written(cx, |input, cx| {
            input.compose_text(None, "한", None, cx);
            input.unmark_text(cx);
            input.unmark_text(cx);
        });
        assert_eq!(text, "한");
    }

    #[gpui_kit::test]
    fn an_input_method_cannot_write_a_control_sign(cx: &mut TestAppContext) {
        let text = written(cx, |input, cx| input.commit_text("a\x1b[2J\rb", cx));
        assert_eq!(text, "a[2Jb");
    }
}
