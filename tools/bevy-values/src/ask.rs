// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Asks a running Bevy for its types.

use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;

use bevy::ecs::reflect::{AppTypeRegistry, ReflectComponent, ReflectResource};
use bevy::prelude::*;
use bevy::reflect::enums::VariantInfo;
use bevy::reflect::{ReflectRef, TypeInfo};
use bevy::winit::WinitPlugin;
use serde_json::Value;

use crate::snapshot::{Field, Kind, Snapshot};

const LONGEST_START: usize = 120;

fn text(value: &dyn PartialReflect) -> String {
    format!("{value:?}").chars().take(LONGEST_START).collect()
}

fn start(value: Option<&dyn PartialReflect>, name: &str, at: usize) -> Option<String> {
    let field = match value?.reflect_ref() {
        ReflectRef::Struct(it) => it.field(name),
        ReflectRef::TupleStruct(it) => it.field(at),
        _ => None,
    };
    // A moment of now is another one on every run.
    field.map(text).filter(|text| !text.contains("Instant {"))
}

fn field(ty: &str, start: Option<String>) -> Field {
    Field {
        ty: ty.to_owned(),
        start,
    }
}

fn shape(info: &TypeInfo, value: Option<&dyn PartialReflect>) -> Kind {
    let mut kind = Kind::default();
    let one = |ty: &str| [("item".to_owned(), field(ty, None))].into();
    let name = match info {
        TypeInfo::Struct(it) => {
            for (at, one) in it.iter().enumerate() {
                let start = start(value, one.name(), at);
                kind.fields
                    .insert(one.name().to_owned(), field(one.type_path(), start));
            }
            "struct"
        }
        TypeInfo::TupleStruct(it) => {
            for (at, one) in it.iter().enumerate() {
                let start = start(value, "", at);
                kind.fields
                    .insert(at.to_string(), field(one.type_path(), start));
            }
            "tuple struct"
        }
        TypeInfo::Enum(it) => {
            for choice in it.iter() {
                let name = choice.name();
                kind.choices.push(name.to_owned());
                match choice {
                    VariantInfo::Unit(_) => {}
                    VariantInfo::Tuple(them) => {
                        for (at, one) in them.iter().enumerate() {
                            kind.fields
                                .insert(format!("{name}.{at}"), field(one.type_path(), None));
                        }
                    }
                    VariantInfo::Struct(them) => {
                        for one in them.iter() {
                            let path = format!("{name}.{}", one.name());
                            kind.fields.insert(path, field(one.type_path(), None));
                        }
                    }
                }
            }
            "enum"
        }
        TypeInfo::List(it) => {
            kind.fields = one(it.item_ty().path());
            "list"
        }
        TypeInfo::Array(it) => {
            kind.fields = one(it.item_ty().path());
            "array"
        }
        TypeInfo::Set(it) => {
            kind.fields = one(it.value_ty().path());
            "set"
        }
        TypeInfo::Map(it) => {
            kind.fields = one(it.value_ty().path());
            kind.fields
                .insert("key".to_owned(), field(it.key_ty().path(), None));
            "map"
        }
        TypeInfo::Tuple(it) => {
            for (at, one) in it.iter().enumerate() {
                kind.fields
                    .insert(at.to_string(), field(one.type_path(), None));
            }
            "tuple"
        }
        TypeInfo::Opaque(_) => "opaque",
    };
    name.clone_into(&mut kind.kind);
    kind
}

/// Starts Bevy without a window and writes down what it has.
///
/// # Errors
///
/// When Cargo cannot say where the source of Bevy is.
pub fn ask() -> Result<Snapshot, String> {
    let mut app = App::new();
    app.add_plugins(DefaultPlugins.build().disable::<WinitPlugin>());
    let registry = app.world().resource::<AppTypeRegistry>().clone();
    let registry = registry.read();
    let mut snapshot = Snapshot::default();
    let mut listed = BTreeSet::new();
    for it in registry.iter() {
        let info = it.type_info();
        let default = it.data::<ReflectDefault>().map(ReflectDefault::default);
        let value = default.as_deref().map(PartialReflect::as_partial_reflect);
        let mut kind = shape(info, value);
        if let Some(component) = it.data::<ReflectComponent>() {
            listed.insert(short(info.type_path()).to_owned());
            kind.role = "component".to_owned();
            let id = component.register_component(app.world_mut());
            let components = app.world().components();
            if let Some(about) = components.get_info(id) {
                kind.fixed = !about.mutable();
                kind.brings = about
                    .required_components()
                    .iter_ids()
                    .filter_map(|id| registry.get(components.get_info(id)?.type_id()?))
                    .map(|known| known.type_info().type_path().to_owned())
                    .collect();
            }
        }
        if it.data::<ReflectResource>().is_some() {
            kind.role = "resource".to_owned();
        } else if it.data::<bevy::asset::ReflectAsset>().is_some() {
            kind.role = "asset".to_owned();
        }
        snapshot.types.insert(info.type_path().to_owned(), kind);
    }
    keep_what_is_used(&mut snapshot);
    read_sources(&mut snapshot, &listed)?;
    Ok(snapshot)
}

/// Leaves out types that no component, resource or asset holds.
fn keep_what_is_used(snapshot: &mut Snapshot) {
    let mut open: Vec<String> = snapshot
        .types
        .iter()
        .filter(|(_, kind)| !kind.role.is_empty())
        .map(|(name, _)| name.clone())
        .collect();
    let mut used = BTreeSet::new();
    while let Some(name) = open.pop() {
        if let Some(kind) = snapshot.types.get(&name)
            && used.insert(name)
        {
            open.extend(kind.fields.values().map(|field| field.ty.clone()));
        }
    }
    snapshot.types.retain(|name, _| used.contains(name));
}

/// `a::b::Name<c::D>` becomes `Name`.
fn short(path: &str) -> &str {
    let path = path.split('<').next().unwrap_or(path);
    path.rsplit("::").next().unwrap_or(path)
}

/// Finds components in the source of Bevy that the registry does not have.
fn read_sources(snapshot: &mut Snapshot, listed: &BTreeSet<String>) -> Result<(), String> {
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let out = Command::new(cargo)
        .args(["metadata", "--locked", "--format-version", "1"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .map_err(|error| format!("cargo metadata: {error}"))?;
    let all: Value =
        serde_json::from_slice(&out.stdout).map_err(|error| format!("cargo metadata: {error}"))?;
    for package in all["packages"].as_array().into_iter().flatten() {
        let (Some(name), Some(manifest)) =
            (package["name"].as_str(), package["manifest_path"].as_str())
        else {
            continue;
        };
        if name == "bevy" {
            package["version"]
                .as_str()
                .unwrap_or_default()
                .clone_into(&mut snapshot.bevy);
        }
        if name.starts_with("bevy_")
            && let Some(folder) = Path::new(manifest).parent()
        {
            read_folder(&folder.join("src"), name, listed, &mut snapshot.unlisted)?;
        }
    }
    Ok(())
}

fn read_folder(
    folder: &Path,
    package: &str,
    listed: &BTreeSet<String>,
    out: &mut BTreeSet<String>,
) -> Result<(), String> {
    let wrong = |error: std::io::Error| format!("{}: {error}", folder.display());
    for entry in std::fs::read_dir(folder).map_err(wrong)? {
        let path = entry.map_err(wrong)?.path();
        if path.is_dir() {
            read_folder(&path, package, listed, out)?;
        } else if path.extension().is_some_and(|it| it == "rs") {
            let source = std::fs::read_to_string(&path).map_err(wrong)?;
            for name in components_in(&source) {
                if !listed.contains(name) {
                    out.insert(format!("{package}::{name}"));
                }
            }
        }
    }
    Ok(())
}

/// The names of public types with `derive(Component)`, up to the tests of a file.
fn components_in(source: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut attributes = String::new();
    let mut open = false;
    for line in source.lines().map(str::trim) {
        if line.starts_with("mod test") {
            break;
        }
        if open || line.starts_with("#[") {
            attributes.push_str(line);
            open = !line.ends_with(']');
        } else if !line.is_empty() && !line.starts_with("//") {
            let rest = line
                .strip_prefix("pub struct ")
                .or_else(|| line.strip_prefix("pub enum "));
            if let Some(rest) = rest
                && derives_component(&attributes)
            {
                let end = rest
                    .find(|it: char| !it.is_alphanumeric() && it != '_')
                    .unwrap_or(rest.len());
                found.extend(rest.get(..end));
            }
            attributes.clear();
        }
    }
    found
}

fn derives_component(attributes: &str) -> bool {
    attributes.split("derive(").skip(1).any(|list| {
        list.split(')')
            .next()
            .is_some_and(|list| list.split(',').any(|it| it.trim() == "Component"))
    })
}

#[cfg(test)]
mod tests {
    use super::components_in;

    #[test]
    fn finds_only_public_components() {
        let source = "#[derive(Clone, Component)]\npub struct Lamp(f32);\n\
            #[derive(\n    Component,\n    Debug\n)]\n#[reflect(Component)]\n/// Text.\npub enum Look { A }\n\
            #[derive(Clone)]\npub struct Plain;\n#[derive(Component)]\nstruct Own;\n\
            #[reflect(Component)]\npub struct NotOne;\n\
            mod tests {\n#[derive(Component)]\npub struct InTest;\n}";
        assert_eq!(components_in(source), ["Lamp", "Look"]);
    }
}
