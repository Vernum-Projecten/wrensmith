// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Things that come from a text: new ones, copies and what is pasted.

use wrensmith_bsn::Limits;

use super::{EditError, Work};
use crate::document::{Broken, Frame, List, ListId, ThingId};
use crate::text::{Text, common_indent, glue, has_comment, reindent};

const SPACE: [char; 4] = [' ', '\t', '\r', '\n'];

impl Work<'_> {
    /// Finds the list of a thing for a relationship, and makes it when it is not there.
    pub(crate) fn list_of(
        &mut self,
        thing: ThingId,
        relationship: &str,
    ) -> Result<ListId, EditError> {
        let part = wrensmith_bsn::read_part(relationship, Limits::default())?;
        let wrensmith_bsn::PartKind::Component {
            path,
            fields: wrensmith_bsn::Fields::None,
        } = part.kind
        else {
            return Err(EditError::NotARelationship);
        };
        let key = path.type_path().into_owned();
        let parts = &self.thing(thing)?.parts;
        let mut lists = parts
            .iter()
            .rev()
            .filter_map(|part| Some((part.list()?, part)));
        if let Some((list, _)) = lists.find(|(_, part)| is_same_list(&part.key(), &key)) {
            return Ok(list);
        }
        let list = ListId(self.tree.new_number());
        self.tree.lists.insert(list, List::default());
        let at = self.thing(thing)?.parts.len();
        self.insert_part(thing, at, &format!("{key} ["), Some(list))?;
        Ok(list)
    }

    /// Reads things from a text and puts them into a list. Returns the new things.
    pub(crate) fn paste(
        &mut self,
        list: ListId,
        before: Option<ThingId>,
        text: &str,
    ) -> Result<Vec<ThingId>, EditError> {
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        let text = self.with_free_names(text)?;
        self.paste_as_it_is(list, before, &text)
    }

    /// Puts things into a list with the names that they have.
    pub(crate) fn paste_as_it_is(
        &mut self,
        list: ListId,
        before: Option<ThingId>,
        text: &str,
    ) -> Result<Vec<ThingId>, EditError> {
        let newline = self.tree.newline;
        let start = text.trim_start_matches(SPACE);
        // A copy often starts in the middle of its first line.
        let indent = self.tree.indent_in(list);
        let text = reindent(start, &common_indent(start), &indent, newline);
        let (things, tail) = self.tree.read_loose(&text, Limits::default())?;
        if things.is_empty() {
            return Err(EditError::Nothing);
        }
        // The comments that stood before a `--`.
        let mut comments = String::new();
        for thing in &things {
            let found = self.tree.things.get_mut(thing).ok_or(Broken)?;
            let Frame {
                gap, lead, rest, ..
            } = &found.frame;
            let mut all = if comments.is_empty() {
                String::new()
            } else {
                format!("{comments}{newline}{indent}")
            };
            if has_comment(gap.as_str()) {
                all.push_str(gap.as_str().trim_start_matches(SPACE));
            }
            all.push_str(lead.as_str());
            let lead = Text::from(all);
            comments = trimmed_comment(rest);
            found.frame = Frame {
                lead,
                ..Frame::default()
            };
            self.insert(*thing, list, before)?;
        }
        comments = glue(&comments, &trimmed_comment(&tail), newline);
        if !comments.is_empty() {
            self.leave_comments(list, before, &format!("{newline}{indent}{comments}"))?;
        }
        Ok(things)
    }

    /// Puts the comments behind the last pasted thing before what follows it.
    fn leave_comments(
        &mut self,
        list: ListId,
        before: Option<ThingId>,
        comments: &str,
    ) -> Result<(), EditError> {
        let newline = self.tree.newline;
        if let Some(next) = before {
            let mut frame = self.frame(next)?;
            frame.gap = Text::from(glue(comments, frame.gap.as_str(), newline));
            return self.set_frame(next, frame);
        }
        let tail = glue(comments, &self.tail(list)?, newline);
        self.set_tail(list, &tail)
    }

    /// Makes a copy of a thing right behind it.
    pub(crate) fn duplicate(&mut self, thing: ThingId) -> Result<ThingId, EditError> {
        let found = self.thing(thing)?;
        let (list, after) = (found.list.ok_or(Broken)?, found.after);
        let text = self.tree.copy(thing);
        let new = self.paste(list, after, &text)?;
        new.first().copied().ok_or(EditError::Broken(Broken))
    }
}

fn trimmed_comment(text: &Text) -> String {
    if has_comment(text.as_str()) {
        text.as_str().trim_matches(SPACE).to_owned()
    } else {
        String::new()
    }
}

/// Whether two names stand for the same relationship. That of Bevy for children has several.
pub(crate) fn is_same_list(one: &str, other: &str) -> bool {
    let is_children =
        |name: &str| name == "Children" || name.starts_with("bevy") && name.ends_with("::Children");
    one == other || is_children(one) && is_children(other)
}
