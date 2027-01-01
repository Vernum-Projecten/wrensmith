// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What stands in the file and is not in the view.

use std::collections::BTreeSet;

use wrensmith_bsn::PartKind;
use wrensmith_link::Trouble;
use wrensmith_link::message::{Reason, ReasonCode};
use wrensmith_loader::TooLarge;
use wrensmith_loader::host::{LoadedScene, Why};
use wrensmith_scene::ThingView;

/// The most names in one message to the user.
const MOST_NAMES: usize = 10;

/// What stands in the file and is not in the view.
#[derive(Clone, Debug, Default)]
pub(super) struct LeftOut {
    pub(super) unknown: BTreeSet<String>,
    pub(super) no_components: BTreeSet<String>,
    pub(super) templates: BTreeSet<String>,
    pub(super) scenes: BTreeSet<String>,
    /// The relationships that the view shows as `Children`.
    pub(super) relationships: BTreeSet<String>,
    /// The values that do not fit.
    pub(super) misfits: BTreeSet<String>,
    /// The other scenes with which this one gets too deep.
    too_deep: BTreeSet<String>,
    /// Those with which it gets too large.
    too_large: BTreeSet<String>,
}

impl LeftOut {
    /// Adds what is left out of another scene that a thing starts from.
    pub(super) fn add_scene(&mut self, scene: &LoadedScene) {
        for left_out in scene.left_out() {
            let name = left_out.what.clone();
            match &left_out.why {
                Why::UnknownType | Why::Feature(_) => drop(self.unknown.insert(name)),
                Why::NoComponent | Why::OfTheGame => drop(self.no_components.insert(name)),
                Why::Template => drop(self.templates.insert(name)),
                Why::Scene(_) => drop(self.scenes.insert(name)),
                // The engine has every loader of Bevy, and tells of other files itself.
                Why::NoLoader => {}
                Why::Relationship(_) => drop(self.relationships.insert(name)),
                why => {
                    let (file, line) = (&left_out.file, left_out.line);
                    self.misfits.insert(format!("{file}, line {line}: {why}"));
                }
            }
        }
    }

    /// Adds the other scene of a thing, which goes over a limit.
    pub(super) fn add_limit(&mut self, thing: &ThingView<'_>, limit: TooLarge) {
        let scenes = match limit {
            TooLarge::Depth(_) => &mut self.too_deep,
            _ => &mut self.too_large,
        };
        scenes.extend(thing.parts().filter_map(|part| match part.read()?.kind {
            PartKind::Scene { file, .. } => Some(file.into_owned()),
            _ => None,
        }));
    }

    /// Adds what was found, and returns what is new in it.
    pub(super) fn add(&mut self, found: Self) -> Self {
        fn add(known: &mut BTreeSet<String>, found: BTreeSet<String>) -> BTreeSet<String> {
            let new = found.into_iter().filter(|name| known.insert(name.clone()));
            new.collect()
        }
        Self {
            unknown: add(&mut self.unknown, found.unknown),
            no_components: add(&mut self.no_components, found.no_components),
            templates: add(&mut self.templates, found.templates),
            scenes: add(&mut self.scenes, found.scenes),
            relationships: add(&mut self.relationships, found.relationships),
            misfits: add(&mut self.misfits, found.misfits),
            too_deep: add(&mut self.too_deep, found.too_deep),
            too_large: add(&mut self.too_large, found.too_large),
        }
    }

    pub(super) fn explain(&self) -> Vec<Trouble> {
        let unknown = tell_names(ReasonCode::UnknownComponents, &self.unknown, |names| {
            format!(
                "The view leaves these parts out, because the engine does not know them: {names}. \
                 They stay in the file."
            )
        });
        let no_components = tell_names(ReasonCode::NotComponents, &self.no_components, |names| {
            format!(
                "The view leaves these parts out, because they are no components of a thing: \
                 {names}. They stay in the file."
            )
        });
        let templates = tell_names(ReasonCode::Templates, &self.templates, |names| {
            format!(
                "The view leaves out what these templates make: {names}. They stay in the file."
            )
        });
        let scenes = tell_names(ReasonCode::OtherScenes, &self.scenes, |names| {
            format!(
                "The view leaves out what comes from these other scenes: {names}. It stays in the \
                 file."
            )
        });
        let relationships = tell_names(
            ReasonCode::OwnRelationships,
            &self.relationships,
            |names| {
                format!(
                    "The game says what these lists of things mean: {names}. In the view, the things \
                 in them stand at their own place."
                )
            },
        );
        let misfits = self.misfits.iter().map(|misfit| {
            let text = format!("The view leaves out a value. {misfit}. It stays in the file.");
            Trouble::new(ReasonCode::ValueRefused, text).with(misfit)
        });
        let too_deep = tell_names(ReasonCode::OtherSceneTooDeep, &self.too_deep, |names| {
            format!(
                "The view leaves out these other scenes: {names}. With them, too many things stand \
                 inside each other, and the game cannot load this scene."
            )
        });
        let too_large = tell_names(ReasonCode::OtherSceneTooLarge, &self.too_large, |names| {
            format!(
                "The view leaves out these other scenes: {names}. With them, this scene gets too \
                 large, and the game cannot load it."
            )
        });
        [
            unknown,
            no_components,
            templates,
            scenes,
            relationships,
            too_deep,
            too_large,
        ]
        .into_iter()
        .flatten()
        .chain(misfits)
        .collect()
    }
}

fn tell_names(
    code: ReasonCode,
    names: &BTreeSet<String>,
    text: impl FnOnce(&str) -> String,
) -> Option<Trouble> {
    let first: Vec<&str> = names.iter().map(String::as_str).take(MOST_NAMES).collect();
    let more = names.len().saturating_sub(first.len());
    let list = match more {
        _ if first.is_empty() => return None,
        0 => first.join(", "),
        more => format!("{} and {more} more", first.join(", ")),
    };
    let mut reason = first.into_iter().fold(Reason::new(code), Reason::with);
    reason.more = u32::try_from(more).unwrap_or(u32::MAX);
    Some(Trouble::because(reason, text(&list)))
}
