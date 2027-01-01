// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Making the tree from what the reader finds.

use std::collections::BTreeMap;

use wrensmith_bsn::{Limits, Mistake, PartKind, Related, Sink, read_into};

use super::tree::{Frame, Kind, List, ListId, Listed, Part, Thing, ThingId, Tree};
use super::weight::Weight;
use crate::text::{Text, split};

/// A list of things that is being read.
struct OpenList {
    list: List,
    id: ListId,
    /// The thing that has this list, which goes on behind it.
    outside: Option<(ThingId, Thing)>,
}

struct Builder<'a> {
    tree: &'a mut Tree,
    file: Text,
    /// Everything before this place belongs to something.
    done: usize,
    open: Vec<OpenList>,
    thing: Option<(ThingId, Thing)>,
}

impl Builder<'_> {
    /// Takes the text up to a place.
    fn take(&mut self, until: usize) -> Text {
        let text = self.file.slice(self.done..until);
        self.done = until;
        text
    }

    /// Takes the space up to a place. The comment behind the last part goes to that part. Returns
    /// what belongs to nobody, and the comments above the part on the right.
    fn space(&mut self, until: usize, has_right: bool) -> (Text, Text) {
        let space = self.take(until);
        let last = self.thing.as_mut().and_then(|(_, thing)| {
            let is_first = thing.parts.is_empty();
            (!is_first).then(|| thing.parts.last_mut()).flatten()
        });
        let (left, right) = split(space.as_str(), last.is_some(), has_right);
        if left > 0
            && let Some(part) = last
        {
            let more = space.slice(0..left);
            append(part, &more);
        }
        (space.slice(left..right), space.slice(right..space.len()))
    }

    fn add(&mut self, start: usize, length: usize, depth: usize, kind: Kind) {
        let is_first = self
            .thing
            .as_ref()
            .is_none_or(|(_, thing)| thing.parts.is_empty());
        let (mut gap, lead) = self.space(start, true);
        let from = if is_first {
            if let Some((_, thing)) = &mut self.thing {
                thing.frame.gap = std::mem::take(&mut gap);
                thing.frame.lead = lead;
            }
            start
        } else {
            start.saturating_sub(lead.len())
        };
        let end = start.saturating_add(length);
        let text = self.file.slice(from..end);
        self.done = end;
        let core = start.saturating_sub(from)..text.len();
        if let Some((_, thing)) = &mut self.thing {
            thing.parts.push(Part::new(gap, text, core, depth, kind));
        }
    }

    /// Puts the last thing into its list.
    fn end_thing(&mut self) {
        let (Some((id, mut thing)), Some(open)) = (self.thing.take(), self.open.last_mut()) else {
            return;
        };
        thing.list = Some(open.id);
        thing.before = open.list.last;
        if let Some(before) = open.list.last {
            if let Some(before) = self.tree.things.get_mut(&before) {
                before.after = Some(id);
            }
        } else {
            open.list.first = Some(id);
        }
        open.list.last = Some(id);
        self.tree.things.insert(id, thing);
    }

    fn open_list(&mut self) -> ListId {
        let id = ListId(self.tree.new_number());
        let outside = self.thing.take();
        self.open.push(OpenList {
            list: List {
                owner: outside.as_ref().map(|(id, _)| *id),
                ..List::default()
            },
            id,
            outside,
        });
        id
    }

    /// Ends the list, whose last thing may have taken a comment from before the bracket.
    fn close_list(&mut self, until: usize) -> Option<ListId> {
        // A thing without a `--` behind it is still open.
        let (tail, _) = self.space(until, false);
        self.end_thing();
        let mut open = self.open.pop()?;
        open.list.tail = tail;
        self.thing = open.outside;
        self.tree.lists.insert(open.id, open.list);
        Some(open.id)
    }
}

/// Makes the last text of a part longer. The two stand behind each other in the file.
fn append(part: &mut Part, more: &Text) {
    let whole = |text: &Text| Text::from(format!("{}{}", text.as_str(), more.as_str()));
    if let Kind::List(listed) = &mut part.kind {
        listed.close = whole(&listed.close);
    } else {
        let text = whole(&part.text);
        part.set_text(text);
    }
}

impl<'t> Sink<'t> for Builder<'_> {
    fn thing_starts(&mut self, _: usize) {
        // The one before it had a `--`, so it is in its list already.
        let id = ThingId(self.tree.new_number());
        self.thing = Some((id, Thing::default()));
    }

    fn part(&mut self, part: wrensmith_bsn::Part<'t>) {
        let kind = match part.kind {
            PartKind::Name(_) => Kind::Name,
            PartKind::Scene { cached, .. } => Kind::Scene { cached },
            PartKind::Template { .. } => Kind::Template,
            PartKind::TemplateValue { .. } => Kind::TemplateValue,
            _ => Kind::Component,
        };
        self.add(part.start, part.text.len(), part.depth, kind);
    }

    fn list_starts(&mut self, related: Related<'t>) {
        let list = ListId(self.tree.next);
        let close = Text::default();
        let kind = Kind::List(Box::new(Listed { list, close }));
        self.add(related.start, related.text.len(), related.depth, kind);
        self.open_list();
    }

    fn list_ends(&mut self, bracket: usize) {
        self.close_list(bracket);
        let close = self.take(bracket.saturating_add(1));
        let last = self
            .thing
            .as_mut()
            .and_then(|(_, thing)| thing.parts.last_mut());
        if let Some(Part {
            kind: Kind::List(listed),
            ..
        }) = last
        {
            listed.close = close;
        }
    }

    fn thing_ends(&mut self, separator: Option<usize>) {
        let Some(separator) = separator else {
            // The space behind it goes to the list, once we know where that ends.
            return;
        };
        let (rest, _) = self.space(separator, false);
        self.done = separator.saturating_add(2);
        if let Some((_, thing)) = &mut self.thing {
            thing.frame.separator = true;
            if thing.parts.is_empty() {
                thing.frame.gap = rest;
            } else {
                thing.frame.rest = rest;
            }
        }
        self.end_thing();
    }
}

impl Tree {
    /// Reads a whole scene.
    pub(crate) fn read(text: &str, limits: Limits) -> Result<Self, Mistake> {
        let mark = text.starts_with('\u{feff}');
        let mut tree = Self {
            mark,
            things: BTreeMap::new(),
            lists: BTreeMap::new(),
            top: ListId(0),
            next: 0,
            weight: Weight::default(),
            unit: String::new(),
            newline: "\n",
            known: None,
        };
        tree.top = tree.read_list(text, limits)?;
        tree.learn_style(text);
        tree.weight = tree.weigh_list(tree.top, 0);
        Ok(tree)
    }

    /// Reads things into a list that belongs to nothing yet.
    pub(crate) fn read_list(&mut self, text: &str, limits: Limits) -> Result<ListId, Mistake> {
        // Before the text is copied.
        limits.check_size(text)?;
        let mark = if text.starts_with('\u{feff}') { 3 } else { 0 };
        let before = self.next;
        let mut builder = Builder {
            tree: self,
            file: Text::from(text),
            done: mark,
            open: Vec::new(),
            thing: None,
        };
        let top = builder.open_list();
        match read_into(text, limits, &mut builder) {
            Ok(()) => {
                builder.close_list(text.len());
                Ok(top)
            }
            Err(mistake) => {
                // What was read so far belongs to nothing.
                self.things.retain(|id, _| id.0 < before);
                self.lists.retain(|id, _| id.0 < before);
                self.next = before;
                Err(mistake)
            }
        }
    }

    /// Reads things that are in no list yet, and returns the comments behind them too.
    pub(crate) fn read_loose(
        &mut self,
        text: &str,
        limits: Limits,
    ) -> Result<(Vec<ThingId>, Text), Mistake> {
        let list = self.read_list(text, limits)?;
        let things: Vec<ThingId> = self.children(list).collect();
        for id in &things {
            if let Some(thing) = self.things.get_mut(id) {
                (thing.list, thing.before, thing.after) = (None, None, None);
            }
        }
        let list = self.lists.remove(&list).unwrap_or_default();
        Ok((things, list.tail))
    }

    /// Makes a thing that is in no list yet.
    pub(crate) fn new_thing(&mut self, frame: Frame, parts: Vec<Part>) -> ThingId {
        let id = ThingId(self.new_number());
        let thing = Thing {
            frame,
            parts,
            ..Thing::default()
        };
        self.things.insert(id, thing);
        id
    }
}
