// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a part needs on its thing, and what the app can add with it.

use gpui_kit::SharedString;
use wrensmith_link::message::{SceneEdit, SceneText, ThingNumber};
use wrensmith_scene::{lacking, misplaced};

use super::Target;
use super::chosen::{Alike, Chosen};
use crate::bevy_names::{self, MATERIAL, MESH};
use crate::language::Text;
use crate::scenes::add as things;

const FLAT_SHAPE: &str = "bevy_mesh::components::Mesh2d";

/// These show nothing as they come, and a mark that goes away then would say that all is well.
const EMPTY: [&str; 4] = [
    FLAT_SHAPE,
    "bevy_mesh::skinning::SkinnedMesh",
    "bevy_sprite::text2d::Text2d",
    "bevy_ui::widget::text::Text",
];

/// Why a part does nothing on some of the things that get it.
pub(super) struct Missing {
    /// What the part belongs on, such as "a lamp".
    on: &'static str,
    /// How many things get the part, and how many of them are something else.
    counts: [usize; 2],
    /// The parts that are missing, in the order in which they come, each with the things that lack it.
    parts: Vec<(&'static str, Vec<ThingNumber>)>,
    /// Whether a flat shape is as good as one with depth.
    takes_flat: bool,
}

impl Missing {
    /// Looks at the things that get a part. Those with the same parts come together.
    pub(super) fn of<'a>(
        kind: &'a str,
        sets: impl IntoIterator<Item = (Vec<ThingNumber>, &'a Alike)>,
    ) -> Option<Self> {
        let (mut on, mut counts) = ("", [0, 0]);
        let mut parts: Vec<(&'static str, Vec<ThingNumber>)> = Vec::new();
        for (things, set) in sets {
            counts[0] += things.len();
            // What the part brings along itself is not missing.
            let has = set.parts.iter().map(SceneText::as_str).chain([kind]);
            let has: Vec<_> = has.collect();
            let wrong = misplaced(kind, &has).filter(|_| !set.is_inside);
            let Some(wrong) = wrong else {
                continue;
            };
            counts[1] += things.len();
            on = wrong.on;
            for part in wrong.missing {
                match parts.iter_mut().find(|(known, _)| *known == part) {
                    Some((_, all)) => all.extend(&things),
                    None => parts.push((part, things.clone())),
                }
            }
        }
        let with_flat = lacking(kind, &[kind, FLAT_SHAPE]);
        let takes_flat = with_flat.is_none_or(|it| !it.missing.contains(&MESH));
        (!parts.is_empty()).then_some(Self {
            on,
            counts,
            parts,
            takes_flat,
        })
    }

    /// Says what the part belongs on.
    pub(super) fn says(&self) -> SharedString {
        let [all, others] = self.counts;
        if all == 1 {
            return Text::new("add_component.belongs_on").with(&[("thing", self.on)]);
        }
        let count = u64::try_from(others).unwrap_or(u64::MAX);
        Text::new("add_component.belongs_on_others").count(count, &[("thing", self.on)])
    }

    /// Returns our names of what comes, or of what a person can add first.
    pub(super) fn names(&self, target: &Target) -> Option<String> {
        let comes = self.can_come(target);
        let parts = self.parts.iter().map(|(part, _)| match *part {
            MESH if self.takes_flat && target.chosen.is_flat => FLAT_SHAPE,
            part => part,
        });
        let parts = parts.filter(|part| comes || target.can_add(part));
        let names = parts.map(|part| match bevy_names::part(part) {
            _ if comes && part == MESH => Text::new("add_component.ask.cube").into(),
            Some(known) => SharedString::from(known.name.clone()),
            None => bevy_names::short(part).into(),
        });
        let names: Vec<_> = names.collect();
        (!names.is_empty()).then(|| names.join(", "))
    }

    /// Whether the app can add all of it, without a question of its own, and a person then sees what it is for.
    pub(super) fn can_come(&self, target: &Target) -> bool {
        self.parts.iter().all(|(kind, _)| {
            let is_plain = bevy_names::part(kind).is_some_and(|part| {
                part.to_choose().is_empty()
                    && part.before.is_none()
                    && part.code.is_empty()
                    && part.computer().is_none()
                    && !part.needs_more()
            });
            // Our shapes have depth, and a flat scene shows none of them.
            let is_empty = EMPTY.contains(kind) || (*kind == MESH && target.chosen.is_flat);
            is_plain && !is_empty && target.can_read(kind) == Some(true)
        })
    }

    /// Whether a shape is missing, which comes from the file with our shapes.
    pub(super) fn needs_shapes(&self) -> bool {
        self.parts.iter().any(|(part, _)| *part == MESH)
    }

    /// Returns the edits that add it. A shape is a cube, because an empty one shows nothing.
    pub(super) fn edits(&self, kind: &str, chosen: &Chosen) -> Vec<SceneEdit> {
        let mut edits = Vec::new();
        for (part, lack) in &self.parts {
            if *part != MESH {
                edits.push(SceneEdit::AddPart {
                    things: lack.clone(),
                    part: (*part).into(),
                });
                continue;
            }
            edits.push(SceneEdit::AddPart {
                things: lack.clone(),
                part: things::cube().into(),
            });
            let bare = chosen.without(MATERIAL, lack);
            if kind != MATERIAL && !bare.is_empty() {
                edits.push(SceneEdit::AddPart {
                    things: bare,
                    part: things::material().into(),
                });
            }
        }
        edits
    }
}
