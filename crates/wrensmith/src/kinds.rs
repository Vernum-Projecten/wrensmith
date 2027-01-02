// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Which icon and colour each kind of file and thing has, in every list of the app. `docs/design/kinds.jpg` shows them.

use std::path::Path;

use gpui_kit::assets::IconName;
use gpui_kit::component::{Icon, IconNamed};
use gpui_kit::{App, SharedString, Styled};
use wrensmith_project::assets::AssetKind;
use wrensmith_project::scenes::FileKind;

use crate::app::OwnIcon;
use crate::bevy_names;
use crate::language::Text;
use crate::theme::Family;

/// What a file, a folder or a thing in a scene is. The code editor adds what stands in code.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(crate) enum Kind {
    // Files.
    Rust,
    CargoToml,
    CargoLock,
    Toml,
    Scene,
    Shader,
    Model,
    Blender,
    Picture,
    Sound,
    Film,
    Font,
    TextFile,
    Data,
    Licence,
    ForAi,
    Git,
    File,
    // Folders. The first one is also a thing that only holds others.
    Folder,
    Assets,
    // Things in a scene.
    Empty,
    /// One with components that no other kind here stands for, such as a fog.
    Thing,
    OfTheGame,
    Sun,
    Lamp,
    Spotlight,
    AreaLight,
    Sky,
    Camera,
    Text,
    Interface,
    // Shapes.
    Cube,
    Ball,
    Capsule,
    Cylinder,
    Cone,
    Ring,
    Floor,
    Stairs,
    // Parts of a thing.
    Animation,
}

impl Kind {
    /// Tells it from the name of a file.
    pub(crate) fn of_file(path: &str) -> Self {
        match AssetKind::of(Path::new(path)) {
            AssetKind::Scene => return Self::Scene,
            AssetKind::Read(FileKind::Model) => return Self::Model,
            AssetKind::Read(FileKind::Picture) => return Self::Picture,
            AssetKind::Read(FileKind::Sound) => return Self::Sound,
            AssetKind::Read(FileKind::Font) => return Self::Font,
            _ => {}
        }
        let name = path.rsplit('/').next().unwrap_or(path).to_lowercase();
        let (stem, ending) = name.rsplit_once('.').unwrap_or((&name, ""));
        match (stem, ending) {
            ("cargo", "toml") => Self::CargoToml,
            ("cargo", "lock") => Self::CargoLock,
            ("agents" | "claude" | "gemini", "md") => Self::ForAi,
            ("", "gitignore" | "gitattributes" | "gitmodules") => Self::Git,
            _ if ["licence", "license", "copying"]
                .iter()
                .any(|it| stem.starts_with(it)) =>
            {
                Self::Licence
            }
            (_, "rs") => Self::Rust,
            (_, "toml") => Self::Toml,
            (_, "wgsl" | "glsl" | "vert" | "frag" | "comp") => Self::Shader,
            (_, "blend") => Self::Blender,
            (_, "mp4" | "webm" | "mov" | "mkv") => Self::Film,
            (_, "txt" | "md") => Self::TextFile,
            (_, "json" | "ron") => Self::Data,
            _ => Self::File,
        }
    }

    /// Tells it from a type of Bevy, by its name without the modules. Only those that say what the whole thing is.
    pub(crate) fn of_a_type(name: &str) -> Option<Self> {
        match name {
            "Camera" | "Camera2d" | "Camera3d" => Some(Self::Camera),
            "DirectionalLight" => Some(Self::Sun),
            "PointLight" => Some(Self::Lamp),
            "SpotLight" => Some(Self::Spotlight),
            "RectLight" => Some(Self::AreaLight),
            "Atmosphere" => Some(Self::Sky),
            "AudioPlayer" => Some(Self::Sound),
            "Sprite" | "ImageNode" => Some(Self::Picture),
            "Text" | "Text2d" => Some(Self::Text),
            "Node" => Some(Self::Interface),
            "WorldAssetRoot" => Some(Self::Model),
            _ => None,
        }
    }

    /// Returns what a person calls such a file, and nothing for what is no file.
    pub(crate) const fn of_a_file(self) -> Text {
        match self {
            Self::Rust => Text::new("kind.rust"),
            Self::CargoToml => Text::new("kind.cargo_toml"),
            Self::CargoLock => Text::new("kind.cargo_lock"),
            Self::Toml => Text::new("kind.toml"),
            Self::Scene => Text::new("kind.scene"),
            Self::Shader => Text::new("kind.shader"),
            Self::Model => Text::new("kind.model"),
            Self::Blender => Text::new("kind.blender"),
            Self::Picture => Text::new("kind.picture"),
            Self::Sound => Text::new("kind.sound"),
            Self::Film => Text::new("kind.film"),
            Self::Font => Text::new("kind.font"),
            Self::TextFile => Text::new("kind.text"),
            Self::Data => Text::new("kind.data"),
            Self::Licence => Text::new("kind.licence"),
            Self::ForAi => Text::new("kind.for_ai"),
            Self::Git => Text::new("kind.git"),
            _ => Text::new("kind.unknown"),
        }
    }

    /// Returns what a screen reader says of a thing in a scene, whose name can be anything. Nothing for a shape and for
    /// what only holds others, because the tree says that it opens.
    pub(crate) const fn of_a_thing(self) -> Option<Text> {
        Some(match self {
            Self::Camera => Text::new("kind.camera"),
            Self::Sun => Text::new("kind.sun"),
            Self::Lamp => Text::new("kind.lamp"),
            Self::Spotlight => Text::new("kind.spotlight"),
            Self::AreaLight => Text::new("kind.area_light"),
            Self::Sky => Text::new("kind.sky"),
            Self::Interface => Text::new("kind.interface"),
            Self::OfTheGame => Text::new("kind.of_the_game"),
            Self::Text => Text::new("kind.text"),
            Self::Scene | Self::Model | Self::Picture | Self::Sound => self.of_a_file(),
            _ => return None,
        })
    }

    const fn family(self) -> Family {
        match self {
            Self::Folder | Self::Assets => Family::Folders,
            Self::Sun | Self::Lamp | Self::Spotlight | Self::AreaLight => Family::Lights,
            Self::Camera | Self::Sky | Self::Picture | Self::Film => Family::Seen,
            Self::Sound => Family::Heard,
            Self::Scene | Self::Model | Self::Blender => Family::Scenes,
            Self::Rust | Self::CargoToml | Self::CargoLock | Self::OfTheGame => Family::Code,
            Self::Shader | Self::Animation => Family::Looks,
            _ => Family::Others,
        }
    }

    /// Returns its icon in its colour.
    pub(crate) fn icon(self, cx: &App) -> Icon {
        in_colour(self, self.family(), cx)
    }
}

/// Its icon without a colour, for a button or a tab, where the colour says what is on.
impl IconNamed for Kind {
    fn path(self) -> SharedString {
        let icon = match self {
            Self::Rust => return OwnIcon::Rust.path().into(),
            Self::Scene => return OwnIcon::Scene.path().into(),
            Self::Assets => return OwnIcon::FolderAssets.path().into(),
            Self::AreaLight => return OwnIcon::AreaLight.path().into(),
            Self::CargoToml => IconName::Package,
            Self::CargoLock => IconName::FileLock,
            Self::Toml => IconName::SlidersHorizontal,
            Self::Shader => IconName::Blend,
            Self::Model => IconName::ChessKnight,
            Self::Blender => IconName::FileBox,
            Self::Picture => IconName::Image,
            Self::Sound => IconName::Volume2,
            Self::Film => IconName::Film,
            Self::Font => IconName::CaseSensitive,
            Self::TextFile => IconName::FileText,
            Self::Data => IconName::Braces,
            Self::Licence => IconName::Scale,
            Self::ForAi => IconName::Bot,
            Self::Git => IconName::GitBranch,
            Self::File => IconName::File,
            Self::Folder => IconName::Folder,
            Self::Empty => IconName::SquareDashed,
            Self::Thing => IconName::Component,
            Self::OfTheGame => IconName::CodeXml,
            Self::Sun => IconName::Sun,
            Self::Lamp => IconName::Lightbulb,
            Self::Spotlight => IconName::Spotlight,
            Self::Sky => IconName::CloudSun,
            Self::Camera => IconName::Video,
            Self::Text => IconName::Type,
            Self::Interface => IconName::PanelTop,
            Self::Cube => IconName::Box,
            Self::Ball => IconName::Circle,
            Self::Capsule => IconName::Pill,
            Self::Cylinder => IconName::Cylinder,
            Self::Cone => IconName::Cone,
            Self::Ring => IconName::Torus,
            Self::Floor => IconName::Square,
            Self::Stairs => IconName::ChartNoAxesColumnIncreasing,
            Self::Animation => IconName::Spline,
        };
        icon.path()
    }
}

/// Returns the icon of a group of Bevy's parts, by the key that `data/bevy/parts.toml` gives it.
pub(crate) fn of_a_group(group: &str, cx: &App) -> Icon {
    let icon = match group {
        "look" => return Kind::Cube.icon(cx),
        "light" => return Kind::Sun.icon(cx),
        "camera" => return Kind::Camera.icon(cx),
        "sound" => return Kind::Sound.icon(cx),
        "animation" => return Kind::Animation.icon(cx),
        "text" => return Kind::Text.icon(cx),
        "menus" => return Kind::Interface.icon(cx),
        "scenes" => return Kind::Scene.icon(cx),
        "place" => IconName::Move,
        "effects" => IconName::Eye,
        "controls" => IconName::SlidersHorizontal,
        "input" => IconName::MousePointer2,
        "states" => IconName::Play,
        // Nearly all of them draw lines to look at, such as the triangles of a shape.
        "tests" => IconName::Grid3x3,
        _ => IconName::Settings,
    };
    in_colour(icon, Family::Others, cx)
}

fn in_colour(icon: impl IconNamed, family: Family, cx: &App) -> Icon {
    let icon = Icon::new(icon);
    match family.colour(cx) {
        Some(colour) => icon.text_color(colour),
        None => icon,
    }
}

/// Returns the icon of a part of a thing, by its whole name in the code.
pub(crate) fn of_a_part(part: &str, cx: &App) -> Icon {
    if is_of_the_game(part) {
        return Kind::OfTheGame.icon(cx);
    }
    match Kind::of_a_type(part.rsplit("::").next().unwrap_or(part)) {
        Some(kind) => kind.icon(cx),
        // Its group has the sign for moving.
        None if part == "bevy_camera::visibility::Visibility" => {
            in_colour(IconName::Eye, Family::Others, cx)
        }
        None => of_a_group(bevy_names::part(part).map_or("", |part| &part.group), cx),
    }
}

/// Whether the code of the game has this part, and not Bevy. Before a template stands `@` or `~`.
pub(crate) fn is_of_the_game(part: &str) -> bool {
    let home = part.trim_start_matches(['@', '~']).split_once("::");
    home.is_some_and(|(home, _)| !home.starts_with("bevy"))
}

/// Returns the kind of the file that a part brings in, such as `:"trees/oak.bsn"`. Nothing for every other part.
pub(crate) fn of_another_file(part: &str) -> Option<Kind> {
    let file = part.strip_prefix([':', '@'])?.strip_prefix('"')?;
    // A part of the file can stand behind it, such as `#Scene0`.
    let file = file.split(['#', '"']).next()?;
    Some(match Kind::of_file(file) {
        Kind::Model => Kind::Model,
        _ => Kind::Scene,
    })
}

#[cfg(test)]
mod tests {
    use super::{Kind, is_of_the_game, of_another_file};

    #[test]
    fn the_name_of_a_file_says_what_it_is() {
        let all = [
            ("src/main.rs", Kind::Rust),
            ("Cargo.toml", Kind::CargoToml),
            ("Cargo.lock", Kind::CargoLock),
            ("rustfmt.toml", Kind::Toml),
            ("levels/Island.BSN", Kind::Scene),
            ("water.wgsl", Kind::Shader),
            ("fox.glb", Kind::Model),
            ("fox.blend", Kind::Blender),
            ("fox.png", Kind::Picture),
            ("wind.ogg", Kind::Sound),
            ("intro.mp4", Kind::Film),
            ("title.ttf", Kind::Font),
            ("README.md", Kind::TextFile),
            ("items.ron", Kind::Data),
            ("LICENSE-MIT", Kind::Licence),
            ("AGENTS.md", Kind::ForAi),
            (".gitignore", Kind::Git),
            ("fox.glb.bak", Kind::File),
            ("no ending", Kind::File),
        ];
        for (name, kind) in all {
            assert_eq!(Kind::of_file(name), kind, "{name}");
        }
    }

    #[test]
    fn a_part_says_whether_it_is_of_bevy_of_the_game_or_another_file() {
        for (part, ours) in [
            ("village::House", true),
            ("@village::House", true),
            ("~bevy_light::PointLight", false),
            ("bevy_transform::components::transform::Transform", false),
            ("Transform", false),
        ] {
            assert_eq!(is_of_the_game(part), ours, "{part}");
        }
        assert_eq!(of_another_file(":\"a/oak.bsn\""), Some(Kind::Scene));
        assert_eq!(of_another_file("@\"fox.glb#Scene0\""), Some(Kind::Model));
        assert_eq!(of_another_file("@village::House"), None);
    }
}
