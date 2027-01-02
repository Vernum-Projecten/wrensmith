// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The state of each field, and what it shows when nobody types in it.

use gpui_kit::Focusable;
use gpui_kit::component::input::{InputState, TextareaState};
use gpui_kit::component::searchable_list::SearchableListItem;
use gpui_kit::component::select::SelectState;
use gpui_kit::component::{ActiveTheme, h_flex, v_flex};
use gpui_kit::{
    App, Entity, IntoElement, ParentElement, SharedString, Styled, Subscription, Window, div,
};

use super::chooser::Chooser;
use super::colour::colour_in;
use super::curves;
use super::files::{FileChoice, Lines};
use super::light::Light;
use super::searched::List;
use super::texts::NoValue;
use super::things::{ThingChoice, ThingLines};
use crate::bevy_names::{self as names, Curve};
use crate::theme::TextSizes;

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
        all: Vec<Choice>,
        _hears: Subscription,
    },
    File {
        list: List<FileChoice>,
        /// What its lines were made of.
        lines: Lines,
        _hears: [Subscription; 2],
    },
    Thing {
        list: List<ThingChoice>,
        /// What its lines were made of.
        lines: ThingLines,
        _hears: [Subscription; 2],
    },
    Colour {
        picker: Entity<Chooser>,
        was: Light,
        /// Somebody chose a colour, perhaps the same one.
        chose: bool,
        _hears: [Subscription; 2],
    },
}

/// A choice in the code, which a person reads in words.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Choice {
    name: String,
    title: SharedString,
    /// What it does, when our list says it.
    says: Option<&'static str>,
    /// How it goes, when it is a ready curve.
    curve: Option<&'static Curve>,
}

impl Choice {
    /// Takes the type and the name in the code.
    pub(super) fn new(of: &str, name: &str) -> Self {
        let (title, says) = names::choice(of, name);
        Self {
            name: name.to_owned(),
            title: title.into(),
            says,
            curve: curves::curve(of, name),
        }
    }

    /// Whether its line in the list needs more room than its name.
    pub(super) fn says_more(&self) -> bool {
        self.says.is_some() || self.curve.is_some()
    }
}

impl SearchableListItem for Choice {
    type Value = String;

    fn title(&self) -> SharedString {
        self.title.clone()
    }

    fn render(&self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let says = self.says.map(|says| {
            div()
                .text_small()
                .text_color(cx.theme().muted_foreground)
                .child(says)
        });
        let words = v_flex().child(self.title()).children(says);
        let picture = self
            .curve
            .map(|curve| curves::picture(curve, cx.theme().blue, cx));
        h_flex().gap_2().children(picture).child(words)
    }

    fn value(&self) -> &String {
        &self.name
    }
}

/// What a field shows when nobody types in it.
pub(super) enum Now {
    Line(String),
    Text(String),
    Choice(Vec<Choice>, String),
    /// What the lines are made of, and the lines when that is new.
    File(Lines, Option<Vec<FileChoice>>),
    Thing(ThingLines, Option<Vec<ThingChoice>>),
    Colour(Light),
}

impl Editor {
    pub(super) fn is_for(&self, now: &Now) -> bool {
        match (self, now) {
            (Self::Line { .. }, Now::Line(_))
            | (Self::Text { .. }, Now::Text(_))
            | (Self::Thing { .. }, Now::Thing(..))
            | (Self::Colour { .. }, Now::Colour(_)) => true,
            (Self::Choice { all, .. }, Now::Choice(other, _)) => all == other,
            (Self::File { lines, .. }, Now::File(other, _)) => lines.kind == other.kind,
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
            Self::Choice { .. } | Self::File { .. } | Self::Thing { .. } => return None,
        };
        (now.as_ref() != was).then(|| now.to_string())
    }

    pub(super) fn has_focus(&self, window: &Window, cx: &App) -> bool {
        match self {
            Self::Line { input, .. } => input.focus_handle(cx).is_focused(window),
            _ => false,
        }
    }

    pub(super) const fn lines(&self) -> Option<&Lines> {
        match self {
            Self::File { lines, .. } => Some(lines),
            _ => None,
        }
    }

    pub(super) const fn thing_lines(&self) -> Option<&ThingLines> {
        match self {
            Self::Thing { lines, .. } => Some(lines),
            _ => None,
        }
    }

    pub(super) fn is_file_list_open(&self, cx: &App) -> bool {
        match self {
            Self::File { list, .. } => list.is_open(cx),
            _ => false,
        }
    }

    /// Returns what stands in a field of one line.
    pub(super) fn line(&self, cx: &App) -> Option<String> {
        match self {
            Self::Line { input, .. } => Some(input.read(cx).value().to_string()),
            _ => None,
        }
    }

    /// Returns another colour than before, which no scene has yet. The same one counts when its file is not right.
    pub(super) fn colour(&self, is_file_wrong: bool, cx: &App) -> Result<Option<Light>, NoValue> {
        let Self::Colour {
            picker, was, chose, ..
        } = self
        else {
            return Ok(None);
        };
        let now = colour_in(picker, cx)?;
        let is_new = |now: &Light| !now.reads_like(*was) || (*chose && is_file_wrong);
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
            (Self::File { list, lines, .. }, Now::File(new, all)) => {
                list.show(all, &new.now, window, cx);
                *lines = new;
            }
            (Self::Thing { list, lines, .. }, Now::Thing(new, all)) => {
                list.show(all, &new.now, window, cx);
                *lines = new;
            }
            (
                Self::Colour {
                    picker, was, chose, ..
                },
                Now::Colour(colour),
            ) => {
                // While it is open the person moves it.
                let is_open = picker.read(cx).is_open(cx);
                let is_shown =
                    || matches!(colour_in(picker, cx), Ok(Some(now)) if now.looks_like(colour));
                if !is_open && (!was.looks_like(colour) || !is_shown()) {
                    (*was, *chose) = (colour, false);
                    picker.update(cx, |picker, cx| picker.show(colour, window, cx));
                }
            }
            _ => {}
        }
    }
}
