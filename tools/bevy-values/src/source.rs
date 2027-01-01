// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Reads the source of Bevy, for the parts that a running Bevy does not list.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use proc_macro2::TokenTree;
use quote::ToTokens;
use syn::punctuated::Punctuated;
use syn::{Attribute, Fields, Item, Meta, Token, Visibility};

use crate::gate::Gate;
use crate::snapshot::Source;

/// The public types of one crate, and which of them are components or resources.
#[derive(Clone, Default)]
pub struct Crate {
    types: BTreeMap<String, Source>,
    roles: BTreeMap<String, &'static str>,
    /// The code of `Default`, or the choice with `#[default]`.
    pub starts: BTreeMap<String, String>,
    /// The values with a name that belong to a type, such as `SunDisk` and `EARTH`.
    named: BTreeMap<(String, String), String>,
    gates: BTreeMap<String, Gate>,
    /// The values and choices with a gate of their own, by type and name.
    values: BTreeMap<(String, String), Gate>,
    seen: BTreeSet<PathBuf>,
}

impl Crate {
    /// Reads the source of a crate, from its `lib.rs` along every `mod`, and then what a macro hides.
    ///
    /// # Errors
    ///
    /// When a file cannot be read or is no Rust.
    pub fn read_crate(&mut self, folder: &Path) -> Result<(), String> {
        self.read_file(&folder.join("lib.rs"), folder, &Gate::Open)?;
        self.read_rest(folder)
    }

    fn read_file(&mut self, file: &Path, inside: &Path, gate: &Gate) -> Result<(), String> {
        if !self.seen.insert(file.to_owned()) {
            return Ok(());
        }
        let wrong = |error: String| format!("{}: {error}", file.display());
        let text = std::fs::read_to_string(file).map_err(|error| wrong(error.to_string()))?;
        let it = syn::parse_file(&text).map_err(|error| wrong(error.to_string()))?;
        if only_in_tests(&it.attrs) {
            return Ok(());
        }
        let gate = gate.clone().and(Gate::of(&it.attrs));
        self.items(it.items, inside, &gate)
    }

    /// Some modules stand in a macro, so the way along `mod` does not find them.
    fn read_rest(&mut self, folder: &Path) -> Result<(), String> {
        let wrong = |error: std::io::Error| format!("{}: {error}", folder.display());
        let entries = std::fs::read_dir(folder).map_err(wrong)?;
        let paths: Result<Vec<PathBuf>, _> = entries.map(|it| it.map(|it| it.path())).collect();
        let mut paths = paths.map_err(wrong)?;
        paths.sort();
        for path in paths {
            let name = path.file_stem().unwrap_or_default();
            if name == "test" || name == "tests" {
                continue;
            }
            if path.is_dir() {
                self.read_rest(&path)?;
            } else if path.extension().is_some_and(|it| it == "rs") {
                let inside = if name == "mod" {
                    folder.to_owned()
                } else {
                    path.with_extension("")
                };
                self.read_file(&path, &inside, &Gate::Open)?;
            }
        }
        Ok(())
    }

    /// Reads a `mod name;`, which can stand in two places.
    fn read_module(&mut self, it: &syn::ItemMod, inside: &Path, gate: &Gate) -> Result<(), String> {
        let name = it.ident.to_string();
        let folder = inside.join(&name);
        for file in [inside.join(format!("{name}.rs")), folder.join("mod.rs")] {
            if file.is_file() {
                return self.read_file(&file, &folder, gate);
            }
        }
        // The file has another name, and `read_rest` finds it.
        Ok(())
    }

    /// Writes the value behind each name into the start values, so a change of it is seen.
    pub fn follow_names(&mut self) {
        for (ty, start) in &mut self.starts {
            let mut open: BTreeSet<&String> = self
                .named
                .keys()
                .filter(|(of, _)| of == ty)
                .map(|(_, name)| name)
                .collect();
            while let Some(name) = open
                .iter()
                .copied()
                .find(|it| start.split_whitespace().any(|word| word == it.as_str()))
            {
                open.remove(name);
                let value = &self.named[&(ty.clone(), name.clone())];
                *start = format!("{start} {name} = {value}");
            }
        }
    }

    fn items(&mut self, items: Vec<Item>, inside: &Path, around: &Gate) -> Result<(), String> {
        for item in items {
            match item {
                Item::Mod(it) if !only_in_tests(&it.attrs) => {
                    let gate = around.clone().and(Gate::of(&it.attrs));
                    match it.content {
                        Some((_, items)) => {
                            self.items(items, &inside.join(it.ident.to_string()), &gate)?;
                        }
                        None => self.read_module(&it, inside, &gate)?,
                    }
                }
                Item::Struct(it) if is_public(&it.vis) => {
                    let mut source = Source::default();
                    fields(&it.fields, "", true, &mut source.fields);
                    self.gate_values(&it.ident, &it.fields, "");
                    self.add(it.ident.to_string(), &it.attrs, source, around);
                }
                Item::Enum(it) if is_public(&it.vis) => {
                    let mut source = Source::default();
                    for choice in &it.variants {
                        let name = choice.ident.to_string();
                        self.gate_value(&it.ident, name.clone(), &choice.attrs);
                        self.gate_values(&it.ident, &choice.fields, &format!("{name}."));
                        fields(
                            &choice.fields,
                            &format!("{name}."),
                            false,
                            &mut source.fields,
                        );
                        if choice.attrs.iter().any(|it| it.path().is_ident("default")) {
                            self.starts.insert(it.ident.to_string(), name.clone());
                        }
                        source.choices.push(name);
                    }
                    self.add(it.ident.to_string(), &it.attrs, source, around);
                }
                Item::Impl(it) => {
                    if it.trait_.is_none() {
                        self.remember_names(&it);
                    }
                    if let Some((of, _)) = &it.trait_
                        && let Some(of) = of.segments.last()
                        && let syn::Type::Path(ty) = &*it.self_ty
                        && let Some(name) = ty.path.segments.last()
                    {
                        let name = name.ident.to_string();
                        if let Some(role) = role(&of.ident) {
                            self.roles.insert(name, role);
                        } else if of.ident == "Default" {
                            self.starts.insert(name, code_of(&it.items));
                        }
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn gate_values(&mut self, of: &syn::Ident, fields: &Fields, before: &str) {
        for (at, field) in fields.iter().enumerate() {
            let name = field.ident.as_ref();
            let name = name.map_or_else(|| at.to_string(), ToString::to_string);
            self.gate_value(of, format!("{before}{name}"), &field.attrs);
        }
    }

    fn gate_value(&mut self, of: &syn::Ident, name: String, attributes: &[Attribute]) {
        let gate = Gate::of(attributes);
        if gate != Gate::Open {
            self.values.insert((of.to_string(), name), gate);
        }
    }

    /// What the crate needs for a type, and for each of its values that needs more.
    pub fn gates(&self, ty: &str) -> (Gate, Vec<(&String, &Gate)>) {
        let values = self.values.iter().filter(|((of, _), _)| of == ty);
        let values = values.map(|((_, name), gate)| (name, gate)).collect();
        (self.gates.get(ty).cloned().unwrap_or_default(), values)
    }

    fn remember_names(&mut self, it: &syn::ItemImpl) {
        let syn::Type::Path(ty) = &*it.self_ty else {
            return;
        };
        let Some(ty) = ty.path.segments.last() else {
            return;
        };
        for item in &it.items {
            if let syn::ImplItem::Const(it) = item {
                let key = (ty.ident.to_string(), it.ident.to_string());
                let value = it.expr.to_token_stream().to_string();
                self.named.insert(key, value);
            }
        }
    }

    fn add(&mut self, name: String, attributes: &[Attribute], mut source: Source, around: &Gate) {
        if only_in_tests(attributes) {
            return;
        }
        for derived in attributes.iter().flat_map(|it| derives(&it.meta)) {
            if let Some(role) = role(&derived) {
                self.roles.insert(name.clone(), role);
            } else if derived == "Default" && source.choices.is_empty() {
                // Each field starts at its own default.
                self.starts.insert(name.clone(), "derived".to_owned());
            }
        }
        for attribute in attributes {
            if attribute.path().is_ident("require")
                && let Meta::List(list) = &attribute.meta
            {
                source.brings.extend(required(list));
            }
        }
        let gate = around.clone().and(Gate::of(attributes));
        let gate = match self.gates.remove(&name) {
            Some(other) => other.or(gate),
            None => gate,
        };
        self.gates.insert(name.clone(), gate);
        let known = self.types.entry(name).or_default();
        known.fields.extend(source.fields);
        known.brings.extend(source.brings);
        for choice in source.choices {
            if !known.choices.contains(&choice) {
                known.choices.push(choice);
            }
        }
    }

    /// The public components and resources, by their short name.
    pub fn parts(self) -> impl Iterator<Item = (String, Source)> {
        let Self {
            types,
            roles,
            mut starts,
            ..
        } = self;
        types.into_iter().filter_map(move |(name, mut source)| {
            (*roles.get(&name)?).clone_into(&mut source.role);
            source.start = starts.remove(&name);
            Some((name, source))
        })
    }
}

/// The names in `derive`, also when it stands inside `cfg_attr`.
fn derives(meta: &Meta) -> Vec<syn::Ident> {
    let Meta::List(list) = meta else {
        return Vec::new();
    };
    if list.path.is_ident("derive") {
        let names = list.parse_args_with(Punctuated::<syn::Path, Token![,]>::parse_terminated);
        let names = names.into_iter().flatten();
        names
            .filter_map(|it| Some(it.segments.last()?.ident.clone()))
            .collect()
    } else if list.path.is_ident("cfg_attr") {
        let parts = list.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated);
        parts.iter().flatten().skip(1).flat_map(derives).collect()
    } else {
        Vec::new()
    }
}

fn code_of(items: &[syn::ImplItem]) -> String {
    let code = items.iter().filter_map(|it| match it {
        syn::ImplItem::Fn(it) => Some(it.block.to_token_stream().to_string()),
        _ => None,
    });
    code.collect()
}

fn role(name: &syn::Ident) -> Option<&'static str> {
    if name == "Component" {
        Some("component")
    } else if name == "Resource" {
        Some("resource")
    } else {
        None
    }
}

fn is_public(it: &Visibility) -> bool {
    matches!(it, Visibility::Public(_))
}

fn only_in_tests(attributes: &[Attribute]) -> bool {
    attributes.iter().any(|it| {
        let Meta::List(list) = &it.meta else {
            return false;
        };
        list.path.is_ident("cfg") && list.tokens.to_string() == "test"
    })
}

/// The short names in `#[require(A, B(x), C { y })]`.
fn required(list: &syn::MetaList) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut last = None;
    let mut done = false;
    for token in list.tokens.clone() {
        match token {
            _ if done => {
                done = !matches!(&token, TokenTree::Punct(it) if it.as_char() == ',');
            }
            TokenTree::Ident(it) => last = Some(it.to_string()),
            TokenTree::Punct(it) if it.as_char() == ':' => {}
            TokenTree::Punct(it) if it.as_char() == ',' => out.extend(last.take()),
            _ => {
                out.extend(last.take());
                done = true;
            }
        }
    }
    out.extend(last);
    out
}

fn fields(from: &Fields, before: &str, public_only: bool, out: &mut BTreeMap<String, String>) {
    for (at, field) in from.iter().enumerate() {
        if public_only && !is_public(&field.vis) {
            continue;
        }
        let name = field
            .ident
            .as_ref()
            .map_or_else(|| at.to_string(), ToString::to_string);
        let ty = field.ty.to_token_stream().to_string().replace(' ', "");
        out.insert(format!("{before}{name}"), ty);
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::Crate;
    use crate::gate::Gate;

    #[test]
    fn finds_every_way_to_write_a_component() {
        let mut found = Crate::default();
        found
            .items(
                syn::parse_file("#[cfg(test)] mod test;
                #[derive(Clone, ecs::Component)] #[require(Place, Shown(x), a::Name { y: 1, z: 2 }, Last)]
                pub struct Lamp { pub power: Option<f32>, own: u8 }
                #[cfg_attr(feature = \"x\", derive(Component, Default), reflect(A))] pub struct OneLine; #[derive(Debug)] pub struct Plain;
                mod inner { #[derive(Resource)] pub enum Look { Soft(f32), #[default] Hard } }
                impl Default for Lamp { fn default() -> Self { Self::DIM } } impl Lamp { const DIM: Self = Self { power: Self::LOW }; const LOW: u8 = 1; }
                pub struct ByHand; impl<T> Component for ByHand {}
                #[derive(Component)] struct Own;
                #[cfg(test)] mod tests { #[derive(Component)] pub struct InTest; }
                #[cfg(feature = \"far\")] pub mod far { #[derive(Component)] pub struct Star { pub a: u8, #[cfg(feature = \"hot\")] pub b: u8 } }")
                .unwrap()
                .items,
                Path::new(""),
                &Gate::Open,
            )
            .unwrap();
        let (gate, values) = found.gates("Star");
        assert_eq!(gate, Gate::Feature("far".to_owned()));
        assert_eq!(
            values,
            [(&"b".to_owned(), &Gate::Feature("hot".to_owned()))]
        );
        found.follow_names();
        let parts: Vec<_> = found.parts().collect();
        let names: Vec<&str> = parts.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(names, ["ByHand", "Lamp", "Look", "OneLine", "Star"]);
        let lamp = &parts[1].1;
        assert_eq!(lamp.fields.keys().collect::<Vec<_>>(), ["power"]);
        assert_eq!(lamp.fields["power"], "Option<f32>");
        let brings: Vec<&String> = lamp.brings.iter().collect();
        assert_eq!(brings, ["Last", "Name", "Place", "Shown"]);
        let start = lamp.start.as_deref();
        assert_eq!(
            start,
            Some("{ Self :: DIM } DIM = Self { power : Self :: LOW } LOW = 1")
        );
        assert_eq!(parts[2].1.start.as_deref(), Some("Hard"));
        assert_eq!(parts[3].1.start.as_deref(), Some("derived"));
        assert_eq!(parts[2].1.role, "resource");
        assert_eq!(parts[2].1.choices, ["Soft", "Hard"]);
    }
}
