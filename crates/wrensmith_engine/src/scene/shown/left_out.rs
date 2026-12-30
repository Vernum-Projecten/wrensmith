// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What stands in the file and is not in the view.

use std::collections::BTreeSet;

use wrensmith_link::message::{Reason, ReasonCode};

use crate::trouble::Trouble;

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
}

impl LeftOut {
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
        let relationships = tell_names(ReasonCode::ShownAsChildren, &self.relationships, |names| {
            format!(
                "The view shows these relationships as if they were `Children`: {names}. They \
                     stay in the file."
            )
        });
        let misfits = self.misfits.iter().map(|misfit| {
            let text = format!("The view leaves out a value. {misfit}. It stays in the file.");
            Trouble::new(ReasonCode::ValueRefused, text).with(misfit)
        });
        [unknown, no_components, templates, scenes, relationships]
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
