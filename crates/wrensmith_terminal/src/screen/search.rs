// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use alacritty_terminal::grid::Dimensions as _;
use alacritty_terminal::index::{Boundary, Column, Direction, Line, Point, Side};
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::term::Term;
use alacritty_terminal::term::search::{Match, RegexIter, RegexSearch};

use super::frame::Found;
use super::replies::Listener;

/// The longest text to look for.
const LONGEST: usize = 200;
/// How many places are counted. More of them do not help anybody.
const MOST: usize = 9_999;

/// Looks for a text in all lines that are kept.
///
/// The place that was found last is the selection, so it moves along when new lines come.
pub(super) struct Search {
    pattern: RegexSearch,
    found: Found,
}

impl Search {
    /// Makes a search for exactly this text. Without a large letter in it, the size of a letter
    /// does not matter.
    pub(super) fn new(text: &str) -> Option<Self> {
        let mut pattern = String::new();
        for sign in text.chars().take(LONGEST) {
            // https://docs.rs/regex/1.12.2/regex/#syntax
            if r"\.+*?()|[]{}^$#&-~".contains(sign) {
                pattern.push('\\');
            }
            pattern.push(sign);
        }
        if pattern.is_empty() {
            return None;
        }
        Some(Self {
            pattern: RegexSearch::new(&pattern).ok()?,
            found: Found::default(),
        })
    }

    pub(super) fn found(&self) -> Found {
        self.found
    }

    /// Counts all places again, and says which one is selected.
    pub(super) fn count(&mut self, term: &Term<Listener>) {
        let selected = selected(term);
        let start = Point::new(term.topmost_line(), Column(0));
        let end = Point::new(term.bottommost_line(), term.last_column());
        let mut found = Found::default();
        for place in places(start, end, term, &mut self.pattern) {
            if found.count == MOST {
                found.more = true;
                break;
            }
            found.count = found.count.saturating_add(1);
            if selected == Some(*place.start()) {
                found.current = Some(found.count);
            }
        }
        self.found = found;
    }

    /// Selects the next place in a direction, goes on at the other end, and shows it.
    pub(super) fn go(&mut self, term: &mut Term<Listener>, direction: Direction) {
        let first = Point::new(term.topmost_line(), Column(0));
        let last = Point::new(term.bottommost_line(), term.last_column());
        let from = match (selected(term), direction) {
            (Some(at), Direction::Right) if at < last => at.add(term, Boundary::Grid, 1),
            (Some(at), Direction::Left) if at > first => at.sub(term, Boundary::Grid, 1),
            (_, Direction::Right) => first,
            (_, Direction::Left) => last,
        };
        let Some(place) = term.search_next(&mut self.pattern, from, direction, Side::Left, None)
        else {
            return;
        };
        let mut selection = Selection::new(SelectionType::Simple, *place.start(), Side::Left);
        selection.update(*place.end(), Side::Right);
        term.selection = Some(selection);
        term.scroll_to_point(*place.start());
        self.count(term);
    }

    /// Returns the places that the person sees.
    pub(super) fn seen(&mut self, term: &Term<Listener>) -> Vec<Match> {
        let offset = i32::try_from(term.grid().display_offset()).unwrap_or(i32::MAX);
        let top = Line(offset.saturating_neg());
        let bottom = top + term.screen_lines().saturating_sub(1);
        // A place can begin in the line above and go on here.
        let start = term.line_search_left(Point::new(top.max(term.topmost_line()), Column(0)));
        let furthest = top - MOST_LINES_BEFORE;
        let start = start.max(Point::new(furthest.max(term.topmost_line()), Column(0)));
        let end = Point::new(bottom, term.last_column());
        places(start, end, term, &mut self.pattern).collect()
    }
}

/// How far a line that goes on is followed to above the screen.
const MOST_LINES_BEFORE: usize = 100;

/// Finds the places that begin between two points, from above to below.
///
/// `RegexIter` 0.26.0 only stops at exactly the end. A wide sign that had no room at the end of the last
/// line ends in the next one, and then it goes round through all lines without an end.
fn places<'a>(
    start: Point,
    end: Point,
    term: &'a Term<Listener>,
    pattern: &'a mut RegexSearch,
) -> impl Iterator<Item = Match> + 'a {
    let mut before = None;
    RegexIter::new(start, end, Direction::Right, term, pattern).take_while(move |place| {
        let at = *place.start();
        at <= end && before.replace(at).is_none_or(|before| before < at)
    })
}

fn selected(term: &Term<Listener>) -> Option<Point> {
    let range = term.selection.as_ref()?.to_range(term)?;
    Some(range.start)
}
