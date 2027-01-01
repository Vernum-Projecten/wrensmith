// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What changed between two versions of Bevy, and the rules that move a project along.

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;

use crate::snapshot::{Snapshot, in_crate};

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
    /// The field or choice, `brings a::B` for what it brings along, or `needs c` for a feature. Without it,
    /// the whole type.
    #[serde(default)]
    pub field: Option<String>,
    /// What a person reads about it.
    pub say: String,
}

/// What a rule has to be about to settle a change.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Sort {
    Gone,
    Changed,
    Start,
}

/// One change that can break a project.
#[derive(Debug)]
pub struct Break {
    sort: Sort,
    ty: String,
    field: Option<String>,
    text: String,
}

impl std::fmt::Display for Break {
    fn fmt(&self, to: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(to, "{}: {}", self.text, self.ty)?;
        self.field.iter().try_for_each(|it| write!(to, ", {it}"))
    }
}

impl Break {
    fn is_settled_by(&self, sort: Sort, rule: &About) -> bool {
        let field = match (&self.field, &rule.field) {
            (Some(is), Some(of)) => {
                let inside = is.strip_prefix(of.as_str());
                is == of || sort == Sort::Gone && inside.is_some_and(|it| it.starts_with('.'))
            }
            (is, of) => is == of,
        };
        self.sort == sort && self.ty == rule.ty && field
    }
}

impl Moves {
    /// Lists what still needs a rule, and each rule that does nothing.
    #[must_use]
    pub fn left(&self, mut old: Snapshot, new: &Snapshot) -> Vec<String> {
        let mut out = self.rename(&mut old, new);
        let mut open = breaks(&old, new);
        let rules = [
            (Sort::Gone, &self.gone),
            (Sort::Changed, &self.changed),
            (Sort::Start, &self.start),
        ];
        for (sort, rules) in rules {
            for rule in rules {
                let before = open.len();
                open.retain(|it| !it.is_settled_by(sort, rule));
                if open.len() == before {
                    let field = rule.field.as_deref().unwrap_or("the type");
                    out.push(format!("rule without effect: {}, {field}", rule.ty));
                }
            }
        }
        out.extend(open.iter().map(ToString::to_string));
        out
    }

    /// Gives the old version the new names. Returns the rules that cannot be right.
    pub fn rename(&self, old: &mut Snapshot, new: &Snapshot) -> Vec<String> {
        let mut out = Vec::new();
        for rule in &self.renamed {
            let was = |it: &Snapshot, name| it.types.contains_key(name);
            let hid = |it: &Snapshot, name| it.unlisted.contains_key(name);
            let from = was(old, &rule.old) || hid(old, &rule.old);
            let to = was(new, &rule.new) || hid(new, &rule.new);
            let free = !was(old, &rule.new) && !hid(old, &rule.new);
            if !(from && to && free) {
                out.push(format!("not a new name: {} to {}", rule.old, rule.new));
                continue;
            }
            let name = |it: &str| replace_name(it, &rule.old, &rule.new);
            old.types = std::mem::take(&mut old.types)
                .into_iter()
                .map(|(ty, mut kind)| {
                    for field in kind.fields.values_mut() {
                        field.ty = name(&field.ty);
                    }
                    kind.brings = kind.brings.iter().map(|it| name(it)).collect();
                    (name(&ty), kind)
                })
                .collect();
            if let Some(source) = old.unlisted.remove(&rule.old) {
                old.unlisted.insert(rule.new.clone(), source);
            }
        }
        for rule in &self.field {
            let known = old.types.get(&rule.ty).zip(new.types.get(&rule.ty));
            let hidden = old.unlisted.get(&rule.ty).zip(new.unlisted.get(&rule.ty));
            let right = known.is_some_and(|(old, new)| {
                moves(
                    names(&old.fields, &old.choices),
                    names(&new.fields, &new.choices),
                    rule,
                )
            }) || hidden.is_some_and(|(old, new)| {
                moves(
                    names(&old.fields, &old.choices),
                    names(&new.fields, &new.choices),
                    rule,
                )
            });
            if !right {
                out.push(format!(
                    "not a new name: {}, {} to {}",
                    rule.ty, rule.old, rule.new
                ));
                continue;
            }
            if let Some(kind) = old.types.get_mut(&rule.ty) {
                rename_in(&mut kind.fields, &mut kind.choices, rule);
                // The start value of an enum begins with the name of its choice.
                if let Some(start) = &mut kind.start
                    && let Some(rest) = start.strip_prefix(rule.old.as_str())
                    && (rest.is_empty() || rest.starts_with('('))
                {
                    *start = format!("{}{rest}", rule.new);
                }
            }
            if let Some(source) = old.unlisted.get_mut(&rule.ty) {
                rename_in(&mut source.fields, &mut source.choices, rule);
            }
        }
        out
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

fn names<'a, T>(fields: &'a BTreeMap<String, T>, choices: &'a [String]) -> BTreeSet<&'a str> {
    let fields = fields.keys().chain(choices);
    fields.map(String::as_str).collect()
}

fn moves(old: BTreeSet<&str>, new: BTreeSet<&str>, rule: &Moved) -> bool {
    let (from, to) = (rule.old.as_str(), rule.new.as_str());
    old.contains(from) && !old.contains(to) && new.contains(to)
}

fn rename_in<T>(fields: &mut BTreeMap<String, T>, choices: &mut [String], rule: &Moved) {
    for choice in choices {
        if *choice == rule.old {
            rule.new.clone_into(choice);
        }
    }
    let inside = format!("{}.", rule.old);
    *fields = std::mem::take(fields)
        .into_iter()
        .map(|(name, field)| {
            let ours = name == rule.old || name.starts_with(&inside);
            let name = if ours {
                name.replacen(&rule.old, &rule.new, 1)
            } else {
                name
            };
            (name, field)
        })
        .collect();
}

fn start(it: Option<&String>) -> &str {
    it.map_or("none", String::as_str)
}

/// Lists what was removed or means something else. New things break no project.
/// A start value that was unknown before is new knowledge and no change.
#[must_use]
pub fn breaks(old: &Snapshot, new: &Snapshot) -> Vec<Break> {
    let mut out = Vec::new();
    // A project has the features of `default` anyway.
    let usual = new.features.get("default");
    let more = |was: &[String], is: &[String]| -> Vec<String> {
        let is = is.iter().filter(|it| !was.contains(it));
        is.filter(|it| !usual.is_some_and(|usual| usual.contains(*it)))
            .cloned()
            .collect()
    };
    let mut add = |sort, ty: &str, field: Option<&str>, text: String| {
        out.push(Break {
            sort,
            ty: ty.to_owned(),
            field: field.map(str::to_owned),
            text,
        });
    };
    for (ty, was) in &old.types {
        let Some(is) = new.types.get(ty) else {
            let now = new.unlisted.get(ty);
            if let Some(is) = now.or_else(|| new.unlisted.get(&in_crate(ty))) {
                add(
                    Sort::Changed,
                    ty,
                    None,
                    "Bevy no longer lists it".to_owned(),
                );
                // The two ways to know a part write types and start values differently.
                let is = names(&is.fields, &is.choices);
                for name in names(&was.fields, &was.choices).difference(&is) {
                    add(Sort::Gone, ty, Some(name), "gone".to_owned());
                }
            } else {
                add(Sort::Gone, ty, None, "gone".to_owned());
            }
            continue;
        };
        if (&was.kind, &was.role) != (&is.kind, &is.role) {
            let text = format!("was {} {}, is {} {}", was.role, was.kind, is.role, is.kind);
            add(Sort::Changed, ty, None, text);
        }
        if was.fixed != is.fixed {
            let text = format!(
                "can change while it is in use, {} to {}",
                !was.fixed, !is.fixed
            );
            add(Sort::Changed, ty, None, text);
        }
        for feature in more(&was.needs, &is.needs) {
            let what = format!("needs {feature}");
            add(
                Sort::Changed,
                ty,
                Some(&what),
                "not there without a feature".to_owned(),
            );
        }
        for other in was.brings.difference(&is.brings) {
            let what = format!("brings {other}");
            add(Sort::Changed, ty, Some(&what), "no longer there".to_owned());
        }
        if was.start.is_some() && was.start != is.start {
            let (was, is) = (start(was.start.as_ref()), start(is.start.as_ref()));
            add(
                Sort::Start,
                ty,
                None,
                format!("other start value, {was} to {is}"),
            );
        }
        for choice in was.choices.iter().filter(|it| !is.choices.contains(it)) {
            add(Sort::Gone, ty, Some(choice), "choice gone".to_owned());
        }
        for (name, field) in &was.fields {
            let Some(now) = is.fields.get(name) else {
                add(Sort::Gone, ty, Some(name), "value gone".to_owned());
                continue;
            };
            if now.ty != field.ty {
                let text = format!("other type, {} to {}", field.ty, now.ty);
                add(Sort::Changed, ty, Some(name), text);
            }
            if field.start.is_some() && now.start != field.start {
                let (was, is) = (start(field.start.as_ref()), start(now.start.as_ref()));
                let text = format!("other start value, {was} to {is}");
                add(Sort::Start, ty, Some(name), text);
            }
        }
    }
    for (ty, was) in old.unlisted.iter().filter(|(_, it)| it.ours) {
        let Some(is) = new.unlisted.get(ty) else {
            let mut now = new.types.iter();
            if let Some((_, is)) = now.find(|(it, _)| *it == ty || in_crate(it) == *ty) {
                add(Sort::Changed, ty, None, "Bevy lists it now".to_owned());
                let is = names(&is.fields, &is.choices);
                for name in names(&was.fields, &was.choices).difference(&is) {
                    add(Sort::Gone, ty, Some(name), "gone".to_owned());
                }
            } else {
                add(Sort::Gone, ty, None, "gone".to_owned());
            }
            continue;
        };
        if was.role != is.role {
            let text = format!("was {}, is {}", was.role, is.role);
            add(Sort::Changed, ty, None, text);
        }
        for feature in more(&was.needs, &is.needs) {
            let what = format!("needs {feature}");
            add(
                Sort::Changed,
                ty,
                Some(&what),
                "not there without a feature".to_owned(),
            );
        }
        for other in was.brings.difference(&is.brings) {
            let what = format!("brings {other}");
            add(Sort::Changed, ty, Some(&what), "no longer there".to_owned());
        }
        if was.start.is_some() && was.start != is.start {
            let (was, is) = (start(was.start.as_ref()), start(is.start.as_ref()));
            add(
                Sort::Start,
                ty,
                None,
                format!("other start value, {was} to {is}"),
            );
        }
        for choice in was.choices.iter().filter(|it| !is.choices.contains(it)) {
            add(Sort::Gone, ty, Some(choice), "choice gone".to_owned());
        }
        for (name, field) in &was.fields {
            match is.fields.get(name) {
                None => add(Sort::Gone, ty, Some(name), "value gone".to_owned()),
                Some(now) if now != field => {
                    let text = format!("other type, {field} to {now}");
                    add(Sort::Changed, ty, Some(name), text);
                }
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
    let unlisted = new.unlisted.keys();
    let unlisted = unlisted.filter(|it| !old.unlisted.contains_key(*it));
    out.extend(unlisted.map(|name| format!("new, and Bevy does not list it: {name}")));
    out
}

#[cfg(test)]
mod tests {
    use super::{Moves, breaks, news};
    use crate::snapshot::Snapshot;

    fn bevy(types: &str, unlisted: &str) -> Snapshot {
        let text = format!(r#"{{"bevy": "1", "types": {{{types}}}, "unlisted": {{{unlisted}}}}}"#);
        serde_json::from_str(&text).unwrap()
    }

    fn found(old: &Snapshot, new: &Snapshot) -> Vec<String> {
        breaks(old, new).iter().map(ToString::to_string).collect()
    }

    fn left(rules: &str, old: Snapshot, new: &Snapshot) -> Vec<String> {
        toml::from_str::<Moves>(rules).unwrap().left(old, new)
    }

    fn old() -> Snapshot {
        bevy(
            r#""a::Lamp": {"kind": "struct", "role": "component", "fields": {
                "power": {"type": "f32", "start": "10"}, "look": {"type": "Option<a::Look>"}}},
            "a::LampFar": {"kind": "opaque"},
            "a::Has<a::Lamp>": {"kind": "struct", "role": "component"},
            "a::Look": {"kind": "enum", "choices": ["Soft", "Hard"], "start": "Soft(1.0)",
                "fields": {"Soft.0": {"type": "f32"}}},
            "a::Old": {"kind": "struct", "role": "component"}"#,
            "",
        )
    }

    fn new() -> Snapshot {
        bevy(
            r#""b::Light": {"kind": "struct", "role": "component", "fields": {
                "lumen": {"type": "f32", "start": "800"}, "look": {"type": "Option<a::Look>"},
                "on": {"type": "bool"}}},
            "a::LampFar": {"kind": "opaque"},
            "a::Has<b::Light>": {"kind": "struct", "role": "component"},
            "a::Look": {"kind": "enum", "choices": ["Smooth", "Hard"], "start": "Smooth(1.0)",
                "fields": {"Smooth.0": {"type": "f32"}}}"#,
            r#""a::Fresh": {"role": "component"}"#,
        )
    }

    const RULES: &str = r#"
        renamed = [{ old = "a::Lamp", new = "b::Light" }]
        field = [
            { type = "b::Light", old = "power", new = "lumen" },
            { type = "a::Look", old = "Soft", new = "Smooth" },
        ]
        start = [{ type = "b::Light", field = "lumen", say = "A new lamp is brighter." }]
        gone = [{ type = "a::Old", say = "It did nothing." }]
    "#;

    #[test]
    fn a_part_that_needs_another_feature_than_before_is_told() {
        let lamp = r#""a::Lamp": {"kind": "struct", "role": "component""#;
        let old = bevy(&format!("{lamp}}}"), "");
        let mut new = bevy(&format!(r#"{lamp}, "needs": ["light", "rays"]}}"#), "");
        let usual = ["light".to_owned()].into();
        new.features.insert("default".to_owned(), usual);
        let told = "not there without a feature: a::Lamp, needs rays";
        assert_eq!(found(&old, &new), [told]);
        let rule =
            "[[changed]]\ntype = \"a::Lamp\"\nfield = \"needs rays\"\nsay = \"Switch it on.\"\n";
        assert_eq!(left(rule, old, &new), [""; 0]);
    }

    #[test]
    fn nothing_is_left_when_every_change_has_a_rule() {
        assert_eq!(found(&old(), &new()).len(), 6);
        assert_eq!(left(RULES, old(), &new()), [""; 0]);
        let mut moved = old();
        let rules: Moves = toml::from_str(RULES).unwrap();
        assert_eq!(rules.rename(&mut moved, &new()), [""; 0]);
        assert_eq!(
            news(&moved, &new()),
            [
                "new value: b::Light, on",
                "new, and Bevy does not list it: a::Fresh"
            ]
        );
    }

    #[test]
    fn sees_every_kind_of_change_of_a_listed_part() {
        let old = bevy(
            r#""a::A": {"kind": "enum", "role": "component", "start": "On", "brings": ["a::B"],
                "fields": {"On.0": {"type": "f32", "start": "1"}}},
            "a::inner::Hidden": {"kind": "struct", "role": "component"}"#,
            "",
        );
        let new = bevy(
            r#""a::A": {"kind": "enum", "role": "resource", "start": "Off", "fixed": true,
                "fields": {"On.0": {"type": "u32", "start": "2"}}}"#,
            r#""a::Hidden": {"role": "component"}"#,
        );
        assert_eq!(
            found(&old, &new),
            [
                "was component enum, is resource enum: a::A",
                "can change while it is in use, true to false: a::A",
                "no longer there: a::A, brings a::B",
                "other start value, On to Off: a::A",
                "other type, f32 to u32: a::A, On.0",
                "other start value, 1 to 2: a::A, On.0",
                "Bevy no longer lists it: a::inner::Hidden",
            ]
        );
    }

    #[test]
    fn sees_changes_of_the_parts_that_only_we_list() {
        let old = bevy(
            "",
            r#""a::Air": {"role": "component", "ours": true, "start": "1", "fields": {"size": "f32", "low": "f32"}},
            "a::Sun": {"role": "component", "ours": true}, "a::Own": {"role": "component"},
            "a::Sky": {"role": "component", "ours": true, "fields": {"air": "f32"}}"#,
        );
        let new = bevy(
            r#""a::sky::Sky": {"kind": "struct", "role": "component"}"#,
            r#""a::Air": {"role": "component", "fields": {"size": "f64"}}"#,
        );
        assert_eq!(
            found(&old, &new),
            [
                "other start value, 1 to none: a::Air",
                "value gone: a::Air, low",
                "other type, f32 to f64: a::Air, size",
                "Bevy lists it now: a::Sky",
                "gone: a::Sky, air",
                "gone: a::Sun",
            ]
        );
    }

    #[test]
    fn a_rule_settles_only_what_it_says() {
        let part = |fields: &str| {
            bevy(
                &format!(r#""a::A": {{"kind": "struct", "fields": {{{fields}}}}}"#),
                "",
            )
        };
        let old = || part(r#""x": {"type": "f32", "start": "1"}"#);
        let new = part(r#""x": {"type": "u32", "start": "2"}"#);
        let rule =
            |list: &str| format!("{list} = [{{ type = \"a::A\", field = \"x\", say = \"\" }}]");
        let ty = "other type, f32 to u32: a::A, x";
        let start = "other start value, 1 to 2: a::A, x";
        assert_eq!(left(&rule("start"), old(), &new), [ty]);
        assert_eq!(left(&rule("changed"), old(), &new), [start]);
        let useless = "rule without effect: a::A, x";
        assert_eq!(left(&rule("gone"), old(), &new), [useless, ty, start]);
    }

    #[test]
    fn a_new_name_that_was_taken_is_refused() {
        let one = r#""kind": "struct", "fields": {"x": {"type": "f32"}}"#;
        let two = r#""kind": "struct", "fields": {"x": {"type": "u32"}}"#;
        let old = bevy(&format!(r#""a::A": {{{two}}}, "a::B": {{{one}}}"#), "");
        let new = bevy(&format!(r#""a::B": {{{two}}}"#), "");
        let rule = r#"renamed = [{ old = "a::A", new = "a::B" }]"#;
        assert_eq!(
            left(rule, old, &new),
            [
                "not a new name: a::A to a::B",
                "gone: a::A",
                "other type, f32 to u32: a::B, x"
            ]
        );
    }

    #[test]
    fn a_rule_with_a_wrong_word_is_refused() {
        let wrong = "[[renamed]]\nold = \"a\"\nnwe = \"b\"";
        assert!(toml::from_str::<Moves>(wrong).is_err());
    }
}
