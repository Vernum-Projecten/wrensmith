// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Nothing of a scene comes from the source of files that all projects share, see `scene/source.rs`.

use std::any::TypeId;
use std::collections::HashSet;
use std::fs;
use std::sync::mpsc::channel;
use std::time::Instant;

use bevy::app::App;
use bevy::asset::{AssetPath, AssetServer, Handle};
use bevy::ecs::reflect::{AppTypeRegistry, ReflectComponent};
use bevy::reflect::enums::VariantInfo;
use bevy::reflect::{NamedField, Reflect, TypeInfo, TypeRegistry, UnnamedField};
use bevy::shader::Shader;
use bevy::world_serialization::DynamicWorld;
use wrensmith_place::ProjectRoot;

use crate::desk::{LONG, Outcome};
use crate::scene::{Files, Loader};
use crate::start::{graphics, plugins};

/// The engine with all of Bevy in it.
fn whole_app() -> App {
    let mut app = plugins::app(
        graphics::tests::creation(),
        channel().0,
        Files::default(),
        |_| {},
    );
    app.finish();
    app.cleanup();
    app
}

/// Bevy takes what such a world names from that source.
#[test]
fn nothing_that_a_world_of_bevy_names_is_loaded() -> Outcome {
    let folder = tempfile::tempdir()?;
    fs::create_dir_all(folder.path().join("assets"))?;
    let world = "(resources: {}, entities: { 4294967290: (components: {
        \"bevy_world_serialization::components::DynamicWorldRoot\": (Path(\"b.scn.ron\")) }) })";
    for name in ["a", "b"] {
        fs::write(folder.path().join(format!("assets/{name}.scn.ron")), world)?;
    }
    let mut app = whole_app();
    let files = app.world().resource::<Files>().clone();
    files.open(ProjectRoot::open(folder.path())?);
    let path = AssetPath::parse("a.scn.ron").into_owned();
    let files = Loader::of(app.world()).now();
    let file = files.load(TypeId::of::<DynamicWorld>(), path);
    let server = app.world().resource::<AssetServer>().clone();
    let begun = Instant::now();
    while server.load_state(&file).is_loading() {
        assert!(begun.elapsed() < LONG, "it is never read");
        app.update();
    }
    assert!(server.get_handle::<DynamicWorld>("b.scn.ron").is_none());
    Ok(())
}

/// Whether a value of a type can hold a shader.
fn holds_shader(registry: &TypeRegistry, kind: TypeId, seen: &mut HashSet<TypeId>) -> bool {
    if kind == TypeId::of::<Handle<Shader>>() {
        return true;
    }
    let Some(kind) = registry.get(kind).filter(|_| seen.insert(kind)) else {
        return false;
    };
    let inside: Vec<TypeId> = match kind.type_info() {
        TypeInfo::Struct(it) => it.iter().map(NamedField::type_id).collect(),
        TypeInfo::TupleStruct(it) => it.iter().map(UnnamedField::type_id).collect(),
        TypeInfo::Tuple(it) => it.iter().map(UnnamedField::type_id).collect(),
        TypeInfo::List(it) => vec![it.item_ty().id()],
        TypeInfo::Array(it) => vec![it.item_ty().id()],
        TypeInfo::Map(it) => vec![it.key_ty().id(), it.value_ty().id()],
        TypeInfo::Set(it) => vec![it.value_ty().id()],
        TypeInfo::Enum(it) => it
            .iter()
            .flat_map(|variant| match variant {
                VariantInfo::Struct(it) => it.iter().map(NamedField::type_id).collect(),
                VariantInfo::Tuple(it) => it.iter().map(UnnamedField::type_id).collect(),
                VariantInfo::Unit(_) => Vec::new(),
            })
            .collect(),
        TypeInfo::Opaque(_) => Vec::new(),
    };
    let mut inside = inside.into_iter();
    inside.any(|kind| holds_shader(registry, kind, seen))
}

/// Bevy takes what a shader imports from that source too. So a scene must not be able to name one.
#[test]
fn no_component_takes_a_shader() {
    #[derive(Reflect)]
    struct Takes(Option<Handle<Shader>>);
    let mut known = TypeRegistry::new();
    known.register::<Takes>();
    assert!(holds_shader(
        &known,
        TypeId::of::<Takes>(),
        &mut HashSet::new()
    ));
    let app = whole_app();
    let registry = app.world().resource::<AppTypeRegistry>().read();
    let components = registry.iter();
    let components = components.filter(|kind| kind.data::<ReflectComponent>().is_some());
    let with_shader: Vec<&str> = components
        .filter(|kind| holds_shader(&registry, kind.type_id(), &mut HashSet::new()))
        .map(|kind| kind.type_info().type_path())
        .collect();
    assert!(registry.iter().count() > 500, "the whole of Bevy is there");
    assert_eq!(with_shader, Vec::<&str>::new());
}
