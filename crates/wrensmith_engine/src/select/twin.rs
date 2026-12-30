// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A twin of each selected part in the colour of its thing, which only the camera of the selection
//! sees. With them the line goes around each thing, also where one stands before another.
//!
//! Bevy draws a mesh with one material for every camera, so the part itself cannot look different
//! there. A twin is inside its part, so it moves, hides and goes with it.

use std::collections::{HashMap, HashSet};

use bevy::app::{App, PostUpdate};
use bevy::asset::{AssetEvent, AssetId, Assets, Handle};
use bevy::camera::visibility::{DynamicSkinnedMeshBounds, RenderLayers};
use bevy::camera::{Camera3d, CameraUpdateSystems};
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
use bevy::mesh::morph::MeshMorphWeights;
use bevy::mesh::skinning::SkinnedMesh;
use bevy::mesh::{Mesh3d, MeshTag};
use bevy::pbr::wireframe::NoWireframe;
use bevy::pbr::{MeshMaterial3d, StandardMaterial};
use bevy::transform::components::Transform;

use super::SelectedHere;
use super::body::Bodies;
use super::outline::{LAYER, NewParts};
use crate::show::{Helper, Plain};
use crate::view::ViewCamera;

/// Marks a twin.
#[derive(Component, Debug)]
pub(crate) struct Twin;

pub(super) fn add_to(app: &mut App) {
    app.init_resource::<Looks>().add_systems(
        PostUpdate,
        (follow_materials, make_twins)
            .chain()
            .before(CameraUpdateSystems),
    );
}

/// The materials of the twins, by the one of the part. A part without one is solid.
#[derive(Default, Resource)]
struct Looks(HashMap<AssetId<StandardMaterial>, Handle<Plain>>);

/// Returns the colour of a thing. Numbers that follow each other get colours that are far apart.
fn colour_of(number: u32) -> MeshTag {
    let [_, red, green, blue] = number.wrapping_mul(2_654_435_769).to_le_bytes();
    MeshTag::new(u32::from_le_bytes([red, green, blue, u8::MAX]))
}

/// Follows an edit of a material, because the holes in it can be others now. One that is gone would
/// keep its picture here.
fn follow_materials(
    mut events: MessageReader<AssetEvent<StandardMaterial>>,
    sources: Res<Assets<StandardMaterial>>,
    mut looks: ResMut<Looks>,
    mut plains: ResMut<Assets<Plain>>,
) {
    for event in events.read() {
        match event {
            AssetEvent::Added { id } | AssetEvent::Modified { id } => {
                if let Some(look) = looks.0.get(id)
                    && let Some(mut look) = plains.get_mut(look)
                {
                    *look = Plain::like(sources.get(*id));
                }
            }
            AssetEvent::Removed { id } => {
                looks.0.remove(id);
            }
            _ => {}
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
    plains: ResMut<'w, Assets<Plain>>,
}

impl Wardrobe<'_> {
    fn like(&mut self, source: Option<&MeshMaterial3d<StandardMaterial>>) -> Handle<Plain> {
        let source = source.map_or_else(AssetId::default, |source| source.0.id());
        let look = self.looks.0.entry(source);
        let look = look.or_insert_with(|| self.plains.add(Plain::like(self.sources.get(source))));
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
            tag.set_if_neq(colour_of(number));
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
            colour_of(number),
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

#[cfg(test)]
mod tests {
    use bevy::material::AlphaMode;
    use bevy::pbr::StandardMaterial;

    use bevy::asset::Assets;
    use bevy::ecs::query::With;
    use bevy::pbr::MeshMaterial3d;

    use super::{Plain, Twin};
    use crate::tools::table::{Table, camera, thing};

    #[test]
    fn an_edited_material_has_other_holes() {
        let things = [camera(), thing("Box", [0.0; 3], "")];
        let mut table = Table::with(&things, &["Box"]);
        let looks = table
            .app
            .world_mut()
            .resource_mut::<Assets<StandardMaterial>>();
        let look = looks.into_inner().add(StandardMaterial::default());
        let part = table.entity(table.thing("Box"));
        let mut part = table.app.world_mut().entity_mut(part);
        part.insert(MeshMaterial3d(look.clone()));
        table.select(&["Box"]);
        table.rest();
        let least = |table: &mut Table| {
            let world = table.app.world_mut();
            let mut twins = world.query_filtered::<&MeshMaterial3d<Plain>, With<Twin>>();
            let twin = twins.single(world).expect("a twin").0.clone();
            let plains = world.resource::<Assets<Plain>>();
            plains.get(&twin).expect("a material").least()
        };
        assert_eq!(least(&mut table), 0.0);
        let mut looks = table
            .app
            .world_mut()
            .resource_mut::<Assets<StandardMaterial>>();
        looks.get_mut(&look).expect("a material").alpha_mode = AlphaMode::Mask(0.5);
        table.rest();
        assert_eq!(least(&mut table), 0.5);
    }
}
