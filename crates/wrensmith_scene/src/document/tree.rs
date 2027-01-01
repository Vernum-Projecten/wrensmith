// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The parts of a scene as they lie in memory. Together they are every byte of the file.

use std::collections::BTreeMap;
use std::fmt;
use std::ops::Range;

use wrensmith_bsn::trivia::next_piece;
use wrensmith_bsn::{Limits, Mistake, PartKind, read_part};

use super::known::Known;
use super::weight::Weight;
use crate::text::{Text, large, small, unit_of};

/// The byte order mark, which some programs of Windows write at the start of a file.
const MARK: char = '\u{feff}';

/// The identity of a thing in an open scene.
///
/// It stays the same when the thing changes, moves, goes and comes back, and it is never given to
/// another thing. The file does not hold it.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct ThingId(pub(crate) u64);

impl ThingId {
    /// Takes a number that another process sent. A command refuses one that no thing has.
    #[must_use]
    pub const fn from_number(number: u64) -> Self {
        Self(number)
    }

    /// Returns the number, to send it to another process.
    #[must_use]
    pub const fn number(self) -> u64 {
        self.0
    }
}

impl fmt::Display for ThingId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// A list of things: those at the top, or those of a relationship.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) struct ListId(pub(crate) u64);

/// What stands around the parts of a thing.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct Frame {
    /// The space before it, with comments that belong to nobody.
    pub(crate) gap: Text,
    /// The comments right above it, up to its first sign.
    pub(crate) lead: Text,
    /// What stands before the `--` behind it.
    pub(crate) rest: Text,
    pub(crate) separator: bool,
}

#[derive(Debug, Default)]
pub(crate) struct Thing {
    pub(crate) frame: Frame,
    pub(crate) parts: Vec<Part>,
    /// Nothing while an edit has taken it out. Then the list of undo holds on to it.
    pub(crate) list: Option<ListId>,
    pub(crate) before: Option<ThingId>,
    pub(crate) after: Option<ThingId>,
}

#[derive(Debug, Default)]
pub(crate) struct List {
    /// The thing that has this list. The list at the top has none.
    pub(crate) owner: Option<ThingId>,
    pub(crate) first: Option<ThingId>,
    pub(crate) last: Option<ThingId>,
    /// What stands before its last bracket, or before the end of the file.
    pub(crate) tail: Text,
}

/// A part of a thing, with the comments that belong to it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Part {
    /// The space before it, with comments that belong to nobody.
    pub(crate) gap: Text,
    /// Its own comments and itself. For a list this goes up to the bracket.
    pub(crate) text: Text,
    /// Where the part itself starts and ends in its text.
    start: u32,
    end: u32,
    /// How many brackets stand inside each other in it.
    pub(crate) depth: u32,
    pub(crate) kind: Kind,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum Kind {
    Name,
    Scene { cached: bool },
    Component,
    Template,
    TemplateValue,
    List(Box<Listed>),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Listed {
    pub(crate) list: ListId,
    /// The last bracket, with the comment behind it.
    pub(crate) close: Text,
}

impl Part {
    pub(crate) fn new(gap: Text, text: Text, core: Range<usize>, depth: usize, kind: Kind) -> Self {
        Self {
            gap,
            text,
            start: small(core.start),
            end: small(core.end),
            depth: small(depth),
            kind,
        }
    }

    /// Reads the text of a part. The comments around it can be there too.
    pub(crate) fn read(gap: Text, text: Text) -> Result<Self, Mistake> {
        let part = read_part(text.as_str(), Limits::default())?;
        let kind = match part.kind {
            PartKind::Name(_) => Kind::Name,
            PartKind::Scene { cached, .. } => Kind::Scene { cached },
            PartKind::Template { .. } => Kind::Template,
            PartKind::TemplateValue { .. } => Kind::TemplateValue,
            _ => Kind::Component,
        };
        let core = part.start..part.start.saturating_add(part.text.len());
        let depth = part.depth;
        Ok(Self::new(gap, text, core, depth, kind))
    }

    /// Returns the part without its comments.
    pub(crate) fn core(&self) -> &str {
        let core = large(self.start)..large(self.end);
        self.text.as_str().get(core).unwrap_or_default()
    }

    /// Returns the comments above it, up to its first sign.
    pub(crate) fn lead(&self) -> &str {
        let lead = ..large(self.start);
        self.text.as_str().get(lead).unwrap_or_default()
    }

    /// Returns the comment behind it.
    pub(crate) fn trail(&self) -> &str {
        let trail = large(self.end)..;
        self.text.as_str().get(trail).unwrap_or_default()
    }

    /// Makes its text longer, for a comment that belongs to it.
    pub(crate) fn set_text(&mut self, text: Text) {
        self.text = text;
    }

    /// Makes sure that it does not become a part of the one before it. `A` with `::b::C` behind it
    /// would be the type `A::b::C`, and `A` with `B` behind it `AB`.
    pub(crate) fn keep_apart_from(&mut self, before: &Self) -> Result<(), Mistake> {
        if before.ends_in_type() {
            self.without_root()?;
        }
        let is_word = |letter: char| letter.is_alphanumeric() || letter == '_';
        if self.gap.is_empty()
            && before.last_text().as_str().ends_with(is_word)
            && self.text.as_str().starts_with(is_word)
        {
            self.gap = Text::from(" ");
        }
        Ok(())
    }

    /// Whether it ends with the name of a type, which a `::` behind it would make longer.
    fn ends_in_type(&self) -> bool {
        matches!(
            self.kind,
            Kind::Component | Kind::Template | Kind::TemplateValue
        ) && !self.core().ends_with([')', '}'])
    }

    /// Leaves out a `::` at its start. The type means the same to Bevy without it.
    fn without_root(&mut self) -> Result<(), Mistake> {
        let Some(core) = self.core().strip_prefix("::") else {
            return Ok(());
        };
        let text = Text::from(format!("{}{core}{}", self.lead(), self.trail()));
        if let Kind::List(_) = self.kind {
            // Space and comments could stand behind the `::`.
            let mut start = self.lead().len();
            while let Some(found) = next_piece(text.as_str(), start)
                && found.piece.is_trivia()
            {
                start = found.end;
            }
            (self.start, self.end) = (small(start), self.end.saturating_sub(2));
            self.text = text;
        } else {
            *self = Self::read(self.gap.clone(), text)?;
        }
        Ok(())
    }

    /// Copies its texts, so that they no longer keep a whole file in memory.
    pub(crate) fn on_its_own(&self) -> Self {
        let mut part = Self {
            gap: self.gap.on_its_own(),
            text: self.text.on_its_own(),
            ..self.clone()
        };
        if let Kind::List(listed) = &mut part.kind {
            listed.close = listed.close.on_its_own();
        }
        part
    }

    pub(crate) const fn list(&self) -> Option<ListId> {
        match &self.kind {
            Kind::List(listed) => Some(listed.list),
            _ => None,
        }
    }

    /// Returns the last text of it, which a comment at the end stands in.
    pub(crate) fn last_text(&self) -> &Text {
        match &self.kind {
            Kind::List(listed) => &listed.close,
            _ => &self.text,
        }
    }

    /// Returns what it is called, such as `@village::House`. Parts with the same key go over
    /// each other.
    pub(crate) fn key(&self) -> String {
        let core = self.core();
        let core = match self.kind {
            Kind::List(_) => core.trim_end_matches('['),
            _ => core,
        };
        key_of(core).unwrap_or_default()
    }
}

/// Finds the key without reading the values, when the type is written in the plain way.
fn plain_key(text: &str) -> Option<&str> {
    let is_path = |letter: char| letter.is_ascii_alphanumeric() || matches!(letter, '_' | ':');
    let end = text.find(|letter| !is_path(letter)).unwrap_or(text.len());
    let (path, rest) = text.split_at_checked(end)?;
    let rest = rest.trim_start_matches([' ', '\t', '\r', '\n']);
    let is_whole = rest.is_empty() || rest.starts_with(['{', '(']);
    let path = path.strip_prefix("::").unwrap_or(path);
    (is_whole && !path.is_empty()).then_some(path)
}

/// Returns the key of a part from its text, or nothing when it is none.
///
/// A text that nobody read yet is only known to start with a part.
pub(crate) fn key_of(text: &str) -> Option<String> {
    let first = text.chars().next()?;
    if first.is_ascii_alphabetic() {
        if let Some(key) = plain_key(text) {
            return Some(key.to_owned());
        }
    } else if matches!(first, '@' | '~')
        && let Some(key) = plain_key(text.get(1..)?)
    {
        return Some(format!("{first}{key}"));
    }
    let part = read_part(text, Limits::default()).ok()?;
    Some(match part.kind {
        PartKind::Name(_) => "#".to_owned(),
        PartKind::Scene { cached, file } => {
            let mark = if cached { ':' } else { '@' };
            format!("{mark}{}", wrensmith_bsn::quote(&file))
        }
        PartKind::Component { path, .. } => path.type_path().into_owned(),
        PartKind::Template { path, .. } => format!("@{}", path.type_path()),
        PartKind::TemplateValue { path, .. } => format!("~{}", path.type_path()),
        _ => return None,
    })
}

/// A whole scene, with the things that undo can bring back.
#[derive(Debug)]
pub(crate) struct Tree {
    /// Whether the file starts with a byte order mark.
    pub(crate) mark: bool,
    pub(crate) things: BTreeMap<ThingId, Thing>,
    pub(crate) lists: BTreeMap<ListId, List>,
    pub(crate) top: ListId,
    /// The next free number for a thing or a list.
    pub(crate) next: u64,
    /// The weight of what is in the scene now.
    pub(crate) weight: Weight,
    /// One step to the right.
    pub(crate) unit: String,
    pub(crate) newline: &'static str,
    /// The names in it, when an edit asked for them.
    pub(crate) known: Option<Known>,
}

impl Tree {
    /// Learns from a file how it is written, for what comes new.
    pub(crate) fn learn_style(&mut self, text: &str) {
        self.unit = unit_of(text);
        let line = text.split_once('\n').map(|(line, _)| line);
        self.newline = if line.is_some_and(|line| line.ends_with('\r')) {
            "\r\n"
        } else {
            "\n"
        };
    }

    pub(crate) const fn new_number(&mut self) -> u64 {
        let number = self.next;
        self.next = self.next.saturating_add(1);
        number
    }

    /// Whether a thing is in the scene now, and not only in the list of undo.
    pub(crate) fn is_here(&self, thing: ThingId) -> bool {
        self.above(thing).last() == Some(self.top)
    }

    /// Goes from the list that holds a thing to the top.
    pub(crate) fn above(&self, thing: ThingId) -> impl Iterator<Item = ListId> + '_ {
        let list_of = |thing: ThingId| self.things.get(&thing)?.list;
        std::iter::successors(list_of(thing), move |list| {
            list_of(self.lists.get(list)?.owner?)
        })
    }

    /// Returns the thing that has a thing in one of its lists.
    pub(crate) fn owner(&self, thing: ThingId) -> Option<ThingId> {
        let list = self.things.get(&thing)?.list?;
        self.lists.get(&list)?.owner
    }

    /// Goes through the things of a list.
    pub(crate) fn children(&self, list: ListId) -> impl Iterator<Item = ThingId> + '_ {
        let first = self.lists.get(&list).and_then(|list| list.first);
        std::iter::successors(first, |thing| self.things.get(thing)?.after)
    }

    /// Returns a thing and everything in it, in the order of the file.
    pub(crate) fn with_all_in_it(&self, thing: ThingId) -> Vec<ThingId> {
        self.gather(vec![thing])
    }

    /// Returns all things of a list and everything in them, in the order of the file.
    pub(crate) fn all_of(&self, list: ListId) -> Vec<ThingId> {
        let mut waiting: Vec<ThingId> = self.children(list).collect();
        waiting.reverse();
        self.gather(waiting)
    }

    /// `waiting` has the first thing at its end.
    fn gather(&self, mut waiting: Vec<ThingId>) -> Vec<ThingId> {
        let mut all = Vec::new();
        while let Some(id) = waiting.pop() {
            all.push(id);
            let from = waiting.len();
            let parts = self.things.get(&id).map_or(&[][..], |thing| &thing.parts);
            for list in parts.iter().filter_map(Part::list) {
                waiting.extend(self.children(list));
            }
            if let Some(new) = waiting.get_mut(from..) {
                new.reverse();
            }
        }
        all
    }

    /// Puts things in an order in which each comes before those behind it in the same list.
    pub(crate) fn by_place(&self, things: Vec<ThingId>) -> Vec<ThingId> {
        let asked: std::collections::BTreeSet<ThingId> = things.iter().copied().collect();
        let mut ordered = Vec::with_capacity(things.len());
        for first in things {
            let before = |id: ThingId| self.things.get(&id)?.before.filter(|id| asked.contains(id));
            if before(first).is_none() {
                // The first of a row. Those right behind it follow.
                let after =
                    |id: &ThingId| self.things.get(id)?.after.filter(|id| asked.contains(id));
                ordered.extend(std::iter::successors(Some(first), after));
            }
        }
        ordered
    }

    /// Returns how many bytes the file has.
    pub(crate) fn length(&self) -> usize {
        let mark = if self.mark { MARK.len_utf8() } else { 0 };
        self.weight.bytes.saturating_add(mark)
    }

    /// Writes everything as text, byte for byte as it was read.
    pub(crate) fn write(&self) -> String {
        let mut out = String::with_capacity(self.length());
        if self.mark {
            out.push(MARK);
        }
        self.write_list(self.top, &mut out);
        out
    }

    /// The depth of a scene has a limit, so this can call itself.
    fn write_list(&self, list: ListId, out: &mut String) {
        for thing in self.children(list) {
            let Some(thing) = self.things.get(&thing) else {
                continue;
            };
            out.push_str(thing.frame.gap.as_str());
            self.write_thing(thing, out);
            out.push_str(thing.frame.rest.as_str());
            if thing.frame.separator {
                out.push_str("--");
            }
        }
        if let Some(list) = self.lists.get(&list) {
            out.push_str(list.tail.as_str());
        }
    }

    /// Writes a thing without the space around it.
    pub(crate) fn write_thing(&self, thing: &Thing, out: &mut String) {
        out.push_str(thing.frame.lead.as_str());
        for part in &thing.parts {
            out.push_str(part.gap.as_str());
            out.push_str(part.text.as_str());
            if let Kind::List(listed) = &part.kind {
                self.write_list(listed.list, out);
                out.push_str(listed.close.as_str());
            }
        }
    }

    /// Forgets things and everything in them. Nothing may point to them any more.
    pub(crate) fn forget(&mut self, thing: ThingId) {
        for id in self.with_all_in_it(thing) {
            if let Some(thing) = self.things.remove(&id) {
                for list in thing.parts.iter().filter_map(Part::list) {
                    self.lists.remove(&list);
                }
            }
        }
    }

    /// Forgets a list that no thing has, with everything in it.
    pub(crate) fn forget_list(&mut self, list: ListId) {
        for thing in self.children(list).collect::<Vec<_>>() {
            self.forget(thing);
        }
        self.lists.remove(&list);
    }
}
