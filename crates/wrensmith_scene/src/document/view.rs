// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Looking at a scene. The texts come from the project, so from somebody else.

use wrensmith_bsn::{Limits, PartKind, ValueKind, read_part};
use wrensmith_project::Foreign;

use super::tree::{Kind, ListId, Part, Thing, ThingId, Tree};

/// The names that the type for names has in Bevy.
const NAMES: [&str; 4] = [
    "bevy_ecs::name::Name",
    "Name",
    "bevy::ecs::name::Name",
    "bevy::prelude::Name",
];

/// A thing of the scene.
#[derive(Clone, Copy, Debug)]
pub struct ThingView<'a> {
    tree: &'a Tree,
    id: ThingId,
    thing: &'a Thing,
}

impl<'a> ThingView<'a> {
    pub(crate) fn new(tree: &'a Tree, id: ThingId) -> Option<Self> {
        let thing = tree.things.get(&id)?;
        Some(Self { tree, id, thing })
    }

    /// Returns its identity.
    #[must_use]
    pub const fn id(&self) -> ThingId {
        self.id
    }

    /// Returns the name that the game gives it. It stands behind `#` or in the component `Name`,
    /// and the last one counts.
    #[must_use]
    pub fn name(&self) -> Option<Foreign<String>> {
        let mut parts = self.thing.parts.iter().rev();
        parts.find_map(name_in).map(Foreign::from)
    }

    /// Returns its name, components, templates and other scenes, in the order of the file.
    ///
    /// A later part goes over an earlier one with the same key.
    pub fn parts(&self) -> impl Iterator<Item = PartView<'a>> + use<'a> {
        let parts = self.thing.parts.iter();
        parts
            .filter(|part| part.list().is_none())
            .map(|part| PartView { part })
    }

    /// Returns its lists of other things, such as `Children`.
    pub fn lists(&self) -> impl Iterator<Item = ListView<'a>> + use<'a> {
        let tree = self.tree;
        self.thing.parts.iter().filter_map(move |part| {
            let list = part.list()?;
            Some(ListView { tree, part, list })
        })
    }

    /// Returns the thing that this one is in, and by which relationship. Nothing at the top.
    #[must_use]
    pub fn owner(&self) -> Option<(ThingId, Foreign<String>)> {
        let owner = self.tree.owner(self.id)?;
        let parts = &self.tree.things.get(&owner)?.parts;
        let part = parts.iter().find(|part| part.list() == self.thing.list)?;
        Some((owner, part.key().into()))
    }

    /// Returns the thing before it in the same list.
    #[must_use]
    pub const fn before(&self) -> Option<ThingId> {
        self.thing.before
    }

    /// Returns the thing behind it in the same list.
    #[must_use]
    pub const fn after(&self) -> Option<ThingId> {
        self.thing.after
    }
}

/// Reads the name from a part, when it gives one.
pub(crate) fn name_in(part: &Part) -> Option<String> {
    match part.kind {
        Kind::Name => part.core().strip_prefix('#').map(|name| {
            // Space can stand between the two.
            let parsed = read_part(part.core(), Limits::default());
            match parsed.map(|part| part.kind) {
                Ok(PartKind::Name(name)) => name.to_owned(),
                _ => name.to_owned(),
            }
        }),
        Kind::Component if is_name_part(part) => {
            let part = read_part(part.core(), Limits::default()).ok()?;
            let PartKind::Component { fields, .. } = part.kind else {
                return None;
            };
            let wrensmith_bsn::Fields::Listed { values, .. } = fields else {
                return None;
            };
            match &values.first()?.value.kind {
                ValueKind::Text(name) => Some(name.clone().into_owned()),
                _ => None,
            }
        }
        _ => None,
    }
}

/// Whether a part is the component of Bevy for names.
pub(crate) fn is_name_part(part: &Part) -> bool {
    matches!(part.kind, Kind::Component)
        && part.core().contains("Name")
        && NAMES.contains(&part.key().as_str())
}

/// A part of a thing.
#[derive(Clone, Copy, Debug)]
pub struct PartView<'a> {
    part: &'a Part,
}

impl<'a> PartView<'a> {
    /// Returns what it is called, for commands and for [`PartsChanged`](crate::PartsChanged).
    ///
    /// It is the type as it is written, such as `village::House`, with `@` or `~` before a
    /// template. A name has `#`, and another scene its mark and its file in quotes.
    #[must_use]
    pub fn key(&self) -> Foreign<String> {
        self.part.key().into()
    }

    /// Whether it gives the thing its name, behind `#` or as `Name("Door")`.
    #[must_use]
    pub fn is_name(&self) -> bool {
        name_in(self.part).is_some()
    }

    /// Whether the thing starts from another scene with it.
    #[must_use]
    pub fn is_other_scene(&self) -> bool {
        is_other_scene(&self.part.key())
    }

    /// Returns the part as it is written, without its comments.
    #[must_use]
    pub fn text(&self) -> Foreign<String> {
        self.part.core().into()
    }

    /// Reads its values. The numbers in it are places in [`PartView::text`].
    #[must_use]
    pub fn read(&self) -> Option<wrensmith_bsn::Part<'a>> {
        // NOTE: no specification governs this: our own design; the text was read before, so
        // there is always an answer, and a caller needs no error for it.
        read_part(self.part.core(), Limits::default()).ok()
    }
}

/// Whether the key of a part is another scene, such as `:"tree.bsn"`. A template can begin with `@` too.
#[must_use]
pub fn is_other_scene(key: &str) -> bool {
    let mut letters = key.chars();
    matches!(letters.next(), Some(':' | '@')) && letters.next() == Some('"')
}

/// A list of things that belong to another thing.
#[derive(Clone, Copy, Debug)]
pub struct ListView<'a> {
    tree: &'a Tree,
    part: &'a Part,
    list: ListId,
}

impl<'a> ListView<'a> {
    /// Returns the type of the relationship, such as `Children`.
    #[must_use]
    pub fn relationship(&self) -> Foreign<String> {
        self.part.key().into()
    }

    /// Returns the things in it, in the order of the file.
    pub fn things(&self) -> impl Iterator<Item = ThingView<'a>> + use<'a> {
        let tree = self.tree;
        let things = tree.children(self.list);
        things.filter_map(move |thing| ThingView::new(tree, thing))
    }
}
