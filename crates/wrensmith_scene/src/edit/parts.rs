// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Adding, changing and removing the parts of a thing.

use wrensmith_bsn::trivia::ends_in_line_comment;
use wrensmith_bsn::{Limits, PartKind, read_part, read_value};

use super::error::{FieldPath, Step};
use super::fields::{self, Style};
use super::{EditError, MissingValue, Work, rows};
use crate::command::RowChange;
use crate::document::{Broken, Change, Frame, Kind, ListId, Listed, Part, ThingId, key_of};
use crate::text::{Text, common_indent, glue, has_comment, reindent};

const SPACE: [char; 4] = [' ', '\t', '\r', '\n'];

impl Work<'_> {
    /// Finds the part with a key. The last one counts for the game.
    pub(crate) fn find_part(&self, thing: ThingId, key: &str) -> Result<usize, EditError> {
        let key = key_of(key).unwrap_or_else(|| key.to_owned());
        let parts = &self.thing(thing)?.parts;
        let at = parts.iter().rposition(|part| part.key() == key);
        // A part that is a choice has the name of that choice in its key.
        let choice = || parts.iter().rposition(|part| is_choice(&part.key(), &key));
        at.or_else(choice).ok_or(EditError::NoPart(thing))
    }

    fn part(&self, thing: ThingId, at: usize) -> Result<&Part, EditError> {
        let part = self.thing(thing)?.parts.get(at);
        part.ok_or(EditError::NoPart(thing))
    }

    /// Changes the text of a part and nothing around it.
    pub(crate) fn set_core(
        &mut self,
        thing: ThingId,
        at: usize,
        core: &str,
    ) -> Result<(), EditError> {
        let part = self.part(thing, at)?;
        let text = format!("{}{core}{}", part.lead(), part.trail());
        let part = Part::read(part.gap.clone(), text.into())?;
        self.put_parts(thing, at, 1, vec![part])
    }

    /// Sets a value in a part, or leaves it out when there is none. A part that the file does not have is added,
    /// because another scene or another part can bring it along.
    pub(crate) fn set_value(
        &mut self,
        thing: ThingId,
        key: &str,
        steps: &[Step],
        value: Option<&str>,
    ) -> Result<(), EditError> {
        let mut at = match (self.find_part(thing, key), value) {
            (Err(EditError::NoPart(_)), Some(_)) => {
                return self.add_with_value(thing, key, steps, value);
            }
            (found, _) => found?,
        };
        let key = self.part(thing, at)?.key();
        at = self.part_with(thing, &key, steps)?.unwrap_or(at);
        let part = self.part(thing, at)?;
        if matches!(part.kind, Kind::List(_)) {
            return Err(EditError::NoValues);
        }
        if value.is_some()
            && self.types.is_some()
            && fields::is_bare(part.core())
            && let Some(choice) = self.choice_of_bare(thing, &key, steps, value)?
        {
            return self.set_core(thing, at, &choice);
        }
        let core = match value {
            Some(value) => {
                let indent = self.tree.part_indent(thing, at);
                let style = self.style(&indent);
                match fields::set(part.core(), steps, value, style) {
                    Err(EditError::ValueNotWritten(there)) => {
                        let outer = there.saturating_add(1);
                        let way = steps
                            .get(..outer)
                            .ok_or(EditError::ValueNotWritten(there))?;
                        let whole = self
                            .whole_value(thing, &key, steps, outer, Some(value))?
                            .ok_or(EditError::ValueNotWritten(there))?;
                        fields::set(part.core(), way, &whole, style)?
                    }
                    done => done?,
                }
            }
            None => fields::clear(part.core(), steps, self.tree.newline)?,
        };
        self.set_core(thing, at, &core)
    }

    /// Returns the choice that a bare name stands for, when its type has choices. A value in it needs that choice written,
    /// and only the type says so.
    fn choice_of_bare(
        &self,
        thing: ThingId,
        key: &str,
        steps: &[Step],
        value: Option<&str>,
    ) -> Result<Option<String>, EditError> {
        let whole = self.whole_value(thing, key, steps, 0, value)?;
        let whole = whole.ok_or(EditError::ValueNotWritten(0))?;
        let is_one = key_of(&whole).is_some_and(|choice| is_choice(&choice, key));
        Ok(is_one.then_some(whole))
    }

    /// Finds the part that has a value. Of two parts with the same key, the last one counts.
    fn part_with(
        &self,
        thing: ThingId,
        key: &str,
        steps: &[Step],
    ) -> Result<Option<usize>, EditError> {
        let has_it = |part: &Part| part.key() == key && fields::has(part.core(), steps);
        Ok(self.thing(thing)?.parts.iter().rposition(has_it))
    }

    /// Changes the rows of a list.
    pub(crate) fn change_list(
        &mut self,
        thing: ThingId,
        key: &str,
        steps: &[Step],
        change: &RowChange,
    ) -> Result<(), EditError> {
        let (at, is_new) = self.write_list(thing, key, steps)?;
        let (part, indent) = (self.part(thing, at)?, self.tree.part_indent(thing, at));
        let core = rows::change(part.core(), steps, change, is_new, self.style(&indent))?;
        self.set_core(thing, at, &core)
    }

    /// Writes a list as it is now, when the file leaves it out. Returns the place of its part, and whether
    /// it was written.
    pub(crate) fn write_list(
        &mut self,
        thing: ThingId,
        key: &str,
        steps: &[Step],
    ) -> Result<(usize, bool), EditError> {
        let known = match self.find_part(thing, key) {
            Ok(at) => self.part(thing, at)?.key(),
            Err(EditError::NoPart(_)) => key.to_owned(),
            Err(error) => return Err(error),
        };
        match self.part_with(thing, &known, steps)? {
            Some(at) => Ok((at, false)),
            None => Ok((self.write_out(thing, &known, steps)?, true)),
        }
    }

    /// Writes a value as it is now into a part that leaves it out. Returns the place of the part.
    fn write_out(&mut self, thing: ThingId, key: &str, steps: &[Step]) -> Result<usize, EditError> {
        let missing = || EditError::ValueNotWritten(steps.len().saturating_sub(1));
        let at = match self.find_part(thing, key) {
            Ok(at) => at,
            Err(EditError::NoPart(_)) => {
                self.add_with_value(thing, key, steps, None)?;
                return self.find_part(thing, key);
            }
            Err(error) => return Err(error),
        };
        let part = self.part(thing, at)?;
        if matches!(part.kind, Kind::List(_)) {
            return Err(EditError::NoValues);
        }
        if self.types.is_some()
            && fields::is_bare(part.core())
            && let Some(choice) = self.choice_of_bare(thing, key, steps, None)?
        {
            self.set_core(thing, at, &choice)?;
            return Ok(at);
        }
        let there = fields::steps_there(self.part(thing, at)?.core(), steps);
        let outer = there.saturating_add(1);
        let way = steps.get(..outer).ok_or_else(missing)?;
        let whole = self.whole_value(thing, key, steps, outer, None)?;
        let whole = whole.ok_or(EditError::ValueNotWritten(there))?;
        let indent = self.tree.part_indent(thing, at);
        let core = fields::set(part.core(), way, &whole, self.style(&indent))?;
        self.set_core(thing, at, &core)?;
        Ok(at)
    }

    fn style<'s>(&'s self, indent: &'s str) -> Style<'s> {
        Style {
            newline: self.tree.newline,
            indent,
            unit: &self.tree.unit,
        }
    }

    /// Asks for the value around one that the file leaves out, which is the part itself after no step.
    fn whole_value(
        &self,
        thing: ThingId,
        key: &str,
        steps: &[Step],
        outer: usize,
        value: Option<&str>,
    ) -> Result<Option<String>, EditError> {
        let all = &self.thing(thing)?.parts;
        let parts = all.iter().filter(|part| part.key() == key);
        let parts: Vec<String> = parts.map(|part| part.core().to_owned()).collect();
        let has_scene = || {
            all.iter()
                .any(|part| matches!(part.kind, Kind::Scene { .. }))
        };
        let missing = MissingValue {
            thing: (parts.is_empty() || has_scene()).then_some(thing),
            part: key.to_owned(),
            parts,
            field: FieldPath::from_steps(steps.to_vec()),
            outer,
            value: value.map(ToOwned::to_owned),
        };
        Ok(self.types.and_then(|types| types.whole_value(&missing)))
    }

    /// Adds a part with one value in it.
    fn add_with_value(
        &mut self,
        thing: ThingId,
        key: &str,
        steps: &[Step],
        value: Option<&str>,
    ) -> Result<(), EditError> {
        if self.types.is_none()
            || !matches!(
                read_part(key, Limits::default())?.kind,
                PartKind::Component { .. }
            )
        {
            return Err(EditError::NoPart(thing));
        }
        if let Some(value) = value {
            read_value(value, Limits::default())?;
        }
        let part = self.whole_value(thing, key, steps, 0, value)?;
        self.add_part(thing, &part.ok_or(EditError::ValueNotWritten(0))?)
    }

    /// Reads a part that someone gives: a component, a template or another scene.
    fn new_part(text: &str) -> Result<String, EditError> {
        let part = read_part(text, Limits::default())?;
        if matches!(part.kind, PartKind::Name(_)) {
            return Err(EditError::NotAPart);
        }
        Ok(part.text.to_owned())
    }

    /// Adds a component, a template or another scene, where Bevy and a person look for it.
    pub(crate) fn add_part(&mut self, thing: ThingId, text: &str) -> Result<(), EditError> {
        let core = Self::new_part(text)?;
        let key = key_of(&core).ok_or(EditError::NotAPart)?;
        let parts = &self.thing(thing)?.parts;
        if parts.iter().any(|part| part.key() == key) {
            return Err(EditError::PartIsThere(thing));
        }
        self.put_part(thing, &core)
    }

    /// Puts a part where Bevy and a person look for it, whatever is there already.
    pub(crate) fn put_part(&mut self, thing: ThingId, core: &str) -> Result<(), EditError> {
        let parts = &self.thing(thing)?.parts;
        let is_scene = |part: &Part| matches!(part.kind, Kind::Scene { .. } | Kind::Template);
        let at = match core.chars().next() {
            // The macro only takes it at the start.
            Some(':') => 0,
            // The components behind it go over what it brings.
            Some('@') => {
                let is_head = |part: &Part| is_scene(part) || matches!(part.kind, Kind::Name);
                parts.iter().take_while(|part| is_head(part)).count()
            }
            _ => {
                let last = parts.iter().rposition(|part| part.list().is_none());
                last.map_or(0, |last| last.saturating_add(1))
            }
        };
        self.insert_part(thing, at, core, None)
    }

    /// Puts a part in the place of another one.
    pub(crate) fn replace_part(
        &mut self,
        thing: ThingId,
        key: &str,
        text: &str,
    ) -> Result<(), EditError> {
        let core = Self::new_part(text)?;
        let at = self.find_part(thing, key)?;
        if matches!(self.part(thing, at)?.kind, Kind::List(_) | Kind::Name) {
            return Err(EditError::NotAPart);
        }
        let new = key_of(&core).ok_or(EditError::NotAPart)?;
        let mut others = self.thing(thing)?.parts.iter().enumerate();
        if others.any(|(other, part)| other != at && part.key() == new) {
            return Err(EditError::PartIsThere(thing));
        }
        let indent = self.tree.part_indent(thing, at);
        let core = reindent(&core, &common_indent(&core), &indent, self.tree.newline);
        self.set_core(thing, at, &core)
    }

    /// Puts a part before the one at a place. With a list, the text is its start.
    pub(crate) fn insert_part(
        &mut self,
        thing: ThingId,
        at: usize,
        core: &str,
        list: Option<ListId>,
    ) -> Result<(), EditError> {
        let newline = self.tree.newline;
        let indent = self.tree.indent_of(thing);
        let core = reindent(core, &common_indent(core), &indent, newline);
        let found = self.thing(thing)?;
        let (parts, count) = (&found.parts, found.parts.len());
        let has_line = |part: &Part| part.gap.as_str().contains('\n');
        let in_lines = if count > 1 {
            parts.iter().skip(1).any(has_line)
        } else {
            found.list.is_none_or(|list| self.tree.is_in_lines(list))
        };
        let is_behind_comment = at.checked_sub(1).and_then(|at| parts.get(at));
        let is_behind_comment =
            is_behind_comment.is_some_and(|part| ends_in_line_comment(part.last_text().as_str()));
        let line = format!("{newline}{indent}");
        let between = if in_lines || list.is_some() || is_behind_comment {
            Text::from(line)
        } else {
            Text::from(" ")
        };
        let gap = if at == 0 {
            Text::default()
        } else {
            between.clone()
        };
        let text = Text::from(core);
        let part = if let Some(list) = list {
            let end = text.len();
            let path = text.as_str().trim_end_matches('[').to_owned();
            let depth = read_part(&path, Limits::default())?.depth;
            let close = Text::from("]");
            let kind = Kind::List(Box::new(Listed { list, close }));
            Part::new(gap, text, 0..end, depth, kind)
        } else {
            Part::read(gap, text)?
        };
        let mut put = vec![part];
        let mut take = 0;
        if let Some(next) = parts.get(at)
            && (at == 0 || next.gap.is_empty())
        {
            let mut next = next.clone();
            let own = std::mem::take(&mut next.gap);
            next.gap = if own.is_empty() { between } else { own };
            put.push(next);
            take = 1;
        }
        self.put_parts(thing, at, take, put)?;
        self.close_thing(thing)
    }

    /// Removes a part with its comments. Those that belong to nobody stay.
    pub(crate) fn remove_part(&mut self, thing: ThingId, at: usize) -> Result<(), EditError> {
        let stays = self.part(thing, at)?.gap.as_str().to_owned();
        self.cut_part(thing, at, &stays)
    }

    /// Removes a part, and leaves all comments where it stood.
    pub(super) fn remove_but_comments(
        &mut self,
        thing: ThingId,
        at: usize,
    ) -> Result<(), EditError> {
        let part = self.part(thing, at)?;
        let gap = part.gap.as_str();
        let needs_gap = has_comment(gap) || !part.lead().is_empty();
        let gap = if needs_gap { gap } else { "" };
        let stays = format!("{gap}{}{}", part.lead(), part.trail());
        self.cut_part(thing, at, &stays)
    }

    /// Removes a part. When there are comments in `stays`, they take its place.
    fn cut_part(&mut self, thing: ThingId, at: usize, stays: &str) -> Result<(), EditError> {
        let newline = self.tree.newline;
        let gap = self.part(thing, at)?.gap.clone();
        let next = self.thing(thing)?.parts.get(at.saturating_add(1)).cloned();
        let loose = if has_comment(stays) {
            stays.trim_end_matches(SPACE).to_owned()
        } else {
            String::new()
        };
        let Some(mut next) = next else {
            self.put_parts(thing, at, 1, Vec::new())?;
            if !loose.is_empty() {
                self.add_behind(thing, &loose)?;
            }
            return self.close_thing(thing);
        };
        if at == 0 && !loose.is_empty() {
            let mut frame = self.frame(thing)?;
            let indent = self.tree.indent_of(thing);
            let (lead, loose) = (frame.lead.as_str(), loose.trim_start_matches(SPACE));
            frame.lead = Text::from(format!("{lead}{loose}{newline}{indent}"));
            self.set_frame(thing, frame)?;
        }
        next.gap = if at == 0 {
            Text::from(next.gap.as_str().trim_start_matches(SPACE))
        } else if !loose.is_empty() || has_comment(next.gap.as_str()) {
            Text::from(glue(&loose, next.gap.as_str(), newline))
        } else if gap.is_empty() {
            if next.gap.is_empty() {
                Text::from(" ")
            } else {
                next.gap
            }
        } else {
            gap
        };
        let parts = &self.thing(thing)?.parts;
        let before = at.checked_sub(1).and_then(|before| parts.get(before));
        if before.is_some_and(|part| ends_in_line_comment(part.last_text().as_str())) {
            next.gap = Text::from(behind_line_comment(next.gap.as_str(), newline));
        }
        self.put_parts(thing, at, 2, vec![next])
    }

    /// Puts comments that belong to nobody behind a thing.
    fn add_behind(&mut self, thing: ThingId, comments: &str) -> Result<(), EditError> {
        let newline = self.tree.newline;
        let found = self.tree.things.get(&thing).ok_or(Broken)?;
        if found.frame.separator {
            let rest = glue(comments, found.frame.rest.as_str(), newline);
            let rest = Text::from(glue_separator(&rest, newline));
            let frame = Frame {
                rest,
                ..found.frame.clone()
            };
            return self.apply(Change::Frame { thing, frame });
        }
        let list = found.list.ok_or(Broken)?;
        let tail = glue(comments, &self.tail(list)?, newline);
        self.set_tail(list, &tail)
    }

    /// Makes sure that a thing ends where it should: an empty one needs a `--`, and a line comment
    /// at its end a new line.
    fn close_thing(&mut self, thing: ThingId) -> Result<(), EditError> {
        let newline = self.tree.newline;
        let found = self.tree.things.get(&thing).ok_or(Broken)?;
        let mut frame = found.frame.clone();
        let list = found.list.ok_or(Broken)?;
        if found.parts.is_empty() && !frame.separator {
            frame.separator = true;
        }
        if !frame.separator {
            let tail = self.tail(list)?;
            return self.set_tail(list, &tail);
        }
        let ends_open = self.ends_open(thing);
        if ends_open {
            frame.rest = Text::from(behind_line_comment(frame.rest.as_str(), newline));
        }
        frame.rest = Text::from(glue_separator(frame.rest.as_str(), newline));
        self.set_frame(thing, frame)
    }
}

/// Whether a key is a choice of this type, such as `Shape::Round` of `Shape`. Nothing else can stand behind the name
/// of a type.
fn is_choice(key: &str, kind: &str) -> bool {
    let choice = key
        .strip_prefix(kind)
        .and_then(|rest| rest.strip_prefix("::"));
    choice.is_some_and(|choice| !choice.contains("::"))
}

/// Makes sure that a line comment does not swallow what comes behind it.
fn behind_line_comment(text: &str, newline: &str) -> String {
    let glued = glue("//", text, newline);
    glued.strip_prefix("//").unwrap_or(&glued).to_owned()
}

/// Makes sure that a line comment does not swallow the `--` behind it.
fn glue_separator(rest: &str, newline: &str) -> String {
    let closed = glue(rest, "--", newline);
    closed.strip_suffix("--").unwrap_or(rest).to_owned()
}
