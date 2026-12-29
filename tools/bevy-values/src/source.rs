// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Reads the source of Bevy, for the parts that a running Bevy does not list.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use proc_macro2::TokenTree;
use quote::ToTokens;
use syn::punctuated::Punctuated;
use syn::{Attribute, Fields, Item, Meta, Token, Visibility};

use crate::snapshot::Source;

/// The public types of one crate, and which of them are components or resources.
#[derive(Default)]
pub struct Crate {
    types: BTreeMap<String, Source>,
    roles: BTreeMap<String, &'static str>,
    /// The code of `Default`, or the choice with `#[default]`.
    pub starts: BTreeMap<String, String>,
    /// The values with a name that belong to a type, such as `SunDisk` and `EARTH`.
    named: BTreeMap<(String, String), String>,
}

impl Crate {
    /// Reads every file of a folder.
    ///
    /// # Errors
    ///
    /// When a file cannot be read or is no Rust.
    pub fn read_folder(&mut self, folder: &Path) -> Result<(), String> {
        let wrong = |error: std::io::Error| format!("{}: {error}", folder.display());
        for entry in std::fs::read_dir(folder).map_err(wrong)? {
            let path = entry.map_err(wrong)?.path();
            let name = path.file_stem().unwrap_or_default();
            if name == "test" || name == "tests" {
                continue;
            }
            if path.is_dir() {
                self.read_folder(&path)?;
            } else if path.extension().is_some_and(|it| it == "rs") {
                let text = std::fs::read_to_string(&path).map_err(wrong)?;
                self.read(&text)
                    .map_err(|error| format!("{}: {error}", path.display()))?;
            }
        }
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

    fn read(&mut self, text: &str) -> syn::Result<()> {
        self.items(syn::parse_file(text)?.items);
        Ok(())
    }

    fn items(&mut self, items: Vec<Item>) {
        for item in items {
            match item {
                Item::Mod(it) if !only_in_tests(&it.attrs) => {
                    self.items(it.content.map(|(_, items)| items).unwrap_or_default());
                }
                Item::Struct(it) if is_public(&it.vis) => {
                    let mut source = Source::default();
                    fields(&it.fields, "", true, &mut source.fields);
                    self.add(it.ident.to_string(), &it.attrs, source);
                }
                Item::Enum(it) if is_public(&it.vis) => {
                    let mut source = Source::default();
                    for choice in &it.variants {
                        let name = choice.ident.to_string();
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
                    self.add(it.ident.to_string(), &it.attrs, source);
                }
                Item::Impl(it) => {
                    if it.trait_.is_none() {
                        self.remember_names(&it);
                    }
                    if let Some((_, of, _)) = &it.trait_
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

    fn add(&mut self, name: String, attributes: &[Attribute], mut source: Source) {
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
    use super::Crate;

    #[test]
    fn finds_every_way_to_write_a_component() {
        let mut found = Crate::default();
        found
            .read(
                "#[cfg(test)] mod test;
                #[derive(Clone, ecs::Component)] #[require(Place, Shown(x), a::Name { y: 1, z: 2 }, Last)]
                pub struct Lamp { pub power: Option<f32>, own: u8 }
                #[cfg_attr(feature = \"x\", derive(Component, Default), reflect(A))] pub struct OneLine; #[derive(Debug)] pub struct Plain;
                mod inner { #[derive(Resource)] pub enum Look { Soft(f32), #[default] Hard } }
                impl Default for Lamp { fn default() -> Self { Self::DIM } } impl Lamp { const DIM: Self = Self { power: Self::LOW }; const LOW: u8 = 1; }
                pub struct ByHand; impl<T> Component for ByHand {}
                #[derive(Component)] struct Own;
                #[cfg(test)] mod tests { #[derive(Component)] pub struct InTest; }",
            )
            .unwrap();
        found.follow_names();
        let parts: Vec<_> = found.parts().collect();
        let names: Vec<&str> = parts.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(names, ["ByHand", "Lamp", "Look", "OneLine"]);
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
