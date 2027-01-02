// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The small picture of what the selected camera sees.
//!
//! The cameras of the scene never draw here. So a second camera stands where the selected one stands, with the same
//! parts, and draws into a picture of its own. `picture/copy.rs` lays that one over the view.

use std::any::TypeId;

use bevy::app::{App, PostUpdate};
use bevy::asset::{AssetId, Assets, Handle};
use bevy::camera::visibility::{RenderLayers, VisibilitySystems};
use bevy::camera::{
    Camera, Camera2d, Camera3d, CameraUpdateSystems, ClearColorConfig, Exposure, ImageRenderTarget,
    Projection, RenderTarget, ScalingMode,
};
use bevy::core_pipeline::tonemapping::{DebandDither, Tonemapping};
use bevy::ecs::change_detection::{DetectChanges as _, DetectChangesMut as _, Tick};
use bevy::ecs::component::{Component, ComponentId};
use bevy::ecs::entity::{Entity, EntityCloner};
use bevy::ecs::query::With;
use bevy::ecs::reflect::AppTypeRegistry;
use bevy::ecs::schedule::IntoScheduleConfigs as _;
use bevy::ecs::world::World;
use bevy::image::Image;
use bevy::light::Atmosphere;
use bevy::math::UVec2;
use bevy::render::render_resource::{Extent3d, TextureFormat};
use bevy::render::renderer::{RenderAdapter, RenderDevice};
use bevy::render::settings::WgpuFeatures;
use bevy::render::view::Msaa;
use bevy::transform::TransformSystems;
use bevy::transform::components::GlobalTransform;
use wrensmith_link::message::PixelArea;
use wrensmith_scene::is_for_a_camera;

use super::View;
use crate::gaze::Through;
use crate::pace::Redraw;
use crate::scene::{self, ShownScene};
use crate::select::Selected;
use crate::show::{Helper, PartInGame, SkyInGame, SkyLightInGame, sky_of_a_camera};

/// How large the window of a game usually is. A flat camera shows one unit for each pixel of it.
const USUAL_WINDOW: (f32, f32) = (1280.0, 720.0);

/// The camera that draws the small picture.
#[derive(Component, Debug, PartialEq)]
struct SmallCamera {
    /// The camera of the scene.
    of: Entity,
    /// When each of its parts changed last. With other ones it has to be made anew.
    parts: Vec<(ComponentId, Tick)>,
    has_sky: bool,
}

/// Where the small picture is, and what it goes over.
#[derive(Debug, Default)]
pub(crate) struct Small {
    /// The same one for ever, see `prepare` in `view/mod.rs`.
    pub(super) picture: Option<Handle<Image>>,
    pub(super) area: Option<PixelArea>,
    is_drawn: bool,
    news: News,
}

/// Whether the graphics card still gets programs that only the small picture needs.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum News {
    #[default]
    None,
    /// The camera is new, and nothing was drawn with it.
    Begins,
    Drawn,
}

impl Small {
    /// Returns the picture that goes over the view, and where.
    pub(crate) fn shown(&self) -> Option<(AssetId<Image>, PixelArea)> {
        let picture = self.picture.as_ref().filter(|_| self.is_drawn)?;
        Some((picture.id(), self.area?))
    }

    /// Whether the camera is so new that the graphics card can lack programs for it. The view must not wait for them.
    pub(crate) fn is_new(&self) -> bool {
        self.news != News::None
    }

    /// Notes before each picture whether everything is ready that was asked for.
    pub(crate) fn go_on(&mut self, is_whole: bool) {
        if self.news == News::Drawn && is_whole {
            self.news = News::None;
        }
    }

    pub(crate) fn drew(&mut self) {
        if self.news == News::Begins {
            self.news = News::Drawn;
        }
    }
}

pub(super) fn add_to(app: &mut App) {
    app.add_systems(
        PostUpdate,
        (
            follow
                .before(CameraUpdateSystems)
                .before(TransformSystems::Propagate),
            stand_there
                .after(TransformSystems::Propagate)
                .before(VisibilitySystems::UpdateFrusta),
        ),
    );
}

/// Gives the small picture another size. Nothing is drawn without a place for it.
pub(super) fn place(world: &mut World, area: Option<PixelArea>) {
    let small = &mut world.resource_mut::<View>().small;
    if std::mem::replace(&mut small.area, area) == area {
        return;
    }
    let (Some(area), Some(handle)) = (area, small.picture.clone()) else {
        return;
    };
    let extent = Extent3d {
        width: area.size.width(),
        height: area.size.height(),
        depth_or_array_layers: 1,
    };
    let mut images = world.resource_mut::<Assets<Image>>();
    let old = images.get(&handle);
    if old.is_some_and(|image| image.texture_descriptor.size == extent) {
        return;
    }
    if let Some(mut image) = images.get_mut(&handle) {
        image.texture_descriptor.size = extent;
    }
    // Bevy looks at the size of the picture again when this changes.
    let mut cameras = world.query_filtered::<&mut Projection, With<SmallCamera>>();
    for mut lens in cameras.iter_mut(world) {
        lens.set_changed();
    }
}

/// Makes the camera of the small picture, takes it away, or gives it the lens of the selected one.
fn follow(world: &mut World) {
    let wanted = wanted(world);
    let mut cameras = world.query::<(Entity, &SmallCamera)>();
    let now = cameras.iter(world).next();
    if let (Some((camera, now)), Some(wanted)) = (now, &wanted)
        && now == wanted
    {
        return copy_lens(world, wanted.of, camera);
    }
    let old = now.map(|(camera, _)| camera);
    if old.is_none() && wanted.is_none() {
        return;
    }
    if let Some(old) = old {
        world.despawn(old);
    }
    let is_drawn = wanted.is_some_and(|wanted| make(world, wanted).is_some());
    let small = &mut world.resource_mut::<View>().small;
    small.is_drawn = is_drawn;
    small.news = if is_drawn { News::Begins } else { News::None };
    world.resource_mut::<Redraw>().ask();
}

/// Returns what the camera has to be like now, when there is a place for its picture and one camera is selected.
fn wanted(world: &mut World) -> Option<SmallCamera> {
    let view = world.resource::<View>();
    (view.small.area.is_some() && view.target.is_some()).then_some(())?;
    let scene = scene::in_view(world)?;
    let &[thing] = world.resource::<Selected>().of(scene) else {
        return None;
    };
    // The view itself shows it then.
    (world.resource::<Through>().thing() != Some(thing)).then_some(())?;
    let of = world.resource::<ShownScene>().entity_of(thing)?;
    let camera = world.get_entity(of).ok()?;
    (camera.contains::<Camera3d>() || camera.contains::<Camera2d>()).then_some(())?;
    let parts = parts_of(world, of);
    let mut skies = world.query_filtered::<(), With<Atmosphere>>();
    let has_sky = skies.iter(world).next().is_some();
    Some(SmallCamera { of, parts, has_sky })
}

/// Returns the parts of a camera that its picture depends on, without its place and its lens.
fn parts_of(world: &World, camera: Entity) -> Vec<(ComponentId, Tick)> {
    let always = [
        TypeId::of::<Camera>(),
        TypeId::of::<Camera2d>(),
        TypeId::of::<Camera3d>(),
        TypeId::of::<DebandDither>(),
        TypeId::of::<Exposure>(),
        TypeId::of::<Msaa>(),
        TypeId::of::<RenderLayers>(),
        TypeId::of::<SkyInGame>(),
        TypeId::of::<SkyLightInGame>(),
        TypeId::of::<Tonemapping>(),
    ];
    let registry = world.resource::<AppTypeRegistry>().read();
    let Ok(camera) = world.get_entity(camera) else {
        return Vec::new();
    };
    let components = camera.archetype().components().iter().copied();
    let parts = components.filter_map(|id| {
        let kind = world.components().get_info(id)?.type_id()?;
        let is_part = || {
            let info = registry.get_type_info(kind);
            info.is_some_and(|info| is_for_a_camera(info.type_path()))
        };
        (always.contains(&kind) || is_part())
            .then(|| Some((id, camera.get_change_ticks_by_id(id)?.changed)))?
    });
    parts.collect()
}

fn make(world: &mut World, like: SmallCamera) -> Option<()> {
    let handle = world.resource::<View>().small.picture.clone()?;
    let source = world.get_entity(like.of).ok()?;
    let camera = source.get::<Camera>()?;
    let clear_color = match camera.clear_color {
        // It draws over another one in the game, and here it is alone.
        ClearColorConfig::None => ClearColorConfig::Default,
        other => other,
    };
    let camera = Camera {
        clear_color,
        invert_culling: camera.invert_culling,
        ..Camera::default()
    };
    let lens = small_lens(source.get::<Projection>()?, source.get());
    let samples = source.get::<Msaa>().copied().unwrap_or_default();
    let place = source.get::<GlobalTransform>()?.compute_transform();
    let target = ImageRenderTarget {
        handle,
        scale_factor: 1.0,
    };
    let (of, parts) = (like.of, like.parts.iter().map(|(id, _)| *id));
    let not_as_it_is = [
        TypeId::of::<Camera>(),
        TypeId::of::<Msaa>(),
        TypeId::of::<SkyInGame>(),
        TypeId::of::<SkyLightInGame>(),
    ];
    let not_as_it_is = not_as_it_is.map(|kind| world.components().get_id(kind));
    let parts: Vec<_> = parts
        .filter(|id| !not_as_it_is.contains(&Some(*id)))
        .collect();
    let (sky, sky_light) = sky_of_a_camera(world, of);
    let small = (
        like,
        Helper,
        camera,
        lens,
        place,
        RenderTarget::Image(target),
        most_samples(world, samples),
    );
    let small = world.spawn(small).id();
    let mut cloner = EntityCloner::build_opt_in(world);
    cloner.without_required_components(|cloner| {
        cloner.allow_by_ids(parts);
    });
    cloner.clone_entity(of, small);
    let mut small = world.entity_mut(small);
    if let Some(sky) = sky {
        small.insert(sky);
    }
    if let Some(light) = sky_light {
        small.insert(light);
    }
    Some(())
}

/// Returns as many samples as a camera asks for, or the most below that which the graphics card can do. wgpu refuses
/// more of them, and then the whole engine ends.
fn most_samples(world: &World, wanted: Msaa) -> Msaa {
    let card = world
        .get_resource::<RenderAdapter>()
        .zip(world.get_resource::<RenderDevice>());
    let Some((adapter, device)) = card else {
        return wanted;
    };
    let features = device.features();
    // The same choice as in wgpu, `Device::describe_format_features`.
    let of_this_card = features.contains(WgpuFeatures::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES);
    let can = |format: TextureFormat, count| {
        let format = if of_this_card {
            adapter.get_texture_format_features(format)
        } else {
            format.guaranteed_format_features(features)
        };
        format.flags.sample_count_supported(count)
    };
    fewer(wanted, |count| {
        DRAWN.iter().all(|format| can(*format, count))
    })
}

/// The formats in which Bevy draws with several samples: the colours, the depth, and what some effects need.
const DRAWN: [TextureFormat; 5] = [
    TextureFormat::Rgba8UnormSrgb,
    TextureFormat::Rgba16Float,
    TextureFormat::Depth32Float,
    TextureFormat::Rgb10a2Unorm,
    TextureFormat::Rg16Float,
];

fn fewer(wanted: Msaa, can: impl Fn(u32) -> bool) -> Msaa {
    let all = [Msaa::Sample8, Msaa::Sample4, Msaa::Sample2];
    let mut all = all
        .into_iter()
        .filter(|it| it.samples() <= wanted.samples());
    all.find(|it| can(it.samples())).unwrap_or(Msaa::Off)
}

/// Returns the lens as the window of a game has it.
fn small_lens(lens: &Projection, part: Option<&PartInGame>) -> Projection {
    let mut lens = lens.clone();
    if let Projection::Orthographic(lens) = &mut lens
        && matches!(lens.scaling_mode, ScalingMode::WindowSize)
    {
        let part = part.and_then(|part| part.0);
        let part = part.map(|part| UVec2::new(part.width(), part.height()).as_vec2().into());
        let (width, height) = part.unwrap_or(USUAL_WINDOW);
        lens.scaling_mode = ScalingMode::Fixed { width, height };
    }
    lens
}

fn copy_lens(world: &mut World, of: Entity, to: Entity) {
    let part = world.entity(of).get::<PartInGame>();
    let of = world.entity(of).get_ref::<Projection>();
    let own = world.entity(to).get_ref::<Projection>();
    if let (Some(of), Some(own)) = (of, own)
        && of
            .last_changed()
            .is_newer_than(own.last_changed(), world.read_change_tick())
    {
        let lens = small_lens(&of, part);
        world.entity_mut(to).insert(lens);
    }
}

/// Puts it to where the selected camera stands, which can be in something that moves.
fn stand_there(world: &mut World) {
    let mut cameras = world.query::<(Entity, &SmallCamera)>();
    let Some((small, of)) = cameras.iter(world).next().map(|(small, it)| (small, it.of)) else {
        return;
    };
    let place = world.get::<GlobalTransform>(of).copied();
    if let (Some(place), Some(mut now)) = (place, world.get_mut::<GlobalTransform>(small)) {
        now.set_if_neq(place);
    }
}

#[cfg(test)]
mod tests {
    use bevy::camera::{Camera, Projection};
    use bevy::ecs::query::With;
    use bevy::pbr::DistanceFog;
    use bevy::transform::components::GlobalTransform;
    use wrensmith_link::message::{Input, PixelArea, PixelSize, ViewSize};
    use wrensmith_scene::Edit;

    use super::{Msaa, SmallCamera, fewer};
    use crate::input;
    use crate::tools::table::{Table, thing};

    const CAMERA: &str = "bevy_camera::components::Camera3d";
    const FOG: &str = "bevy_pbr::fog::DistanceFog";
    const LENS: &str = "bevy_camera::projection::Projection::Perspective( \
        bevy_camera::projection::PerspectiveProjection { fov: 0.5 })";

    /// Returns what the small picture is drawn with: the place, the angle of the lens, and whether there is fog.
    fn small(table: &mut Table) -> Option<(GlobalTransform, f32, bool)> {
        let world = table.app.world_mut();
        let mut all = world.query_filtered::<(
            &Camera,
            &GlobalTransform,
            &Projection,
            Option<&DistanceFog>,
        ), With<SmallCamera>>();
        let (camera, place, lens, fog) = all.iter(world).next()?;
        let Projection::Perspective(lens) = lens else {
            return None;
        };
        camera.is_active.then(|| (*place, lens.fov, fog.is_some()))
    }

    fn give_place(table: &mut Table, at: Option<PixelArea>) {
        let pixels = PixelSize::new(800, 600).expect("a size");
        let size = ViewSize::new(pixels, 1.0).expect("a scale");
        let size = size.with_camera(at);
        input::give(table.app.world_mut(), &Input::View { size });
        table.rest();
    }

    #[test]
    fn a_card_gets_no_more_samples_than_it_can_draw() {
        let four = |count| count <= 4;
        assert_eq!(fewer(Msaa::Sample8, four), Msaa::Sample4);
        assert_eq!(fewer(Msaa::Sample8, |count| count != 4), Msaa::Sample8);
        assert_eq!(fewer(Msaa::Sample2, |count| count == 4), Msaa::Off);
        assert_eq!(fewer(Msaa::Off, four), Msaa::Off);
    }

    #[test]
    fn it_follows_the_camera_in_everything_that_changes_its_picture() {
        let inner = format!(
            "{CAMERA} {FOG} {LENS} {}",
            thing("Eye", [1.0, 2.0, 3.0], "")
        );
        let holder = thing("Crane", [5.0, 0.0, 0.0], &inner);
        let mut table = Table::with(&[holder, thing("Box", [0.0; 3], "")], &["Box"]);
        let size = PixelSize::new(160, 90).expect("a size");
        let at = PixelArea::new(10, 500, size);
        give_place(&mut table, Some(at));
        assert!(small(&mut table).is_none(), "nothing is selected");

        table.select(&["Eye"]);
        table.rest();
        let eye = table.place("Eye");
        assert_eq!(small(&mut table), Some((eye, 0.5, true)));

        let (crane, eye) = (table.thing("Crane"), table.thing("Eye"));
        let set = |thing, part: &str, field: &str, value: &str| Edit::SetValue {
            things: vec![thing],
            part: part.to_owned(),
            field: field.parse().expect("a field"),
            value: value.to_owned(),
        };
        let place = "bevy_transform::components::transform::Transform";
        table.edits(vec![
            set(crane, place, "translation.x", "9.0"),
            Edit::RemovePart {
                things: vec![eye],
                part: FOG.to_owned(),
            },
        ]);
        table.rest();
        let eye = table.place("Eye");
        assert!((eye.translation().x - 10.0).abs() < 1e-5);
        assert_eq!(small(&mut table), Some((eye, 0.5, false)));

        for (things, is_drawn) in [
            (&["Box"][..], false),
            (&["Eye"], true),
            (&["Eye", "Box"], false),
        ] {
            table.select(things);
            table.rest();
            assert_eq!(small(&mut table).is_some(), is_drawn, "{things:?}");
        }
        table.select(&["Eye"]);
        give_place(&mut table, None);
        assert!(small(&mut table).is_none(), "there is no room");
        // A place over an edge of the view is none.
        give_place(&mut table, Some(PixelArea::new(700, 500, size)));
        assert!(small(&mut table).is_none());
    }

    const HALF: &str = "bevy_camera::camera::Camera { \
        viewport: core::option::Option::Some(bevy_camera::camera::Viewport { \
        physical_position: glam::UVec2 { x: 960, y: 0 }, \
        physical_size: glam::UVec2 { x: 960, y: 1080 } }) }";

    /// Bevy cuts the part to the window that it believes in, which has nothing to do with the one of the game.
    #[test]
    fn a_part_of_the_window_is_as_large_as_the_scene_says() {
        let part_of = |table: &mut Table| {
            let (path, world) = (table.path.clone(), table.app.world_mut());
            let aims = crate::select::aims_of(world, &path).expect("the cameras");
            aims.cameras.first().and_then(|camera| camera.part)
        };
        for kind in ["Camera2d", "Camera3d"] {
            for is_on in [true, false] {
                let part = HALF.replace("{ viewport", &format!("{{ is_active: {is_on}, viewport"));
                let eye = format!("#Eye bevy_camera::components::{kind} {part}");
                let mut table = Table::with(&[eye], &[]);
                for (width, height) in [(900, 700), (1600, 1200)] {
                    let pixels = PixelSize::new(width, height).expect("a size");
                    let size = ViewSize::new(pixels, 1.0).expect("a scale");
                    input::give(table.app.world_mut(), &Input::View { size });
                    table.rest();
                    let part = part_of(&mut table);
                    assert_eq!(part, PixelSize::new(960, 1080), "{kind} {is_on}");
                }
                for (value, expected) in [
                    ("2400", PixelSize::new(2400, 1080)),
                    // Nobody sees such a part, and the picture is as large as for a whole window.
                    ("0", None),
                ] {
                    let eye = table.thing("Eye");
                    table.edits(vec![Edit::SetValue {
                        things: vec![eye],
                        part: "bevy_camera::camera::Camera".to_owned(),
                        field: "viewport".parse().expect("a field"),
                        value: format!(
                            "core::option::Option::Some(bevy_camera::camera::Viewport {{ \
                             physical_size: glam::UVec2 {{ x: {value}, y: 1080 }} }})"
                        ),
                    }]);
                    table.rest();
                    assert_eq!(part_of(&mut table), expected, "{kind} {is_on}");
                }
            }
        }
    }

    #[test]
    fn a_flat_camera_for_a_part_of_the_window_shows_as_much_as_in_the_game() {
        let eye = format!("#Eye bevy_camera::components::Camera2d {HALF}");
        let mut table = Table::with(&[eye], &[]);
        let size = PixelSize::new(80, 90).expect("a size");
        give_place(&mut table, Some(PixelArea::new(10, 500, size)));
        table.select(&["Eye"]);
        table.rest();
        let world = table.app.world_mut();
        let mut lenses = world.query_filtered::<&Projection, With<SmallCamera>>();
        let Ok(Projection::Orthographic(lens)) = lenses.single(world) else {
            panic!("a flat lens");
        };
        assert!((lens.area.height() - 1080.0).abs() < 0.1, "{:?}", lens.area);
        assert!((lens.area.width() - 960.0).abs() < 0.1, "{:?}", lens.area);
    }
}
