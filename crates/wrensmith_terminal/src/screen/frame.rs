// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::sync::Arc;

use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::vte::ansi::{CursorShape, Rgb};
use wrensmith_ui_open::Address;

use super::address;
use super::modes::Modes;

/// Is one place on the screen as a person sees it: the line and the column, from 0.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Place {
    pub(crate) line: usize,
    pub(crate) column: usize,
}

/// Is one place on the screen with all that it takes to draw it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Shown {
    pub(crate) sign: char,
    /// What stands on top of the sign or belongs to it.
    pub(crate) marks: Option<Arc<str>>,
    pub(crate) ink: Rgb,
    /// The color behind the sign, when it is not that of the terminal.
    pub(crate) ground: Option<Rgb>,
    pub(crate) underline: Option<Rgb>,
    pub(crate) flags: Flags,
    /// The number of its link in [`Frame::links`].
    pub(crate) link: Option<usize>,
    pub(crate) is_selected: bool,
}

/// Is one line of the screen.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Row {
    pub(crate) cells: Vec<Shown>,
    /// The text goes on in the next line, because this one was too short.
    pub(crate) goes_on: bool,
}

impl Row {
    /// Returns the text without the space after its last sign, with the first column of each sign.
    pub(crate) fn text(&self) -> (String, Vec<usize>) {
        let mut text = String::new();
        let mut columns = Vec::new();
        let last = self.cells.iter().rposition(|cell| cell.sign != ' ');
        let cells = self.cells.iter().enumerate();
        for (column, cell) in cells.take(last.map_or(0, |last| last.saturating_add(1))) {
            if is_rest(cell.flags) {
                continue;
            }
            let marks = cell.marks.as_deref().unwrap_or_default();
            for sign in std::iter::once(cell.sign).chain(marks.chars()) {
                text.push(sign);
                columns.push(column);
            }
        }
        (text, columns)
    }
}

/// Says whether a place only holds the second half of a wide sign.
pub(crate) fn is_rest(flags: Flags) -> bool {
    flags.intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
}

/// Is where the next sign comes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Cursor {
    pub(crate) place: Place,
    pub(crate) shape: CursorShape,
    pub(crate) blinks: bool,
    pub(crate) color: Rgb,
    /// The color of the sign under a cursor that fills the place.
    pub(crate) ink: Rgb,
}

/// Is what a search found.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Found {
    pub(crate) count: usize,
    /// There are more, and they were not counted.
    pub(crate) more: bool,
    /// Which one is selected, from 1.
    pub(crate) current: Option<usize>,
}

/// Is all that the interface needs to draw the terminal once.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Frame {
    pub(crate) rows: Vec<Row>,
    /// `None` while the cursor is hidden or outside the part that is shown.
    pub(crate) cursor: Option<Cursor>,
    /// The line of the cursor is full. The next sign begins a new one, and not at the cursor.
    pub(crate) is_line_full: bool,
    pub(crate) links: Vec<Address>,
    pub(crate) ground: Rgb,
    pub(crate) modes: Modes,
    /// How many lines are above and below the part that is shown.
    pub(crate) above: usize,
    pub(crate) below: usize,
    /// How many lines left the screen at its top since the start, also those that are not kept.
    pub(crate) passed: usize,
    /// How often the program cleared the screen since the start.
    pub(crate) cleared: usize,
    pub(crate) has_selection: bool,
    /// The person is selecting with the keyboard.
    pub(crate) is_marking: bool,
    pub(crate) found: Option<Found>,
}

impl Frame {
    /// Returns the link at a place, and all places that show it.
    pub(crate) fn link_at(&self, place: Place) -> Option<(Address, Vec<Place>)> {
        let cell = self.rows.get(place.line)?.cells.get(place.column)?;
        if let Some(link) = cell.link {
            let places = self.places(|cell| cell.link == Some(link));
            return Some((self.links.get(link)?.clone(), places));
        }
        self.written_links()
            .into_iter()
            .find(|(_, places)| places.contains(&place))
    }

    /// Returns every address that can be opened from the screen, the lowest one first.
    pub(crate) fn addresses(&self) -> Vec<Address> {
        let mut found: Vec<(Place, Address)> = self
            .written_links()
            .into_iter()
            .filter_map(|(address, places)| Some((*places.first()?, address)))
            .collect();
        for (number, address) in self.links.iter().enumerate() {
            let first = self.places(|cell| cell.link == Some(number));
            found.extend(first.first().map(|place| (*place, address.clone())));
        }
        found.sort_by_key(|(place, _)| std::cmp::Reverse(*place));
        let mut addresses: Vec<Address> = Vec::new();
        for (_, address) in found {
            if !addresses.contains(&address) {
                addresses.push(address);
            }
        }
        addresses
    }

    fn places(&self, wanted: impl Fn(&Shown) -> bool) -> Vec<Place> {
        let mut places = Vec::new();
        for (line, row) in self.rows.iter().enumerate() {
            for (column, cell) in row.cells.iter().enumerate() {
                if wanted(cell) {
                    places.push(Place { line, column });
                }
            }
        }
        places
    }

    /// Finds the addresses that stand in the text, also over the end of a line.
    fn written_links(&self) -> Vec<(Address, Vec<Place>)> {
        let mut links = Vec::new();
        let (mut signs, mut places) = (Vec::new(), Vec::new());
        for (line, row) in self.rows.iter().enumerate() {
            for (column, cell) in row.cells.iter().enumerate() {
                if !is_rest(cell.flags) {
                    signs.push(cell.sign);
                    places.push(Place { line, column });
                }
            }
            if row.goes_on {
                continue;
            }
            for (range, address) in address::in_text(&signs) {
                let places = places.get(range).unwrap_or_default().to_vec();
                links.push((address, places));
            }
            signs.clear();
            places.clear();
        }
        links
    }
}
