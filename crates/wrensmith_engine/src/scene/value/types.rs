// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use bevy::reflect::{TypeRegistration, TypeRegistry};

/// Finds a type, or the type that this is a choice of, with the name of the choice.
pub(in crate::scene) fn find_type<'a, 'b>(
    registry: &'a TypeRegistry,
    name: &'b str,
) -> Option<(&'a TypeRegistration, Option<&'b str>)> {
    if let Some(kind) = registry.get_with_type_path(name) {
        return Some((kind, None));
    }
    let (owner, choice) = split(name);
    Some((registry.get_with_type_path(owner?)?, Some(choice)))
}

/// Divides a name before its last word. That word is a choice when the type has choices.
pub(in crate::scene) fn split(name: &str) -> (Option<&str>, &str) {
    // In `A<b::C>` the last word stands in the type of another one.
    if name.ends_with('>') {
        return (None, name);
    }
    name.rsplit_once("::")
        .map_or((None, name), |(owner, choice)| (Some(owner), choice))
}
