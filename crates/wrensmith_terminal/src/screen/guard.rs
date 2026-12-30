// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use alacritty_terminal::term::{Term, TermMode};
use alacritty_terminal::vte::ansi::{
    Attr, CharsetIndex, ClearMode, CursorShape, CursorStyle, Handler, Hyperlink, KeyboardModes,
    KeyboardModesApplyBehavior, LineClearMode, Mode, NamedColor, PrivateMode, Rgb, StandardCharset,
    TabulationClearMode,
};

use super::address::Address;
use super::budget::Budget;
use super::keyboard::Keyboards;
use super::replies::{Listener, Replies};
use crate::look::Palette;

/// Stands between a program and the screen, and decides what each sequence may do.
///
/// What it leaves out:
///
/// - **The clipboard** (OSC 52) can neither be read nor changed.
/// - **A title** (OSC 0 and 2) reaches nothing. The app names the terminal itself.
/// - **A link** (OSC 8) is only kept for a web page or a mail address.
/// - **An answer** never holds words of the program, so it cannot run as a command.
/// - **The mouse pointer** (OSC 22) stays that of the app.
pub(super) struct Guard<'a> {
    pub(super) term: &'a mut Term<Listener>,
    pub(super) keyboards: &'a mut Keyboards,
    pub(super) replies: &'a Replies,
    pub(super) budget: &'a mut Budget,
    pub(super) palette: &'a Palette,
    /// Width and height of the whole terminal in pixels.
    pub(super) pixels: (u16, u16),
}

impl Guard<'_> {
    fn is_alternate(&self) -> bool {
        self.term.mode().contains(TermMode::ALT_SCREEN)
    }
}

/// Hands a method on without a change.
macro_rules! pass_on {
    ($($name:ident($($value:ident: $kind:ty),*);)*) => {
        $(
            #[inline]
            fn $name(&mut self, $($value: $kind),*) {
                self.term.$name($($value),*);
            }
        )*
    };
}

impl Handler for Guard<'_> {
    pass_on! {
        goto(line: i32, col: usize);
        goto_line(line: i32);
        goto_col(col: usize);
        insert_blank(count: usize);
        move_up(lines: usize);
        move_down(lines: usize);
        identify_terminal(intermediate: Option<char>);
        device_status(what: usize);
        move_forward(col: usize);
        move_backward(col: usize);
        move_down_and_cr(row: usize);
        move_up_and_cr(row: usize);
        put_tab(count: u16);
        backspace();
        carriage_return();
        linefeed();
        substitute();
        newline();
        set_horizontal_tabstop();
        scroll_up(lines: usize);
        scroll_down(lines: usize);
        insert_blank_lines(lines: usize);
        delete_lines(lines: usize);
        erase_chars(count: usize);
        delete_chars(count: usize);
        move_backward_tabs(count: u16);
        move_forward_tabs(count: u16);
        save_cursor_position();
        restore_cursor_position();
        clear_line(mode: LineClearMode);
        clear_screen(mode: ClearMode);
        clear_tabs(mode: TabulationClearMode);
        set_tabs(interval: u16);
        reverse_index();
        terminal_attribute(attr: Attr);
        set_mode(mode: Mode);
        unset_mode(mode: Mode);
        report_mode(mode: Mode);
        set_private_mode(mode: PrivateMode);
        unset_private_mode(mode: PrivateMode);
        report_private_mode(mode: PrivateMode);
        set_scrolling_region(top: usize, bottom: Option<usize>);
        set_keypad_application_mode();
        unset_keypad_application_mode();
        set_active_charset(index: CharsetIndex);
        configure_charset(index: CharsetIndex, charset: StandardCharset);
        reset_color(number: usize);
        decaln();
        text_area_size_chars();
        set_cursor_style(style: Option<CursorStyle>);
        set_cursor_shape(shape: CursorShape);
    }

    #[inline]
    fn input(&mut self, sign: char) {
        if self.budget.takes(self.term, sign) {
            self.term.input(sign);
        }
    }

    fn bell(&mut self) {
        self.replies.ring();
    }

    fn reset_state(&mut self) {
        self.keyboards.reset();
        self.term.reset_state();
    }

    fn set_color(&mut self, number: usize, color: Rgb) {
        // `alacritty_terminal` has room for this many, and trusts the number.
        if number <= last_color() {
            self.term.set_color(number, color);
        }
    }

    /// Tells a color. A program needs it to know whether the ground is dark.
    fn dynamic_color_sequence(&mut self, asked: String, number: usize, end: &str) {
        if number > last_color() {
            return;
        }
        let Rgb { r, g, b } = self.palette.numbered(number, self.term.colors());
        // `asked` is a number that the parser wrote, such as `11` or `4;1`.
        self.replies.write(&format!(
            "\x1b]{asked};rgb:{r:02x}{r:02x}/{g:02x}{g:02x}/{b:02x}{b:02x}{end}"
        ));
    }

    fn text_area_size_pixels(&mut self) {
        let (width, height) = self.pixels;
        self.replies.write(&format!("\x1b[4;{height};{width}t"));
    }

    fn set_hyperlink(&mut self, link: Option<Hyperlink>) {
        let link = link.filter(|link| Address::new(&link.uri).is_some());
        if let Some(link) = &link {
            self.budget.link(self.term, link);
        }
        self.term.set_hyperlink(link);
    }

    fn report_keyboard_mode(&mut self) {
        let modes = u8::from(self.keyboards.tells_apart(self.is_alternate()));
        self.replies.write(&format!("\x1b[?{modes}u"));
    }

    fn push_keyboard_mode(&mut self, modes: KeyboardModes) {
        self.keyboards.push(self.is_alternate(), modes);
    }

    fn pop_keyboard_modes(&mut self, count: u16) {
        self.keyboards.pop(self.is_alternate(), count);
    }

    fn set_keyboard_mode(&mut self, modes: KeyboardModes, how: KeyboardModesApplyBehavior) {
        self.keyboards.set(self.is_alternate(), modes, how);
    }
}

#[expect(
    clippy::as_conversions,
    reason = "the names are numbers, and have no other way to them"
)]
const fn last_color() -> usize {
    NamedColor::Cursor as usize
}
