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
use bevy::color::Alpha as _;
use bevy::ecs::change_detection::{DetectChangesMut as _, Res, ResMut};
use bevy::ecs::component::Component;
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::ChildOf;
use bevy::ecs::message::MessageReader;
use bevy::ecs::query::{Changed, Has, Or, With, Without};
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::IntoScheduleConfigs as _;
use bevy::ecs::system::{Commands, Query, SystemParam};
use bevy::image::Image;
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::material::AlphaMode;
use bevy::math::Mat3;
use bevy::mesh::morph::MeshMorphWeights;
use bevy::mesh::skinning::SkinnedMesh;
use bevy::mesh::{Mesh3d, MeshTag, MeshVertexBufferLayoutRef, UvChannel};
use bevy::pbr::wireframe::NoWireframe;
use bevy::pbr::{
    Material, MaterialPipeline, MaterialPipelineKey, MaterialPlugin, MeshMaterial3d,
    StandardMaterial,
};
use bevy::reflect::TypePath;
use bevy::render::render_resource::{
    AsBindGroup, Face, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError,
};
use bevy::shader::ShaderRef;
use bevy::transform::components::Transform;

use super::SelectedHere;
use super::body::Bodies;
use super::outline::{LAYER, NewParts};
use crate::show::Helper;
use crate::view::ViewCamera;

const SHADER: &str = "embedded://wrensmith_engine/select/twin.wesl";

/// What is less solid than this shows nothing, because a colour has 256 steps.
const NOTHING: f32 = 1.0 / 255.0;

/// Marks a twin.
#[derive(Component, Debug)]
pub(crate) struct Twin;

/// Where a material lets something through.
#[derive(Clone, Debug, ShaderType)]
struct Holes {
    place: Mat3,
    alpha: f32,
    least: f32,
    channel: u32,
}

/// Gives a mesh one colour, from its number.
///
/// This is no [`StandardMaterial`], because the graphics card would get the whole arithmetic of the
/// light with it. On a system that keeps no finished shader that takes seconds.
#[derive(Asset, AsBindGroup, Clone, Debug, TypePath)]
#[bind_group_data(Side)]
pub(crate) struct Numbered {
    #[uniform(0)]
    holes: Holes,
    #[texture(1)]
    #[sampler(2)]
    picture: Option<Handle<Image>>,
    side: Side,
}

/// The side of each triangle that nobody sees.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
#[repr(C)]
pub(crate) struct Side(Option<Face>);

impl From<&Numbered> for Side {
    fn from(of: &Numbered) -> Self {
        of.side
    }
}

impl Material for Numbered {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }

    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        false
    }

    fn specialize(
        _: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        descriptor.primitive.cull_mode = key.bind_group_data.0;
        Ok(())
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
    let least = match source.alpha_mode {
        AlphaMode::Opaque => 0.0,
        AlphaMode::Mask(least) => least,
        _ => NOTHING,
    };
    Numbered {
        holes: Holes {
            place: source.uv_transform.into(),
            alpha: source.base_color.alpha(),
            least,
            channel: match source.base_color_channel {
                UvChannel::Uv0 => 0,
                UvChannel::Uv1 => 1,
            },
        },
        picture: source.base_color_texture,
        side: Side(source.cull_mode),
    }
}

/// Follows an edit of a material, because the holes in it can be others now. One that is gone would
/// keep its picture here.
fn follow_materials(
    mut events: MessageReader<AssetEvent<StandardMaterial>>,
    sources: Res<Assets<StandardMaterial>>,
    mut looks: ResMut<Looks>,
    mut numbered: ResMut<Assets<Numbered>>,
) {
    for event in events.read() {
        match event {
            AssetEvent::Added { id } | AssetEvent::Modified { id } => {
                if let Some(look) = looks.0.get(id)
                    && let Some(mut look) = numbered.get_mut(look)
                {
                    *look = like(sources.get(*id));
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
    numbered: ResMut<'w, Assets<Numbered>>,
}

impl Wardrobe<'_> {
    fn like(&mut self, source: Option<&MeshMaterial3d<StandardMaterial>>) -> Handle<Numbered> {
        let source = source.map_or_else(AssetId::default, |source| source.0.id());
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

#[cfg(test)]
mod tests {
    use bevy::color::Color;
    use bevy::material::AlphaMode;
    use bevy::pbr::StandardMaterial;

    use bevy::asset::Assets;
    use bevy::ecs::query::With;
    use bevy::pbr::MeshMaterial3d;

    use super::{Numbered, Twin, like};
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
            let mut twins = world.query_filtered::<&MeshMaterial3d<Numbered>, With<Twin>>();
            let twin = twins.single(world).expect("a twin").0.clone();
            let numbered = world.resource::<Assets<Numbered>>();
            numbered.get(&twin).expect("a material").holes.least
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

    #[test]
    fn what_can_be_seen_has_a_line() {
        for (alpha_mode, alpha, shows) in [
            (AlphaMode::Opaque, 0.0, true),
            (AlphaMode::Mask(0.5), 0.4, false),
            (AlphaMode::Mask(0.5), 0.6, true),
            (AlphaMode::Blend, 0.02, true),
            (AlphaMode::Add, 0.0, false),
        ] {
            let holes = like(Some(&StandardMaterial {
                base_color: Color::srgba(1.0, 1.0, 1.0, alpha),
                alpha_mode,
                ..StandardMaterial::default()
            }))
            .holes;
            assert_eq!(holes.alpha >= holes.least, shows, "{alpha_mode:?} {alpha}");
        }
    }
}
