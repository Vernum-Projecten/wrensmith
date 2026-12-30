// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A twin of each selected part in the colour of its thing, which only the camera of the selection
//! sees. With them the line goes around each thing, also where one stands before another.
//!
//! Bevy draws a mesh with one material for every camera, so the part itself cannot look different
//! there. A twin is inside its part, so it moves, hides and goes with it.

use std::collections::{HashMap, HashSet};

use bevy::app::{App, PostUpdate};
use bevy::asset::{Asset, AssetEvent, AssetId, Assets, Handle, embedded_asset};
use bevy::camera::visibility::{DynamicSkinnedMeshBounds, RenderLayers};
use bevy::camera::{Camera3d, CameraUpdateSystems};
use bevy::color::{Alpha as _, Color};
use bevy::ecs::change_detection::{DetectChangesMut as _, Res, ResMut};
use bevy::ecs::component::Component;
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::ChildOf;
use bevy::ecs::message::MessageReader;
use bevy::ecs::query::{Changed, Has, Or, With, Without};
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::IntoScheduleConfigs as _;
use bevy::ecs::system::{Commands, Query, SystemParam};
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::material::AlphaMode;
use bevy::mesh::morph::MeshMorphWeights;
use bevy::mesh::skinning::SkinnedMesh;
use bevy::mesh::{Mesh3d, MeshTag};
use bevy::pbr::wireframe::NoWireframe;
use bevy::pbr::{
    ExtendedMaterial, MaterialExtension, MaterialPlugin, MeshMaterial3d, StandardMaterial,
};
use bevy::reflect::TypePath;
use bevy::render::render_resource::AsBindGroup;
use bevy::shader::ShaderRef;
use bevy::transform::components::Transform;

use super::SelectedHere;
use super::body::Bodies;
use super::outline::{LAYER, NewParts};
use crate::show::Helper;
use crate::view::ViewCamera;

const SHADER: &str = "embedded://wrensmith_engine/select/twin.wesl";

/// What is less solid than this counts as nothing.
const NOTHING: f32 = 0.05;

/// How many materials are kept for the next selection.
const MOST_LOOKS: usize = 1_000;

/// Marks a twin.
#[derive(Component, Debug)]
pub(crate) struct Twin;

/// Gives a thing one colour, from the number of its mesh.
#[derive(Asset, AsBindGroup, Clone, Debug, Default, TypePath)]
pub(crate) struct Number {}

pub(crate) type Numbered = ExtendedMaterial<StandardMaterial, Number>;

impl MaterialExtension for Number {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }

    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        false
    }
}

pub(super) fn add_to(app: &mut App) {
    embedded_asset!(app, "twin.wesl");
    app.add_plugins(MaterialPlugin::<Numbered>::default())
        .init_resource::<Looks>()
        .add_systems(
            PostUpdate,
            (follow_materials, make_twins)
                .chain()
                .before(CameraUpdateSystems),
        );
}

/// The materials of the twins, by the one of the part. A part without one is solid.
#[derive(Default, Resource)]
struct Looks(HashMap<AssetId<StandardMaterial>, Handle<Numbered>>);

/// Returns a material with the same holes.
fn like(source: Option<&StandardMaterial>) -> Numbered {
    let source = source.cloned().unwrap_or_default();
    let alpha_mode = match source.alpha_mode {
        AlphaMode::Opaque => AlphaMode::Opaque,
        AlphaMode::Mask(least) => AlphaMode::Mask(least),
        _ => AlphaMode::Mask(NOTHING),
    };
    Numbered {
        base: StandardMaterial {
            base_color: Color::WHITE.with_alpha(source.base_color.alpha()),
            base_color_channel: source.base_color_channel,
            base_color_texture: source.base_color_texture,
            uv_transform: source.uv_transform,
            double_sided: source.double_sided,
            cull_mode: source.cull_mode,
            unlit: true,
            alpha_mode,
            ..StandardMaterial::default()
        },
        extension: Number {},
    }
}

/// Follows an edit of a material, because the holes in it can be others now.
fn follow_materials(
    mut events: MessageReader<AssetEvent<StandardMaterial>>,
    sources: Res<Assets<StandardMaterial>>,
    looks: Res<Looks>,
    mut numbered: ResMut<Assets<Numbered>>,
) {
    for event in events.read() {
        if let AssetEvent::Added { id } | AssetEvent::Modified { id } = event
            && let Some(look) = looks.0.get(id)
            && let Some(mut look) = numbered.get_mut(look)
        {
            *look = like(sources.get(*id));
        }
    }
}

type Part = (
    &'static Mesh3d,
    Option<&'static MeshMaterial3d<StandardMaterial>>,
    Option<&'static SkinnedMesh>,
    Option<&'static MeshMorphWeights>,
    Has<DynamicSkinnedMeshBounds>,
);

/// Something of a part that its twin copied is another one now.
type ChangedPart = Or<(
    Changed<Mesh3d>,
    Changed<MeshMaterial3d<StandardMaterial>>,
    Changed<SkinnedMesh>,
    Changed<MeshMorphWeights>,
)>;

/// The parts of the world, and what is in what.
#[derive(SystemParam)]
struct Parts<'w, 's> {
    all: Query<'w, 's, Part, Without<Twin>>,
    changed: Query<'w, 's, Entity, (ChangedPart, Without<Twin>)>,
    new: Query<'w, 's, (), NewParts>,
    parents: Query<'w, 's, &'static ChildOf>,
    bodies: Bodies<'w, 's>,
}

/// The materials of the scene and those of the twins.
#[derive(SystemParam)]
struct Wardrobe<'w> {
    sources: Res<'w, Assets<StandardMaterial>>,
    looks: ResMut<'w, Looks>,
    numbered: ResMut<'w, Assets<Numbered>>,
}

impl Wardrobe<'_> {
    fn like(&mut self, source: Option<&MeshMaterial3d<StandardMaterial>>) -> Handle<Numbered> {
        let source = source.map_or_else(AssetId::default, |source| source.0.id());
        if self.looks.0.len() > MOST_LOOKS {
            // What the twins use stays as long as they do.
            self.looks.0.clear();
        }
        let look = self.looks.0.entry(source);
        let look = look.or_insert_with(|| self.numbered.add(like(self.sources.get(source))));
        look.clone()
    }
}

/// Gives every part of what is selected its twin, in a view with depth.
fn make_twins(
    selected: SelectedHere,
    parts: Parts,
    views: Query<(), (With<ViewCamera>, With<Camera3d>)>,
    mut twins: Query<(Entity, &ChildOf, &mut MeshTag), With<Twin>>,
    mut wardrobe: Wardrobe,
    mut commands: Commands,
) {
    let changed: HashSet<Entity> = parts.changed.iter().collect();
    let has_changed = twins
        .iter()
        .any(|(_, of, _)| changed.contains(&of.parent()));
    if !selected.is_changed() && parts.new.is_empty() && !has_changed {
        return;
    }
    let mut wanted: HashMap<Entity, u32> = HashMap::new();
    if !views.is_empty() {
        let things: HashMap<Entity, u32> = selected.entities().zip(1..).collect();
        for part in things.keys().flat_map(|thing| parts.bodies.parts(*thing)) {
            // What is inside another selected thing has its own line.
            let mut around = std::iter::once(part).chain(parts.parents.iter_ancestors(part));
            let number = around.find_map(|entity| things.get(&entity));
            if parts.all.contains(part)
                && let Some(number) = number
            {
                wanted.insert(part, *number);
            }
        }
    }
    for (twin, of, mut tag) in &mut twins {
        let part = of.parent();
        if !changed.contains(&part)
            && let Some(number) = wanted.remove(&part)
        {
            tag.set_if_neq(MeshTag::new(number));
        } else {
            commands.entity(twin).despawn();
        }
    }
    let mut wanted: Vec<_> = wanted.into_iter().collect();
    wanted.sort_unstable();
    for (of, number) in wanted {
        let Ok((mesh, material, skeleton, morph, has_moving_box)) = parts.all.get(of) else {
            continue;
        };
        let mut twin = commands.spawn((
            (Twin, Helper, ChildOf(of), Transform::default()),
            (mesh.clone(), MeshMaterial3d(wardrobe.like(material))),
            MeshTag::new(number),
            RenderLayers::layer(LAYER),
            (NotShadowCaster, NotShadowReceiver, NoWireframe),
        ));
        if let Some(skeleton) = skeleton {
            twin.insert(skeleton.clone());
        }
        if let Some(morph) = morph {
            twin.insert(morph.clone());
        }
        if has_moving_box {
            twin.insert(DynamicSkinnedMeshBounds);
        }
    }
}
