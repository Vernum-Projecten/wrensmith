// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Pictures that would end the engine where the scene uses them.
//!
//! The graphics card refuses a flat picture where a shader wants a cube, and it refuses to draw at
//! all then. So a picture is looked at before the part of Bevy that draws hears of it.

use bevy::app::{App, PostUpdate, PreUpdate};
use bevy::asset::{
    Asset, AssetEvent, AssetEventSystems, AssetId, AssetServer, AssetTrackingSystems, Assets,
    Handle,
};
#[cfg(feature = "own")]
use bevy::ecs::change_detection::Mut;
use bevy::ecs::change_detection::{DetectChanges as _, Res, ResMut};
use bevy::ecs::component::{Component, Mutable};
use bevy::ecs::entity::Entity;
use bevy::ecs::message::MessageReader;
use bevy::ecs::schedule::IntoScheduleConfigs as _;
use bevy::ecs::system::{Commands, Local, Query, SystemParam};
#[cfg(feature = "own")]
use bevy::ecs::world::World;
use bevy::image::Image;
use bevy::light::{
    ClusteredDecal, DirectionalLightTexture, EnvironmentMapLight, FogVolume,
    GeneratedEnvironmentMapLight, IrradianceVolume, PointLightTexture, Skybox, SpotLightTexture,
};
use bevy::pbr::{Lightmap, StandardMaterial};
use bevy::reflect::{PartialReflect, Reflect, ReflectMut, ReflectRef, TypePath};
use bevy::render::render_resource::{
    TextureDimension, TextureFormat, TextureSampleType, TextureViewDimension, WgpuFeatures,
    WgpuLimits,
};
use bevy::render::renderer::RenderDevice;
use bevy::sprite::Sprite;
use bevy::sprite_render::ColorMaterial;
use wrensmith_link::Trouble;
use wrensmith_link::message::ReasonCode;

use super::problems::{Problems, file_of};

pub(super) fn add_to(app: &mut App) {
    // The things of a model are there by now, and the lights of Bevy use the pictures after this.
    let pictures = check_pictures.after(AssetEventSystems);
    app.add_systems(PostUpdate, pictures);
    check_components::<EnvironmentMapLight>(app, Shape::Cube);
    check_components::<GeneratedEnvironmentMapLight>(app, Shape::EvenCube);
    check_components::<PointLightTexture>(app, Shape::Cube);
    check_components::<Skybox>(app, Shape::Cube);
    check_components::<IrradianceVolume>(app, Shape::Volume);
    check_components::<FogVolume>(app, Shape::Volume);
    check_components::<ClusteredDecal>(app, Shape::Flat);
    check_components::<DirectionalLightTexture>(app, Shape::Flat);
    check_components::<Lightmap>(app, Shape::Flat);
    check_components::<SpotLightTexture>(app, Shape::Flat);
    check_components::<Sprite>(app, Shape::Flat);
    check_materials::<StandardMaterial>(app);
    check_materials::<ColorMaterial>(app);
}

/// The shape that a place needs.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Shape {
    Flat,
    Cube,
    /// A cube whose side is a power of two and at most 8192. Bevy panics with another one.
    EvenCube,
    Volume,
}

impl Shape {
    fn fits(self, picture: &Image) -> bool {
        let about = &picture.texture_descriptor;
        let (width, layers) = (about.size.width, about.size.depth_or_array_layers);
        // What the file says about it. Most say nothing.
        let view = picture.texture_view_descriptor.as_ref();
        let view = view.and_then(|view| view.dimension);
        let is_cube =
            view == Some(TextureViewDimension::Cube) && layers == 6 && width == about.size.height;
        match self {
            Self::Flat => match view {
                Some(view) => view == TextureViewDimension::D2,
                None => about.dimension == TextureDimension::D2 && layers == 1,
            },
            Self::Cube => is_cube,
            Self::EvenCube => is_cube && width.is_power_of_two() && width <= 8192,
            Self::Volume => about.dimension == TextureDimension::D3,
        }
    }

    /// Its name for the app, and for the user.
    const fn names(self) -> (&'static str, &'static str) {
        match self {
            Self::Flat => ("flat", "a flat picture"),
            Self::Cube => ("cube", "a picture with the six sides of a cube"),
            Self::EvenCube => (
                "cube",
                "a picture with the six sides of a cube, whose sides are a power of two and at \
                 most 8192 long",
            ),
            Self::Volume => ("volume", "a picture with depth"),
        }
    }
}

/// What the checks need to know about a picture.
#[derive(SystemParam)]
struct Pictures<'w> {
    loaded: Res<'w, Assets<Image>>,
    files: Res<'w, AssetServer>,
    problems: ResMut<'w, Problems>,
}

/// Whether a picture can stand in its place.
#[derive(Clone, Copy, Eq, PartialEq)]
enum Verdict {
    Fits,
    Wrong,
    /// The picture is still loading, or it never comes.
    Waits,
}

impl Pictures<'_> {
    fn judge(&self, picture: AssetId<Image>, shape: Shape) -> Verdict {
        match self.loaded.get(picture) {
            Some(picture) if shape.fits(picture) => Verdict::Fits,
            Some(_) => Verdict::Wrong,
            None if self.files.is_managed(picture.untyped()) => Verdict::Waits,
            None => Verdict::Fits,
        }
    }

    fn tell<T: TypePath>(&mut self, picture: AssetId<Image>, shape: Shape) {
        let file = self.files.get_path(picture.untyped());
        let (name, words) = shape.names();
        let place = T::short_type_path();
        let text =
            format!("The view leaves this picture out, because `{place}` needs {words} there.");
        let trouble = Trouble::new(ReasonCode::PictureOfWrongShape, text)
            .with(place)
            .with(name);
        self.problems.add(file.as_ref().and_then(file_of), trouble);
    }
}

/// Returns the pictures that stand in the fields of something.
fn pictures_of(place: &dyn PartialReflect) -> Vec<AssetId<Image>> {
    let ReflectRef::Struct(place) = place.reflect_ref() else {
        return Vec::new();
    };
    let fields = place.iter_fields().filter_map(|(_, field)| {
        let handle = field.try_downcast_ref::<Handle<Image>>();
        let maybe = || field.try_downcast_ref::<Option<Handle<Image>>>()?.as_ref();
        handle.or_else(maybe)
    });
    fields.map(Handle::id).collect()
}

/// Empties the fields that may be empty and hold this picture. Returns whether none is left.
fn take_out(place: &mut dyn PartialReflect, picture: AssetId<Image>) -> bool {
    if let ReflectMut::Struct(fields) = place.reflect_mut() {
        for at in 0..fields.field_len() {
            let field = fields.field_at_mut(at);
            if let Some(field) =
                field.and_then(|field| field.try_downcast_mut::<Option<Handle<Image>>>())
                && field.as_ref().is_some_and(|field| field.id() == picture)
            {
                *field = None;
            }
        }
    }
    !pictures_of(place).contains(&picture)
}

/// Takes the pictures that did not load out of every material. Bevy draws nothing of a shape while one of them is missing.
#[cfg(feature = "own")]
pub(crate) fn leave_out_missing(world: &mut World) {
    world.resource_scope(|world, mut materials: Mut<Assets<StandardMaterial>>| {
        let files = world.resource::<AssetServer>();
        let is_missing = |picture: &AssetId<Image>| files.load_state(*picture).is_failed();
        let all: Vec<_> = materials
            .iter()
            .map(|(id, one)| (id, pictures_of(one)))
            .collect();
        for (material, pictures) in all {
            for picture in pictures.into_iter().filter(is_missing) {
                if let Some(mut material) = materials.get_mut(material) {
                    take_out(material.as_partial_reflect_mut(), picture);
                }
            }
        }
    });
}

fn check_components<T>(app: &mut App, shape: Shape)
where
    T: Component<Mutability = Mutable> + Reflect + TypePath,
{
    let check = move |mut places: Query<(Entity, &mut T)>,
                      mut waiting: Local<Vec<Entity>>,
                      mut pictures: Pictures<'_>,
                      mut commands: Commands<'_, '_>| {
        let changed = places.iter_mut().filter(|(_, place)| place.is_changed());
        waiting.extend(changed.map(|(thing, _)| thing));
        waiting.retain(|thing| {
            let Ok((_, mut place)) = places.get_mut(*thing) else {
                return false;
            };
            let mut waits = false;
            for picture in pictures_of(place.as_partial_reflect()) {
                match pictures.judge(picture, shape) {
                    Verdict::Fits => {}
                    Verdict::Waits => waits = true,
                    Verdict::Wrong => {
                        pictures.tell::<T>(picture, shape);
                        if !take_out(place.as_partial_reflect_mut(), picture) {
                            commands.entity(*thing).try_remove::<T>();
                        }
                    }
                }
            }
            waits
        });
    };
    app.add_systems(PostUpdate, check.after(check_pictures));
    if shape == Shape::EvenCube {
        // Bevy looks at this one in `Update`, right after the picture arrived.
        app.add_systems(PreUpdate, check.after(AssetTrackingSystems));
    }
}

/// Every picture of a material is a flat one.
fn check_materials<T: Asset + Reflect + TypePath>(app: &mut App) {
    let check = |mut materials: ResMut<Assets<T>>,
                 mut news: MessageReader<AssetEvent<T>>,
                 mut waiting: Local<Vec<AssetId<T>>>,
                 mut pictures: Pictures<'_>| {
        waiting.extend(news.read().filter_map(|news| match news {
            AssetEvent::Added { id } | AssetEvent::Modified { id } => Some(*id),
            _ => None,
        }));
        waiting.retain(|material| {
            let Some(place) = materials.get(*material) else {
                return false;
            };
            let mut waits = false;
            for picture in pictures_of(place.as_partial_reflect()) {
                match pictures.judge(picture, Shape::Flat) {
                    Verdict::Fits => {}
                    Verdict::Waits => waits = true,
                    Verdict::Wrong => {
                        pictures.tell::<T>(picture, Shape::Flat);
                        if let Some(mut place) = materials.get_mut(*material) {
                            take_out(place.as_partial_reflect_mut(), picture);
                        }
                    }
                }
            }
            waits
        });
    };
    // Without the part that draws there are no materials either.
    if app.world().contains_resource::<Assets<T>>() {
        app.add_systems(PostUpdate, check.after(check_pictures));
    }
}

/// Removes a picture from a file that the graphics card would refuse in any place.
fn check_pictures(
    mut news: MessageReader<AssetEvent<Image>>,
    mut pictures: ResMut<Assets<Image>>,
    files: Res<AssetServer>,
    card: Option<Res<RenderDevice>>,
    mut problems: ResMut<Problems>,
) {
    for news in news.read() {
        let (AssetEvent::Added { id } | AssetEvent::Modified { id }) = news else {
            continue;
        };
        // The engine makes the others itself.
        let Some(file) = files.get_path(*id) else {
            continue;
        };
        let (limits, features) = card.as_ref().map_or_else(
            || (WgpuLimits::default(), WgpuFeatures::all()),
            |card| (card.limits(), card.features()),
        );
        let is_wrong = pictures
            .get(*id)
            .is_some_and(|picture| !can_draw(picture, &limits, features));
        if is_wrong {
            pictures.remove(*id);
            let why = "the graphics card cannot draw a picture of this size or format";
            let text = format!("The view leaves this file out, because {why}.");
            let trouble = Trouble::new(ReasonCode::FileBroken, text).with(why);
            problems.add(file_of(&file), trouble);
        }
    }
}

/// Whether the graphics card takes a picture and can use it as colours. A file can say one size
/// and hold less.
fn can_draw(picture: &Image, limits: &WgpuLimits, features: WgpuFeatures) -> bool {
    let about = &picture.texture_descriptor;
    let (size, format) = (about.size, about.format);
    let (width, height, depth) = (size.width, size.height, size.depth_or_array_layers);
    let (longest, deepest) = match about.dimension {
        TextureDimension::D1 => (limits.max_texture_dimension_1d, 1),
        TextureDimension::D2 => (
            limits.max_texture_dimension_2d,
            limits.max_texture_array_layers,
        ),
        TextureDimension::D3 => {
            let most = limits.max_texture_dimension_3d;
            (most, most)
        }
    };
    let (across, down) = format.block_dimensions();
    let is_measured = [width, height, depth].iter().all(|side| *side > 0)
        && width <= longest
        && height <= longest
        && depth <= deepest
        && width.is_multiple_of(across)
        && height.is_multiple_of(down)
        && (1..=size.max_mips(about.dimension)).contains(&about.mip_level_count);
    let is_colour = matches!(
        format.sample_type(None, Some(features)),
        Some(TextureSampleType::Float { filterable: true })
    );
    is_measured
        && is_colour
        && features.contains(format.required_features())
        && size_of(picture, format).is_some_and(|size| {
            let data = picture.data.as_ref();
            data.is_none_or(|data| u64::try_from(data.len()).is_ok_and(|real| real >= size))
        })
}

/// Returns the bytes that the graphics card reads for a picture with all its smaller copies.
fn size_of(picture: &Image, format: TextureFormat) -> Option<u64> {
    let about = &picture.texture_descriptor;
    let (across, down) = format.block_dimensions();
    let one = u64::from(format.block_copy_size(None)?);
    let mut all = 0_u64;
    for level in 0..about.mip_level_count {
        let size = about.mip_level_size(level)?;
        let (columns, rows) = (size.width.div_ceil(across), size.height.div_ceil(down));
        let blocks = u64::from(columns).checked_mul(rows.into())?;
        let blocks = blocks.checked_mul(size.depth_or_array_layers.into())?;
        all = all.checked_add(blocks.checked_mul(one)?)?;
    }
    Some(all)
}

#[cfg(test)]
mod tests;
