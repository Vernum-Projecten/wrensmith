// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Asks a running Bevy for its types.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::{Range, RangeInclusive};

use bevy::ecs::reflect::{AppTypeRegistry, ReflectComponent, ReflectResource};
use bevy::pbr::experimental::meshlet::MeshletPlugin;
use bevy::prelude::*;
use bevy::reflect::enums::VariantInfo;
use bevy::reflect::{ReflectRef, TypeInfo, TypeRegistration};
use bevy::render::settings::WgpuFeatures;
use bevy::solari::SolariPlugins;
use bevy::winit::WinitPlugin;

use crate::features::Cargo;
use crate::parts::Read;
use crate::snapshot::{Field, Kind, Snapshot, in_crate, short};
use crate::source::Crate;

/// Writes a value out. Bevy itself writes only the type for some values, such as a range.
fn text(value: &dyn PartialReflect) -> String {
    let list = |them: &mut dyn Iterator<Item = &dyn PartialReflect>| {
        them.map(text).collect::<Vec<_>>().join(", ")
    };
    match value.reflect_ref() {
        ReflectRef::Struct(it) => {
            let fields: Vec<String> = (0..it.field_len())
                .filter_map(|at| Some(format!("{}: {}", it.name_at(at)?, text(it.field_at(at)?))))
                .collect();
            format!("{{{}}}", fields.join(", "))
        }
        ReflectRef::TupleStruct(it) => format!("({})", list(&mut it.iter_fields())),
        ReflectRef::Tuple(it) => format!("({})", list(&mut it.iter_fields())),
        ReflectRef::List(it) => format!("[{}]", list(&mut it.iter())),
        ReflectRef::Array(it) => format!("[{}]", list(&mut it.iter())),
        ReflectRef::Enum(it) => {
            let fields: Vec<String> = it
                .iter_fields()
                .map(|field| match field.name() {
                    Some(name) => format!("{name}: {}", text(field.value())),
                    None => text(field.value()),
                })
                .collect();
            if fields.is_empty() {
                it.variant_name().to_owned()
            } else {
                format!("{}({})", it.variant_name(), fields.join(", "))
            }
        }
        _ => range::<f32>(value)
            .or_else(|| range::<f64>(value))
            .or_else(|| range::<u32>(value))
            .or_else(|| range::<usize>(value))
            .unwrap_or_else(|| format!("{value:?}")),
    }
}

fn range<T: std::fmt::Debug + 'static>(value: &dyn PartialReflect) -> Option<String> {
    let value = value.try_as_reflect()?.as_any();
    let open = value.downcast_ref::<Range<T>>().map(|it| format!("{it:?}"));
    open.or_else(|| {
        let closed = value.downcast_ref::<RangeInclusive<T>>()?;
        Some(format!("{closed:?}"))
    })
}

/// A moment of now is another one on every run.
fn lasting(text: String) -> Option<String> {
    (!text.contains("Instant {")).then_some(text)
}

fn start(value: Option<&dyn PartialReflect>, name: &str, at: usize) -> Option<String> {
    let field = match value?.reflect_ref() {
        ReflectRef::Struct(it) => it.field(name),
        ReflectRef::TupleStruct(it) => it.field(at),
        _ => None,
    };
    field.map(text).and_then(lasting)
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
    if !name.ends_with("struct") {
        kind.start = value.map(text).and_then(lasting);
    }
    kind
}

/// Returns the name of a type, and whether Bevy says that a thing can have it.
fn name_and_part(kind: &TypeRegistration) -> (&'static str, bool) {
    let name = kind.type_info().type_path();
    (name, kind.data::<ReflectComponent>().is_some())
}

/// Starts Bevy without a window and writes down what it has.
///
/// # Errors
///
/// When Cargo cannot say where the source of Bevy is.
pub fn ask(cargo: &Cargo) -> Result<Snapshot, String> {
    let mut app = App::new();
    app.add_plugins(DefaultPlugins.build().disable::<WinitPlugin>());
    let registry = app.world().resource::<AppTypeRegistry>().clone();
    // What Bevy says alone, before the parts that we add.
    let of_bevy: BTreeMap<&str, bool> = registry.read().iter().map(name_and_part).collect();
    wrensmith_loader::parts::add_to(&mut app);
    let registry = registry.read();
    let mut snapshot = Snapshot {
        bevy: cargo.version.clone(),
        features: cargo.turns_on(),
        ..Snapshot::default()
    };
    let mut listed = BTreeSet::new();
    for it in registry.iter() {
        let info = it.type_info();
        let default = it.data::<ReflectDefault>().map(ReflectDefault::default);
        let value = default.as_deref().map(PartialReflect::as_partial_reflect);
        let mut kind = shape(info, value);
        if let Some(component) = it.data::<ReflectComponent>() {
            "component".clone_into(&mut kind.role);
            let id = component.register_component(app.world_mut());
            let components = app.world().components();
            if let Some(about) = components.get_info(id) {
                kind.fixed = !about.mutable();
                if of_bevy.get(info.type_path()) != Some(&true) {
                    let is_own = about.name().starts_with("wrensmith_loader::");
                    kind.read = Some(if is_own { Read::Own } else { Read::WeList });
                }
                kind.brings = about
                    .required_components()
                    .iter_ids()
                    .filter_map(|id| components.get_info(id))
                    .map(|it| match it.type_id().and_then(|id| registry.get(id)) {
                        Some(known) => known.type_info().type_path().to_owned(),
                        None => in_crate(&it.name().to_string()),
                    })
                    .collect();
            }
        }
        if it.data::<ReflectResource>().is_some() {
            "resource".clone_into(&mut kind.role);
        } else if it.data::<bevy::asset::ReflectAsset>().is_some() {
            "asset".clone_into(&mut kind.role);
        }
        if !kind.role.is_empty() {
            listed.insert(in_crate(info.type_path()));
        }
        snapshot.types.insert(info.type_path().to_owned(), kind);
    }
    keep_what_is_used(&mut snapshot);
    read_sources(&mut snapshot, &listed, cargo)?;
    Ok(snapshot)
}

/// Whether the running Bevy could say the start value.
fn has_start(kind: &Kind) -> bool {
    let fields = kind.fields.values().map(|it| &it.start);
    let mut all = fields.chain([&kind.start]).flatten();
    all.any(|it| !it.contains("Reflect("))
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

/// Finds components and resources in the source of Bevy that the registry does not have, and the
/// features that everything needs.
fn read_sources(
    snapshot: &mut Snapshot,
    listed: &BTreeSet<String>,
    cargo: &Cargo,
) -> Result<(), String> {
    for package in cargo.packages.values() {
        let name = &package.name;
        let mut found = Crate::default();
        found.read_crate(&package.folder.join("src"))?;
        found.follow_names();
        for (ty, kind) in &mut snapshot.types {
            if !ty.starts_with(&format!("{name}::")) {
                continue;
            }
            if let Some(start) = found.starts.get(short(ty))
                && !kind.role.is_empty()
                && !has_start(kind)
            {
                kind.start = Some(start.clone());
            }
            (kind.needs, kind.value_needs) = needs(cargo, &found, name, short(ty))?;
            let values = kind.fields.keys().chain(&kind.choices);
            let values: BTreeSet<&String> = values.collect();
            kind.value_needs.retain(|value, _| values.contains(value));
        }
        let gates = found.clone();
        for (part, mut source) in found.parts() {
            let full = format!("{name}::{part}");
            if !listed.contains(&full) {
                (source.needs, source.value_needs) = needs(cargo, &gates, name, &part)?;
                snapshot.unlisted.insert(full, source);
            }
        }
    }
    Ok(())
}

type Needs = (Vec<String>, BTreeMap<String, Vec<String>>);

fn needs(cargo: &Cargo, found: &Crate, package: &str, ty: &str) -> Result<Needs, String> {
    let (whole, values) = found.gates(ty);
    let all = cargo.needs(package, &whole)?;
    let mut more = BTreeMap::new();
    for (name, gate) in values {
        let needs = cargo.needs(package, &whole.clone().and(gate.clone()))?;
        if needs != all {
            more.insert(name.clone(), needs);
        }
    }
    Ok((all, more))
}

/// What the graphics card needs for a part, as Bevy says it.
#[must_use]
pub fn abilities() -> BTreeMap<&'static str, BTreeSet<String>> {
    let names = |it: WgpuFeatures| it.iter_names().map(|(name, _)| name.to_owned()).collect();
    [
        ("rays", names(SolariPlugins::required_wgpu_features())),
        ("meshlets", names(MeshletPlugin::required_wgpu_features())),
    ]
    .into()
}
