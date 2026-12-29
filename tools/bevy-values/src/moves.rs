// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What changed between two versions of Bevy, and the rules that move a project along.

use serde::Deserialize;

use crate::snapshot::{Kind, Snapshot};

/// The rules in `data/bevy/moves/<version>.toml`.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Moves {
    /// A type with a new name.
    pub renamed: Vec<Renamed>,
    /// A field or a choice with a new name.
    pub field: Vec<Moved>,
    /// Something that is not there any more.
    pub gone: Vec<About>,
    /// A value of another type or with another meaning.
    pub changed: Vec<About>,
    /// Another start value, so a scene that never set it looks different.
    pub start: Vec<About>,
}

/// A type with a new name.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Renamed {
    /// The full old name.
    pub old: String,
    /// The full new name.
    pub new: String,
}

/// A field with a new name.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Moved {
    /// The new name of the type.
    #[serde(rename = "type")]
    pub ty: String,
    /// The old field.
    pub old: String,
    /// The new field.
    pub new: String,
}

/// A change that a person has to know about.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct About {
    /// The new name of the type.
    #[serde(rename = "type")]
    pub ty: String,
    /// The field or choice. Without it, the whole type.
    #[serde(default)]
    pub field: Option<String>,
    /// What a person reads about it.
    pub say: String,
}

impl Moves {
    /// Moves the old version along. What still differs after this has no rule.
    pub fn apply(&self, old: &mut Snapshot, new: &Snapshot) {
        for rule in &self.renamed {
            if let Some(kind) = old.types.remove(&rule.old) {
                old.types.insert(rule.new.clone(), kind);
            }
            for kind in old.types.values_mut() {
                for field in kind.fields.values_mut() {
                    field.ty = replace_name(&field.ty, &rule.old, &rule.new);
                }
            }
        }
        for rule in &self.field {
            if let Some(kind) = old.types.get_mut(&rule.ty) {
                rename_in(kind, &rule.old, &rule.new);
            }
        }
        for rule in &self.gone {
            match &rule.field {
                None => drop(old.types.remove(&rule.ty)),
                Some(field) => {
                    if let Some(kind) = old.types.get_mut(&rule.ty) {
                        let inside = format!("{field}.");
                        kind.choices.retain(|it| it != field);
                        kind.fields
                            .retain(|it, _| it != field && !it.starts_with(&inside));
                    }
                }
            }
        }
        for rule in self.changed.iter().chain(&self.start) {
            let (Some(old), Some(new)) = (old.types.get_mut(&rule.ty), new.types.get(&rule.ty))
            else {
                continue;
            };
            match &rule.field {
                None => new.kind.clone_into(&mut old.kind),
                Some(field) => {
                    if let (Some(old), Some(new)) =
                        (old.fields.get_mut(field), new.fields.get(field))
                    {
                        new.ty.clone_into(&mut old.ty);
                        old.start.clone_from(&new.start);
                    }
                }
            }
        }
    }
}

/// Replaces a full name, also inside `Vec<...>`, and leaves longer names alone.
fn replace_name(ty: &str, old: &str, new: &str) -> String {
    let part_of_name = |it: char| it.is_alphanumeric() || it == '_' || it == ':';
    let mut out = String::new();
    let mut rest = ty;
    while let Some((before, after)) = rest.split_once(old) {
        out.push_str(before);
        let alone = !before.ends_with(part_of_name) && !after.starts_with(part_of_name);
        out.push_str(if alone { new } else { old });
        rest = after;
    }
    out + rest
}

fn rename_in(kind: &mut Kind, old: &str, new: &str) {
    for choice in &mut kind.choices {
        if choice == old {
            new.clone_into(choice);
        }
    }
    let inside = format!("{old}.");
    let names: Vec<String> = kind
        .fields
        .keys()
        .filter(|it| *it == old || it.starts_with(&inside))
        .cloned()
        .collect();
    for name in names {
        if let Some(field) = kind.fields.remove(&name) {
            kind.fields.insert(name.replacen(old, new, 1), field);
        }
    }
}

/// Lists what was removed or means something else. New things break no project.
#[must_use]
pub fn breaks(old: &Snapshot, new: &Snapshot) -> Vec<String> {
    let mut out = Vec::new();
    for (ty, was) in &old.types {
        let Some(is) = new.types.get(ty) else {
            out.push(format!("gone: {ty}"));
            continue;
        };
        if was.kind != is.kind {
            out.push(format!("was {}, is {}: {ty}", was.kind, is.kind));
        }
        for choice in was.choices.iter().filter(|it| !is.choices.contains(it)) {
            out.push(format!("choice gone: {ty}, {choice}"));
        }
        for (name, field) in &was.fields {
            match is.fields.get(name) {
                None => out.push(format!("value gone: {ty}, {name}")),
                Some(now) if now.ty != field.ty => {
                    out.push(format!(
                        "other type: {ty}, {name}, {} to {}",
                        field.ty, now.ty
                    ));
                }
                Some(now) if now.start != field.start => out.push(format!(
                    "other start value: {ty}, {name}, {} to {}",
                    field.start.as_deref().unwrap_or("none"),
                    now.start.as_deref().unwrap_or("none")
                )),
                Some(_) => {}
            }
        }
    }
    out
}

/// Lists what is new, for our own list and for what people read about a version.
#[must_use]
pub fn news(old: &Snapshot, new: &Snapshot) -> Vec<String> {
    let mut out = Vec::new();
    for (ty, is) in &new.types {
        match old.types.get(ty) {
            None if !is.role.is_empty() => out.push(format!("new {}: {ty}", is.role)),
            None => {}
            Some(was) => {
                let new = is.fields.keys().filter(|it| !was.fields.contains_key(*it));
                out.extend(new.map(|name| format!("new value: {ty}, {name}")));
            }
        }
    }
    let unlisted = new.unlisted.difference(&old.unlisted);
    out.extend(unlisted.map(|name| format!("new, and Bevy does not list it: {name}")));
    out
}

#[cfg(test)]
mod tests {
    use super::{Moves, breaks, news};
    use crate::snapshot::Snapshot;

    fn bevy(json: &str) -> Snapshot {
        serde_json::from_str(json).unwrap()
    }

    fn old() -> Snapshot {
        bevy(
            r#"{"bevy": "1", "unlisted": [], "types": {
            "a::Lamp": {"kind": "struct", "role": "component", "fields": {
                "power": {"type": "f32", "start": "10"},
                "look": {"type": "Option<a::Look>"},
                "far": {"type": "a::LampFar"}}},
            "a::LampFar": {"kind": "opaque"},
            "a::Look": {"kind": "enum", "choices": ["Soft", "Hard"], "fields": {
                "Soft.0": {"type": "f32"}}},
            "a::Old": {"kind": "struct", "role": "component"}}}"#,
        )
    }

    fn new() -> Snapshot {
        bevy(
            r#"{"bevy": "2", "unlisted": ["a::Fresh"], "types": {
            "b::Light": {"kind": "struct", "role": "component", "fields": {
                "lumen": {"type": "f32", "start": "800"},
                "look": {"type": "Option<a::Look>"},
                "far": {"type": "a::LampFar"},
                "on": {"type": "bool"}}},
            "a::LampFar": {"kind": "opaque"},
            "a::Look": {"kind": "enum", "choices": ["Smooth", "Hard"], "fields": {
                "Smooth.0": {"type": "f32"}}}}}"#,
        )
    }

    #[test]
    fn says_what_breaks_without_rules() {
        let found = breaks(&old(), &new());
        assert_eq!(
            found,
            [
                "gone: a::Lamp",
                "choice gone: a::Look, Soft",
                "value gone: a::Look, Soft.0",
                "gone: a::Old",
            ]
        );
    }

    #[test]
    fn nothing_is_left_when_every_change_has_a_rule() {
        let rules: Moves = toml::from_str(
            r#"
            [[renamed]]
            old = "a::Lamp"
            new = "b::Light"
            [[field]]
            type = "b::Light"
            old = "power"
            new = "lumen"
            [[field]]
            type = "a::Look"
            old = "Soft"
            new = "Smooth"
            [[start]]
            type = "b::Light"
            field = "lumen"
            say = "A new lamp is brighter."
            [[gone]]
            type = "a::Old"
            say = "It did nothing."
            "#,
        )
        .unwrap();
        let mut moved = old();
        rules.apply(&mut moved, &new());
        assert_eq!(breaks(&moved, &new()), [""; 0]);
        assert_eq!(
            news(&moved, &new()),
            [
                "new value: b::Light, on",
                "new, and Bevy does not list it: a::Fresh"
            ]
        );
    }

    #[test]
    fn a_rule_with_a_wrong_name_is_refused() {
        let wrong = "[[renamed]]\nold = \"a\"\nnwe = \"b\"";
        assert!(toml::from_str::<Moves>(wrong).is_err());
    }
}
