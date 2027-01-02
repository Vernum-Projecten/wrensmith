// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a person can add to a scene in 3D, and how each one is written in the file.

use std::fmt;

use gpui_kit::assets::IconName;
use gpui_kit::component::ActiveTheme;
use gpui_kit::{App, Hsla};
use wrensmith_link::message::{CameraStand, Position, SceneText, ViewState};
use wrensmith_project::shapes;

use crate::bevy_names::{MATERIAL, MESH};
use crate::language::Text;

const TRANSFORM: &str = "bevy_transform::components::transform::Transform";
const CAMERA: &str = "bevy_camera::components::Camera3d";

/// A group of things, and a heading of the list.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Group {
    /// What this person added last. Each of them has another group too.
    Lately,
    Shapes,
    Lights,
    Cameras,
    Sky,
    Project,
    /// What needs no group, such as an empty thing.
    Others,
}

impl Group {
    pub(super) const ALL: [Self; 7] = [
        Self::Lately,
        Self::Shapes,
        Self::Lights,
        Self::Cameras,
        Self::Sky,
        Self::Project,
        Self::Others,
    ];

    pub(super) fn name(self) -> Text {
        match self {
            Self::Lately => Text::new("add.lately"),
            Self::Shapes => Text::new("add.shapes"),
            Self::Lights => Text::new("add.lights"),
            Self::Cameras => Text::new("add.cameras"),
            Self::Sky => Text::new("add.sky"),
            Self::Project => Text::new("add.from_project"),
            Self::Others => Text::new("add.others"),
        }
    }

    pub(super) const fn icon(self) -> IconName {
        match self {
            Self::Lately => IconName::Clock,
            Self::Shapes | Self::Others => IconName::Box,
            Self::Lights => IconName::Sun,
            Self::Cameras => IconName::Video,
            Self::Sky => IconName::CloudSun,
            Self::Project => IconName::Folder,
        }
    }

    /// Returns the colour of its icon, which is the one of the tree.
    pub(super) fn colour(self, cx: &App) -> Hsla {
        let theme = cx.theme();
        match self {
            Self::Shapes => theme.blue,
            Self::Lights | Self::Project => theme.yellow,
            Self::Cameras | Self::Sky => theme.cyan,
            Self::Lately | Self::Others => theme.muted_foreground,
        }
    }
}

/// One thing that a person can add.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Thing {
    Cube,
    Ball,
    Capsule,
    Cylinder,
    Cone,
    Ring,
    Floor,
    Stairs,
    Sky,
    Sun,
    Lamp,
    Spotlight,
    Camera,
}

impl Thing {
    pub(super) const ALL: [Self; 13] = [
        Self::Cube,
        Self::Ball,
        Self::Capsule,
        Self::Cylinder,
        Self::Cone,
        Self::Ring,
        Self::Floor,
        Self::Stairs,
        Self::Sky,
        Self::Sun,
        Self::Lamp,
        Self::Spotlight,
        Self::Camera,
    ];

    pub(super) fn name(self) -> Text {
        match self {
            Self::Cube => Text::new("add.cube"),
            Self::Ball => Text::new("add.ball"),
            Self::Capsule => Text::new("add.capsule"),
            Self::Cylinder => Text::new("add.cylinder"),
            Self::Cone => Text::new("add.cone"),
            Self::Ring => Text::new("add.ring"),
            Self::Floor => Text::new("add.floor"),
            Self::Stairs => Text::new("add.stairs"),
            Self::Sky => Text::new("add.sky"),
            Self::Sun => Text::new("add.sun"),
            Self::Lamp => Text::new("add.lamp"),
            Self::Spotlight => Text::new("add.spotlight"),
            Self::Camera => Text::new("add.camera"),
        }
    }

    pub(super) const fn group(self) -> Group {
        match self {
            Self::Sky => Group::Sky,
            Self::Sun | Self::Lamp | Self::Spotlight => Group::Lights,
            Self::Camera => Group::Cameras,
            _ => Group::Shapes,
        }
    }

    /// Returns what Bevy and other programs call it. These words are English in every language.
    pub(super) const fn other_names(self) -> &'static [&'static str] {
        match self {
            Self::Cube => &["Cuboid", "box"],
            Self::Ball => &["Sphere"],
            Self::Capsule => &["Capsule3d", "pill"],
            Self::Cylinder => &["Cylinder"],
            Self::Cone => &["Cone"],
            Self::Ring => &["Torus", "donut"],
            Self::Floor => &["Plane3d", "ground"],
            Self::Stairs => &["steps"],
            Self::Sky => &["Atmosphere", "air"],
            Self::Sun => &["DirectionalLight", "directional light"],
            Self::Lamp => &["PointLight", "point light", "bulb"],
            Self::Spotlight => &["SpotLight", "spot light"],
            Self::Camera => &["Camera3d"],
        }
    }

    pub(super) const fn icon(self) -> IconName {
        match self {
            Self::Cube => IconName::Box,
            Self::Ball => IconName::Circle,
            Self::Capsule => IconName::Pill,
            Self::Cylinder => IconName::Cylinder,
            Self::Cone => IconName::Cone,
            Self::Ring => IconName::Torus,
            Self::Floor => IconName::Square,
            Self::Stairs => IconName::ChartNoAxesColumnIncreasing,
            Self::Sky => IconName::CloudSun,
            Self::Sun => IconName::Sun,
            Self::Lamp => IconName::Lightbulb,
            Self::Spotlight => IconName::Spotlight,
            Self::Camera => IconName::Video,
        }
    }

    /// Whether it needs the file with the shapes.
    pub(super) const fn needs_shapes(self) -> bool {
        matches!(self.group(), Group::Shapes)
    }

    /// Whether it stands on what is there already. A floor goes below that, and a light hangs over it.
    pub(super) const fn stands(self) -> bool {
        self.needs_shapes() && !matches!(self, Self::Floor)
    }

    /// Returns how high its middle stands above the ground, so that nothing sinks into it.
    const fn height(self) -> f32 {
        match self {
            Self::Floor => 0.,
            Self::Ring => 0.125,
            Self::Camera => 1.5,
            Self::Lamp => 2.,
            Self::Sun | Self::Spotlight => 3.,
            _ => 0.5,
        }
    }

    /// Writes the thing as in a scene file. A camera beside another one starts switched off, because a game
    /// draws with one.
    pub(super) fn written(self, on: Ground, has_camera: bool) -> SceneText {
        let what = match self {
            // It is the middle of the planet, so it stands nowhere in the scene.
            Self::Sky => return "#Sky bevy_light::atmosphere::Atmosphere".into(),
            Self::Sun => {
                "bevy_light::directional_light::DirectionalLight { shadow_maps_enabled: true }"
                    .to_owned()
            }
            Self::Lamp => "bevy_light::point_light::PointLight".to_owned(),
            Self::Spotlight => "bevy_light::spot_light::SpotLight".to_owned(),
            Self::Camera if has_camera => {
                format!("{CAMERA} bevy_camera::camera::Camera {{ is_active: false }}")
            }
            Self::Camera => CAMERA.to_owned(),
            shape => {
                // The file has them in the order of the list.
                let number = Self::ALL.iter().take_while(|it| **it != shape).count();
                format!("{} {}", mesh(number), material())
            }
        };
        // Without one, a light shines along the ground.
        let turn = match self {
            // From above and from the side.
            Self::Sun => {
                ", rotation: glam::Quat { x: -0.43046, y: 0.22414, z: 0.11208, w: 0.86719 }"
            }
            // Straight down.
            Self::Spotlight => {
                ", rotation: glam::Quat { x: -0.70710677, y: 0.0, z: 0.0, w: 0.70710677 }"
            }
            _ => "",
        };
        let place = on.written(self.height(), turn);
        format!("#{self:?} {what} {place}").into()
    }
}

fn mesh(number: usize) -> String {
    let file = shapes::FILE_IN_ASSETS;
    format!("{MESH}(\"{file}#Mesh{number}/Primitive0\")")
}

/// Writes the shape of a cube, which is the first one in the file.
pub(in crate::scenes) fn cube() -> String {
    mesh(0)
}

/// Writes the material that all our shapes have at first.
pub(in crate::scenes) fn material() -> String {
    let file = shapes::FILE_IN_ASSETS;
    format!("{MATERIAL}(\"{file}#Material0/std\")")
}

/// Writes a thing that only has a place. Others can go into it, and they show.
pub(super) fn empty(on: Ground) -> SceneText {
    let place = on.written(0., "");
    format!("#Empty {place} bevy_camera::visibility::Visibility::Inherited").into()
}

/// Whether a thing of a scene with these parts is a camera.
pub(super) fn is_camera(parts: &[SceneText]) -> bool {
    parts.iter().any(|part| part.as_str() == CAMERA)
}

/// A number with at most three decimals, as a person would type it.
struct Number(f32);

impl fmt::Display for Number {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = format!("{:.3}", self.0);
        let text = text.trim_end_matches('0');
        let text = if text == "-0." { "0." } else { text };
        f.write_str(text)?;
        if text.ends_with('.') {
            f.write_str("0")?;
        }
        Ok(())
    }
}

/// The place that a new thing stands on.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Ground {
    x: f32,
    y: f32,
    z: f32,
}

impl Ground {
    /// Writes the place of a thing that stands this high above it. `turn` can have more values.
    pub(super) fn written(self, height: f32, turn: &str) -> String {
        let Self { x, y, z } = self;
        format!(
            "{TRANSFORM} {{ translation: glam::Vec3 {{ x: {}, y: {}, z: {} }}{turn} }}",
            Number(x),
            Number(y + height),
            Number(z)
        )
    }

    /// Returns where the middle of the view meets the ground. When that is far behind what the camera looks at,
    /// or nowhere, it is the place that the camera looks at.
    /// In a flat scene it is at the height 0 of what is drawn over each other, where other things are too.
    pub(super) fn in_view(view: &ViewState) -> Self {
        let [x, y, z] = view.camera.target.get();
        if view.is_flat {
            return Self { x, y, z: 0. };
        }
        Self::where_it_meets(view.camera).unwrap_or(Self { x, y, z })
    }

    /// Returns where the middle of the view meets the ground, when that is not far behind what the camera looks at.
    pub(super) fn where_it_meets(camera: CameraStand) -> Option<Self> {
        let ([ax, ay, az], [tx, ty, tz]) = (camera.at.get(), camera.target.get());
        let way = ay / (ay - ty);
        (way.is_finite() && way > 0. && way <= FAR).then(|| Self {
            x: (tx - ax).mul_add(way, ax),
            y: 0.,
            z: (tz - az).mul_add(way, az),
        })
    }
}

impl Ground {
    pub(super) const fn at_height(self, y: f32) -> Self {
        Self { y, ..self }
    }
}

impl From<Position> for Ground {
    fn from(place: Position) -> Self {
        let [x, y, z] = place.get();
        Self { x, y, z }
    }
}

impl From<Ground> for Option<Position> {
    fn from(Ground { x, y, z }: Ground) -> Self {
        Position::new(x, y, z)
    }
}

/// How many times farther than what the camera looks at the ground may be.
const FAR: f32 = 3.;

#[cfg(test)]
mod tests {
    use wrensmith_link::message::{CameraStand, Position, ViewState};

    use super::{Ground, Number, Thing};

    fn looks(at: [f32; 3], target: [f32; 3]) -> Ground {
        let place = |[x, y, z]: [f32; 3]| Position::new(x, y, z).unwrap();
        let mut view = ViewState::default();
        view.camera = CameraStand {
            at: place(at),
            target: place(target),
        };
        Ground::in_view(&view)
    }

    #[test]
    fn a_new_thing_stands_on_the_ground_in_the_middle_of_the_view() {
        let ground = |x, y, z| Ground { x, y, z };
        assert_eq!(looks([0., 4., 4.], [0., 2., 2.]), ground(0., 0., 0.));
        assert_eq!(looks([1., 4., 0.], [1., 0., 2.]), ground(1., 0., 2.));
        // To the sky, along the ground, and from below.
        assert_eq!(looks([0., 1., 0.], [0., 3., 5.]), ground(0., 3., 5.));
        assert_eq!(looks([0., 1., 0.], [7., 1., 0.]), ground(7., 1., 0.));
        assert_eq!(looks([0., -4., 0.], [0., -2., 1.]), ground(0., 0., 2.));
        // The ground is there, and much too far away.
        assert_eq!(looks([0., 1., 0.], [0., 0.9, 5.]), ground(0., 0.9, 5.));
    }

    #[test]
    fn numbers_are_short_and_have_a_point() {
        for (number, text) in [
            (0., "0.0"),
            (-0.0001, "0.0"),
            (1.5, "1.5"),
            (-12.3456, "-12.346"),
            (0.125, "0.125"),
            (100., "100.0"),
        ] {
            assert_eq!(Number(number).to_string(), text);
        }
    }

    /// Another test opens this file with the real engine, and so Bevy knows each part of it.
    #[test]
    fn each_thing_is_written_as_in_the_file_for_the_engine() {
        let things = Thing::ALL.iter().zip(0_u8..).map(|(thing, number)| {
            let (column, row) = (f32::from(number & 3), f32::from(number >> 2));
            let on = Ground {
                x: column.mul_add(1.5, -2.25),
                y: 0.,
                z: row.mul_add(1.5, -1.5),
            };
            thing.written(on, true).into_string()
        });
        let all = things.collect::<Vec<_>>().join("\n--\n");
        let file = include_str!("all.bsn").replace("\r\n", "\n");
        assert_eq!(all, file.trim_end(), "\n{all}\n");
    }

    #[test]
    fn a_camera_beside_another_one_starts_switched_off() {
        let written = |has_camera| {
            let text = Thing::Camera.written(Ground::default(), has_camera);
            text.as_str().contains("is_active: false")
        };
        assert!(!written(false) && written(true));
    }
}
