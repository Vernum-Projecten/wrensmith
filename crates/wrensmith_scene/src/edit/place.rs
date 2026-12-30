// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Putting things and parts in their place, and taking them out, with the space around them.

use super::{EditError, Work};
use crate::document::{Broken, Change, Frame, Kind, ListId, Part, ThingId, Tree};
use crate::text::{Text, glue, has_comment, line_indent, reindent};

const SPACE: [char; 4] = [' ', '\t', '\r', '\n'];

impl Tree {
    /// Returns the space at the start of the line on which a thing begins.
    pub(crate) fn indent_of(&self, id: ThingId) -> String {
        let mut next = Some(id);
        while let Some(id) = next {
            let Some(thing) = self.things.get(&id) else {
                break;
            };
            for text in [&thing.frame.lead, &thing.frame.gap] {
                if let Some(indent) = line_indent(text.as_str()) {
                    return indent.to_owned();
                }
            }
            // It stands on the line of its list.
            let Some(list) = thing
                .list
                .and_then(|list| Some((list, self.lists.get(&list)?)))
            else {
                break;
            };
            next = list.1.owner;
            if let Some(owner) = next {
                let parts = self.things.get(&owner).map(|owner| &owner.parts);
                let at = parts.and_then(|parts| {
                    let is_it = |part: &Part| part.list() == Some(list.0);
                    parts.iter().position(is_it)
                });
                if let Some(indent) = at.and_then(|at| self.part_line(owner, at)) {
                    return indent;
                }
            }
        }
        String::new()
    }

    /// Returns the space at the start of the line of a part, when it begins behind the first line
    /// of its thing.
    fn part_line(&self, thing: ThingId, at: usize) -> Option<String> {
        let parts = self.things.get(&thing)?.parts.get(..=at)?;
        parts.iter().rev().find_map(|part| {
            let lead = line_indent(part.lead());
            let indent = lead.or_else(|| line_indent(part.gap.as_str()))?;
            Some(indent.to_owned())
        })
    }

    /// Returns the space at the start of the line on which a part begins.
    pub(crate) fn part_indent(&self, thing: ThingId, at: usize) -> String {
        let line = self.part_line(thing, at);
        line.unwrap_or_else(|| self.indent_of(thing))
    }

    /// Returns the space before the things of a list, also when it has none yet.
    pub(crate) fn indent_in(&self, list: ListId) -> String {
        if let Some(first) = self.children(list).next() {
            return self.indent_of(first);
        }
        if list == self.top {
            return String::new();
        }
        format!("{}{}", self.indent_around(list), self.unit)
    }

    /// Returns the space before the line on which a list begins.
    fn indent_around(&self, list: ListId) -> String {
        let owner = self.lists.get(&list).and_then(|list| list.owner);
        let Some(owner) = owner else {
            return String::new();
        };
        let parts = self
            .things
            .get(&owner)
            .map_or(&[][..], |owner| &owner.parts);
        let at = parts.iter().position(|part| part.list() == Some(list));
        self.part_indent(owner, at.unwrap_or_default())
    }

    /// Whether each thing of a list stands on lines of its own.
    pub(super) fn is_in_lines(&self, list: ListId) -> bool {
        let Some(list_found) = self.lists.get(&list) else {
            return true;
        };
        let has_line = |thing: ThingId| {
            let thing = self.things.get(&thing);
            thing.is_none_or(|thing| {
                thing.frame.gap.as_str().contains('\n') || thing.frame.lead.as_str().contains('\n')
            })
        };
        match (list_found.first, list_found.last) {
            (Some(first), Some(end)) if first == end => list == self.top || has_line(first),
            (_, Some(end)) => has_line(end),
            _ => true,
        }
    }
}

impl Work<'_> {
    pub(super) fn frame(&self, thing: ThingId) -> Result<Frame, EditError> {
        let thing = self.tree.things.get(&thing).ok_or(Broken)?;
        Ok(thing.frame.clone())
    }

    pub(super) fn set_frame(&mut self, thing: ThingId, frame: Frame) -> Result<(), EditError> {
        if self.frame(thing)? == frame {
            return Ok(());
        }
        self.apply(Change::Frame { thing, frame })
    }

    /// Whether the text of a thing ends in a line comment.
    pub(super) fn ends_open(&self, thing: ThingId) -> bool {
        let thing = self.tree.things.get(&thing);
        let last = thing.and_then(|thing| thing.parts.last());
        last.is_some_and(|part| {
            wrensmith_bsn::trivia::ends_in_line_comment(part.last_text().as_str())
        })
    }

    /// Sets what stands at the end of a list, so that no line comment swallows its bracket.
    pub(super) fn set_tail(&mut self, list: ListId, tail: &str) -> Result<(), EditError> {
        let newline = self.tree.newline;
        let end = self.tree.lists.get(&list).ok_or(Broken)?.last;
        let is_open = end.is_some_and(|end| {
            let has_separator = self.frame(end).is_ok_and(|frame| frame.separator);
            !has_separator && self.ends_open(end)
        });
        // The end of the file may follow a line comment.
        let ends_the_file = list == self.tree.top && tail.is_empty();
        let start = if is_open && !ends_the_file { "//" } else { "" };
        let tail = glue(start, tail, newline);
        let tail = tail.strip_prefix(start).unwrap_or(&tail);
        let tail = if list == self.tree.top {
            tail.to_owned()
        } else {
            let closed = glue(tail, "]", newline);
            closed.strip_suffix(']').unwrap_or(tail).to_owned()
        };
        if self.tree.lists.get(&list).ok_or(Broken)?.tail.as_str() == tail {
            return Ok(());
        }
        let tail = Text::from(tail);
        self.apply(Change::Tail { list, tail })
    }

    pub(super) fn tail(&self, list: ListId) -> Result<String, EditError> {
        let list = self.tree.lists.get(&list).ok_or(Broken)?;
        Ok(list.tail.as_str().to_owned())
    }

    /// Puts a thing into a list. Its lines already start where those of the list do.
    pub(crate) fn insert(
        &mut self,
        thing: ThingId,
        list: ListId,
        before: Option<ThingId>,
    ) -> Result<(), EditError> {
        self.check_depth(list, self.tree.weigh(thing).depth)?;
        let line = format!("{}{}", self.tree.newline, self.tree.indent_in(list));
        let in_lines = self.tree.is_in_lines(list);
        let between = Text::from(if in_lines { line.as_str() } else { " " });
        let rest = if self.ends_open(thing) {
            Text::from(line.as_str())
        } else {
            between.clone()
        };
        let lead = self.frame(thing)?.lead;
        let is_empty = |work: &Self, thing: ThingId| {
            let thing = work.tree.things.get(&thing);
            thing.is_some_and(|thing| thing.parts.is_empty())
        };
        let end = self.tree.lists.get(&list).ok_or(Broken)?.last;
        let mut frame = Frame {
            gap: between.clone(),
            lead,
            rest: Text::default(),
            separator: false,
        };
        let mut tail = self.tail(list)?;
        if let Some(next) = before {
            // It takes the place of the next one, and the comments above that place stay there.
            let mut other = self.frame(next)?;
            frame.gap = std::mem::replace(&mut other.gap, between);
            (frame.rest, frame.separator) = (rest, true);
            self.set_frame(next, other)?;
        } else if let Some(end) = end {
            let mut other = self.frame(end)?;
            if other.separator && !is_empty(self, end) {
                // This list has a `--` at its end too.
                (frame.rest, frame.separator) = (rest, true);
            } else if !other.separator {
                other.rest = if self.ends_open(end) {
                    Text::from(line.as_str())
                } else {
                    between
                };
                other.separator = true;
                self.set_frame(end, other)?;
            }
        } else if list == self.tree.top {
            frame.gap = if tail.trim_matches(SPACE).is_empty() {
                Text::default()
            } else {
                // The comments at the start of a file, such as its licence.
                let head = tail.trim_end_matches(SPACE);
                Text::from(format!("{head}{0}{0}", self.tree.newline))
            };
            self.tree.newline.clone_into(&mut tail);
        } else {
            let head = tail.trim_end_matches(SPACE);
            frame.gap = Text::from(format!("{head}{line}"));
            tail = format!("{}{}", self.tree.newline, self.tree.indent_around(list));
        }
        if is_empty(self, thing) && !frame.separator {
            frame.separator = true;
        }
        self.set_frame(thing, frame)?;
        self.apply(Change::Link {
            thing,
            list,
            before,
        })?;
        self.set_tail(list, &tail)
    }

    /// Takes a thing out of its list. The comments that belong to nobody stay.
    pub(crate) fn detach(&mut self, thing: ThingId) -> Result<(), EditError> {
        let found = self.tree.things.get(&thing).ok_or(Broken)?;
        let (before, after) = (found.before, found.after);
        let list = found.list.ok_or(Broken)?;
        let Frame {
            gap,
            rest,
            separator,
            ..
        } = found.frame.clone();
        let newline = self.tree.newline;
        let comment = |text: &Text| has_comment(text.as_str());
        let trimmed = |text: &Text| text.as_str().trim_end_matches(SPACE).to_owned();
        self.apply(Change::Unlink { thing })?;
        if let Some(next) = after {
            let mut other = self.frame(next)?;
            let (from_gap, from_rest) = (comment(&gap), comment(&rest));
            other.gap = if !comment(&other.gap) && !from_rest {
                gap
            } else {
                let mut all = if from_gap || before.is_none() {
                    trimmed(&gap)
                } else {
                    String::new()
                };
                if from_rest {
                    all = glue(&all, &trimmed(&rest), newline);
                }
                Text::from(glue(&all, other.gap.as_str(), newline))
            };
            return self.set_frame(next, other);
        }
        let mut tail = String::new();
        if let Some(last) = before
            && !separator
        {
            let mut other = self.frame(last)?;
            let is_empty = self.tree.things.get(&last).ok_or(Broken)?.parts.is_empty();
            if !is_empty {
                if comment(&other.rest) {
                    tail = trimmed(&other.rest);
                }
                (other.rest, other.separator) = (Text::default(), false);
                self.set_frame(last, other)?;
            }
        }
        for text in [&gap, &rest] {
            if comment(text) {
                tail = glue(&tail, &trimmed(text), newline);
            }
        }
        let tail = glue(&tail, &self.tail(list)?, newline);
        self.set_tail(list, &tail)
    }

    /// Moves the lines of a thing, and of everything in it, to the left or the right.
    pub(crate) fn shift(&mut self, thing: ThingId, from: &str, to: &str) -> Result<(), EditError> {
        if from == to {
            return Ok(());
        }
        let newline = self.tree.newline;
        let moved = |text: &Text| {
            if text.as_str().contains('\n') {
                Text::from(reindent(text.as_str(), from, to, newline))
            } else {
                text.clone()
            }
        };
        for id in self.tree.with_all_in_it(thing) {
            let found = self.tree.things.get(&id).ok_or(Broken)?;
            let frame = Frame {
                gap: moved(&found.frame.gap),
                lead: moved(&found.frame.lead),
                rest: moved(&found.frame.rest),
                separator: found.frame.separator,
            };
            let mut lists = Vec::new();
            let mut parts = Vec::new();
            for (at, part) in found.parts.iter().enumerate() {
                let mut new = part.moved(&moved);
                if let Kind::List(listed) = &mut new.kind {
                    listed.close = moved(&listed.close);
                    let tail = &self.tree.lists.get(&listed.list).ok_or(Broken)?.tail;
                    let new_tail = moved(tail);
                    if new_tail != *tail {
                        lists.push((listed.list, new_tail));
                    }
                }
                if new != *part {
                    parts.push((at, new));
                }
            }
            self.set_frame(id, frame)?;
            for (at, part) in parts {
                self.put_parts(id, at, 1, vec![part])?;
            }
            for (list, tail) in lists {
                self.apply(Change::Tail { list, tail })?;
            }
        }
        Ok(())
    }
}

impl Part {
    /// Changes both of its texts, and finds the part in the new one again.
    fn moved(&self, change: &impl Fn(&Text) -> Text) -> Self {
        let lead = change(&Text::from(self.lead()));
        let core = change(&Text::from(self.core()));
        let all = format!("{}{}{}", lead.as_str(), core.as_str(), self.trail());
        let start = lead.len();
        Self::new(
            change(&self.gap),
            Text::from(all),
            start..start.saturating_add(core.len()),
            crate::text::large(self.depth),
            self.kind.clone(),
        )
    }
}
