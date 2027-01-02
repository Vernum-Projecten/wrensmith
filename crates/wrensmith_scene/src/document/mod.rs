// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A scene as a document: every byte of its file, and a tree over it.

mod build;
mod change;
mod known;
mod says;
mod tree;
mod view;
mod weight;

use std::collections::{BTreeMap, BTreeSet};

use wrensmith_bsn::{Limits, Mistake, NotYet, NotYetFound, PartKind, not_yet, quote};

pub use change::{Broken, Changes, PartsChanged};
pub use says::{is_common, says_what_it_is, short_kind};
pub use tree::ThingId;
pub use view::{ListView, PartView, ThingView, is_other_scene};

pub(crate) use change::{Change, Held, Seen, Touched};
pub(crate) use known::{Numbers, pointers, pointers_in};
pub(crate) use tree::{Frame, Kind, List, ListId, Listed, Part, Thing, Tree, key_of};
pub(crate) use view::{is_name_part, name_in};
#[cfg(feature = "saving")]
pub(crate) use weight::Weight;

use crate::command::Edit;
use crate::text::reindent;

/// A scene that can be shown and written, and that only commands change.
///
/// Written without a change, it is the file that was read, byte for byte.
///
/// ```
/// use wrensmith_scene::Document;
///
/// let file = "#Door // the front one\nTransform { x: 0x10 }\n";
/// let scene = Document::read(file)?;
/// assert_eq!(scene.write(), file);
/// # Ok::<(), wrensmith_scene::Mistake>(())
/// ```
#[derive(Debug)]
pub struct Document {
    pub(crate) tree: Tree,
}

impl Document {
    /// Reads the text of a scene.
    ///
    /// # Errors
    ///
    /// Returns the first mistake with its line. A scene that asks for too much is one too.
    pub fn read(text: &str) -> Result<Self, Mistake> {
        let tree = Tree::read(text, Limits::default())?;
        Ok(Self { tree })
    }

    /// Returns the text of the whole file.
    #[must_use]
    pub fn write(&self) -> String {
        self.tree.write()
    }

    /// Returns the things that are in no other thing, in the order of the file.
    pub fn things(&self) -> impl Iterator<Item = ThingView<'_>> {
        let things = self.tree.children(self.tree.top);
        things.filter_map(|thing| self.thing(thing))
    }

    /// Returns every thing, in the order of the file.
    #[must_use]
    pub fn all_things(&self) -> Vec<ThingId> {
        self.tree.all_of(self.tree.top)
    }

    /// Returns how many things there are, without looking at each one.
    #[must_use]
    pub const fn count(&self) -> usize {
        self.tree.weight.things
    }

    /// Finds a thing, unless it is gone or was never there.
    #[must_use]
    pub fn thing(&self, thing: ThingId) -> Option<ThingView<'_>> {
        let is_here = self.tree.is_here(thing);
        ThingView::new(&self.tree, thing).filter(|_| is_here)
    }

    /// Returns the files of the other scenes that things start from, such as `:"tree.bsn"`, as they are written.
    #[must_use]
    pub fn other_scenes(&self) -> BTreeSet<String> {
        let things = self.all_things();
        let things = things.into_iter().filter_map(|thing| self.thing(thing));
        let files = things.flat_map(|thing| {
            thing.parts().filter_map(|part| match part.read()?.kind {
                PartKind::Scene { file, .. } => Some(file.into_owned()),
                _ => None,
            })
        });
        files.collect()
    }

    /// Returns the edits that let things start from a scene with another name. `new` gives the new name of a file, or
    /// nothing for one that keeps its name.
    #[must_use]
    pub fn with_new_names(&self, new: impl Fn(&str) -> Option<String>) -> Vec<Edit> {
        let things = self.all_things();
        let things = things.into_iter().filter_map(|thing| self.thing(thing));
        let edits = things.flat_map(|thing| {
            let of = thing.id();
            let edits = thing.parts().filter_map(|part| match part.read()?.kind {
                PartKind::Scene { cached, file } => {
                    let sign = if cached { ':' } else { '@' };
                    Some(Edit::ReplacePart {
                        things: vec![of],
                        part: part.key().raw().clone(),
                        new: format!("{sign}{}", quote(&new(&file)?)),
                    })
                }
                _ => None,
            });
            edits.collect::<Vec<_>>()
        });
        edits.collect()
    }

    /// Finds what the reader of Bevy 0.21 refuses in this scene, with the lines.
    ///
    /// # Errors
    ///
    /// Returns a mistake when the text is no scene, which an open document never is.
    pub fn not_yet(&self) -> Result<BTreeMap<NotYet, NotYetFound>, Mistake> {
        not_yet(&self.write(), Limits::default())
    }

    /// Returns the text of things, to put them somewhere else.
    ///
    /// They come in the order of the file. One that is inside another of them comes with it.
    #[must_use]
    pub fn copy(&self, things: &[ThingId]) -> String {
        let things = self.tree.in_order(things);
        let texts = things.iter().map(|thing| self.tree.copy(*thing));
        let between = format!("{0}--{0}", self.tree.newline);
        texts.collect::<Vec<_>>().join(&between)
    }
}

impl Tree {
    /// Leaves out the things that are inside another one of them, and puts the others in the
    /// order of the file.
    pub(crate) fn in_order(&self, things: &[ThingId]) -> Vec<ThingId> {
        let asked: std::collections::BTreeSet<ThingId> = things.iter().copied().collect();
        let is_inside = |thing: ThingId| {
            let above = std::iter::successors(self.owner(thing), |owner| self.owner(*owner));
            above.into_iter().any(|owner| asked.contains(&owner))
        };
        let is_here = |thing: &ThingId| self.is_here(*thing) && !is_inside(*thing);
        let mut found: Vec<ThingId> = asked.iter().copied().filter(is_here).collect();
        if found.len() > 1 {
            let places = self.all_of(self.top).into_iter().enumerate();
            let places: BTreeMap<ThingId, usize> =
                places.map(|(place, thing)| (thing, place)).collect();
            found.sort_by_key(|thing| places.get(thing).copied());
        }
        found
    }

    /// Writes a thing as if it stood at the start of a line.
    pub(crate) fn copy(&self, id: ThingId) -> String {
        let Some(thing) = self.things.get(&id) else {
            return String::new();
        };
        let mut text = String::new();
        self.write_thing(thing, &mut text);
        if thing.parts.is_empty() {
            text.push_str("--");
        }
        reindent(&text, &self.indent_of(id), "", self.newline)
    }
}
