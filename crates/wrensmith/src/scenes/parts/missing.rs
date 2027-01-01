// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a part needs on its thing, and what the app can add with it.

use gpui_kit::SharedString;
use wrensmith_link::message::{SceneEdit, SceneText, ThingNumber};
use wrensmith_scene::misplaced_in_file;

use super::{Target, has};
use crate::bevy_names::{self, MATERIAL, MESH};
use crate::language::Text;
use crate::scenes::add as things;

/// Why a part does nothing on some of the things that get it.
pub(super) struct Missing {
    /// What the part belongs on, such as "a lamp".
    on: &'static str,
    /// How many things get the part, and how many of them are something else.
    counts: [usize; 2],
    /// The parts that are missing, in the order in which they come, each with the things that lack it.
    parts: Vec<(&'static str, Vec<ThingNumber>)>,
}

impl Missing {
    /// Looks at the things that get a part, each with the parts that stand in the file.
    pub(super) fn of<'t>(
        kind: &str,
        things: impl IntoIterator<Item = (ThingNumber, &'t [SceneText])>,
    ) -> Option<Self> {
        let (mut on, mut counts) = ("", [0, 0]);
        let mut parts: Vec<(&'static str, Vec<ThingNumber>)> = Vec::new();
        for (thing, has) in things {
            counts[0] += 1;
            let has: Vec<_> = has.iter().map(SceneText::as_str).collect();
            let Some(wrong) = misplaced_in_file(kind, &has) else {
                continue;
            };
            counts[1] += 1;
            on = wrong.on;
            for part in wrong.missing {
                match parts.iter_mut().find(|(known, _)| *known == part) {
                    Some((_, all)) => all.push(thing),
                    None => parts.push((part, vec![thing])),
                }
            }
        }
        (!parts.is_empty()).then_some(Self { on, counts, parts })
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

    /// Returns our names of what is missing.
    pub(super) fn names(&self) -> String {
        let names = self.parts.iter().map(|(part, _)| {
            bevy_names::part(part).map_or_else(|| bevy_names::short(part), |it| &it.name)
        });
        names.collect::<Vec<_>>().join(", ")
    }

    /// Whether the app can add all of it, without a question of its own.
    pub(super) fn can_come(&self, target: &Target) -> bool {
        self.parts.iter().all(|(kind, _)| {
            let is_plain = bevy_names::part(kind).is_some_and(|part| {
                part.to_choose().is_empty()
                    && part.before.is_none()
                    && part.code.is_empty()
                    && part.computer().is_none()
                    && !part.needs_more()
            });
            is_plain && target.can_read(kind) == Some(true)
        })
    }

    /// Whether a shape is missing, which comes from the file with our shapes.
    pub(super) fn needs_shapes(&self) -> bool {
        self.parts.iter().any(|(part, _)| *part == MESH)
    }

    /// Returns the edits that add it. A shape is a cube, because an empty one shows nothing.
    pub(super) fn edits(&self, kind: &str, target: &Target) -> Vec<SceneEdit> {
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
            let bare = target.things.iter().filter(|one| !has(one, MATERIAL));
            let bare = bare.map(|one| one.thing).filter(|it| lack.contains(it));
            let bare: Vec<_> = bare.collect();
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
