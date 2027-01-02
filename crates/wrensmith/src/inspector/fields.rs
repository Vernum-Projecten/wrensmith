// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The state of each field, and what it shows when nobody types in it.

use gpui_kit::component::Colorize;
use gpui_kit::component::color_picker::ColorPickerState;
use gpui_kit::component::input::{InputState, TextareaState};
use gpui_kit::component::searchable_list::SearchableListItem;
use gpui_kit::component::select::SelectState;
use gpui_kit::{App, Entity, Hsla, SharedString, Subscription, Window};

use super::colour::colour_in;
use super::texts::NoValue;
use crate::bevy_names as names;

/// The state of a field of GPUI Kit, with what it had when nobody typed. That is what the field made of the value,
/// because it can leave out signs.
pub(super) enum Editor {
    Line {
        input: Entity<InputState>,
        was: String,
        _hears: [Subscription; 2],
    },
    Text {
        input: Entity<TextareaState>,
        was: String,
        _hears: Subscription,
    },
    Choice {
        select: Entity<SelectState<Vec<Choice>>>,
        all: Vec<String>,
        _hears: Subscription,
    },
    Colour {
        picker: Entity<ColorPickerState>,
        was: Hsla,
        /// Somebody chose a colour, perhaps the same one.
        chose: bool,
        _hears: [Subscription; 3],
    },
}

/// A choice in the code, which a person reads in words.
#[derive(Clone, Debug)]
pub(super) struct Choice(pub(super) String);

impl SearchableListItem for Choice {
    type Value = String;

    fn title(&self) -> SharedString {
        names::in_words(&self.0).into()
    }

    fn value(&self) -> &String {
        &self.0
    }
}

/// What a field shows when nobody types in it.
pub(super) enum Now {
    Line(String),
    Text(String),
    Choice(Vec<String>, String),
    Colour(Hsla),
}

impl Editor {
    pub(super) fn is_for(&self, now: &Now) -> bool {
        match (self, now) {
            (Self::Line { .. }, Now::Line(_))
            | (Self::Text { .. }, Now::Text(_))
            | (Self::Colour { .. }, Now::Colour(_)) => true,
            (Self::Choice { all, .. }, Now::Choice(other, _)) => all == other,
            _ => false,
        }
    }

    /// Returns what a person typed and did not send yet.
    pub(super) fn typed(&self, cx: &App) -> Option<String> {
        let (now, was) = match self {
            Self::Line { input, was, .. } => (input.read(cx).value(), was),
            Self::Text { input, was, .. } => (input.read(cx).value(), was),
            Self::Colour { .. } => {
                return self.colour(false, cx).transpose().map(|_| String::new());
            }
            Self::Choice { .. } => return None,
        };
        (now.as_ref() != was).then(|| now.to_string())
    }

    /// Returns what stands in a field of one line.
    pub(super) fn line(&self, cx: &App) -> Option<String> {
        match self {
            Self::Line { input, .. } => Some(input.read(cx).value().to_string()),
            _ => None,
        }
    }

    /// Returns another colour than before, which no scene has yet. The same one counts when its file is not right.
    pub(super) fn colour(&self, is_file_wrong: bool, cx: &App) -> Result<Option<Hsla>, NoValue> {
        let Self::Colour {
            picker, was, chose, ..
        } = self
        else {
            return Ok(None);
        };
        let now = colour_in(picker, cx)?;
        let is_new = |now: &Hsla| now.to_hex() != was.to_hex() || (*chose && is_file_wrong);
        Ok(now.filter(is_new))
    }

    pub(super) fn show(&mut self, now: Now, window: &mut Window, cx: &mut App) {
        match (self, now) {
            (Self::Line { input, was, .. }, Now::Line(text)) => {
                *was = input.update(cx, |input, cx| {
                    if input.value().as_ref() != text {
                        input.set_value(text, window, cx);
                    }
                    input.value().to_string()
                });
            }
            (Self::Text { input, was, .. }, Now::Text(text)) => {
                *was = input.update(cx, |input, cx| {
                    if input.value().as_ref() != text {
                        input.set_value(text, window, cx);
                    }
                    input.value().to_string()
                });
            }
            (Self::Choice { select, .. }, Now::Choice(_, value)) => {
                select.update(cx, |select, cx| {
                    if select.selected_value() != Some(&value) {
                        select.set_selected_value(&value, window, cx);
                    }
                });
            }
            (
                Self::Colour {
                    picker, was, chose, ..
                },
                Now::Colour(colour),
            ) => {
                // While it is open the person moves it.
                let is_open = picker.read(cx).is_open();
                let is_shown = || matches!(colour_in(picker, cx), Ok(Some(now)) if now == colour);
                if !is_open && (*was != colour || !is_shown()) {
                    (*was, *chose) = (colour, false);
                    picker.update(cx, |picker, cx| picker.set_value(colour, window, cx));
                }
            }
            _ => {}
        }
    }
}
