// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A small project with files that nobody has to look for.

use std::fmt::{self, Write as _};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use tempfile::TempDir;
use wrensmith_link::message::{PathInProject, ProjectFolder};
use wrensmith_project::ProjectRoot;
use wrensmith_project::trust::FolderMark;

pub(crate) const TRANSFORM: &str = "bevy_transform::components::transform::Transform";

/// A folder that is gone after the test.
pub(crate) struct Project {
    _around: TempDir,
    folder: PathBuf,
}

impl Project {
    pub(crate) fn new() -> io::Result<Self> {
        let folder = tempfile::tempdir()?;
        fs::create_dir_all(folder.path().join("assets/models"))?;
        let path = folder.path().to_owned();
        Ok(Self::at(folder, &path))
    }

    /// Takes a project that is there already, and the temporary folder around it.
    pub(crate) fn at(around: TempDir, folder: &Path) -> Self {
        Self {
            _around: around,
            folder: folder.to_owned(),
        }
    }

    pub(crate) fn root(&self) -> Result<ProjectRoot, wrensmith_project::PathError> {
        ProjectRoot::open(&self.folder)
    }

    /// The folder as the app names it after the person trusted it.
    pub(crate) fn trusted(&self) -> Result<ProjectFolder, Box<dyn std::error::Error>> {
        let root = self.root()?;
        let mark = FolderMark::of(root.folder(), false).ok_or("a folder without a mark")?;
        Ok(ProjectFolder::new(root.folder(), mark)?)
    }

    pub(crate) fn path(&self, relative: &str) -> PathBuf {
        self.folder.join(relative)
    }

    pub(crate) fn write(&self, relative: &str, content: impl AsRef<[u8]>) -> io::Result<()> {
        fs::write(self.path(relative), content)
    }
}

pub(crate) fn scene(path: &str) -> PathInProject {
    PathInProject::try_from(path.to_owned()).expect("a path in a project")
}

/// The place of a thing, for a scene file.
pub(crate) fn place(x: f32, y: f32, z: f32) -> String {
    format!("{TRANSFORM} {{ translation: glam::Vec3 {{ x: {x:?}, y: {y:?}, z: {z:?} }} }}")
}

/// A flat picture in one colour, for a scene file.
pub(crate) fn sprite(colour: [f32; 3], width: f32, height: f32) -> String {
    let [red, green, blue] = colour;
    format!(
        "bevy_sprite::sprite::Sprite {{
            color: bevy_color::color::Color::Srgba(bevy_color::srgba::Srgba {{
                red: {red:?}, green: {green:?}, blue: {blue:?}, alpha: 1.0
            }}),
            custom_size: Some(glam::Vec2 {{ x: {width:?}, y: {height:?} }}),
        }}"
    )
}

/// A scene for a flat camera, with one square in the middle.
pub(crate) fn flat_scene(colour: [f32; 3]) -> String {
    format!(
        "#Camera
            bevy_camera::components::Camera2d
            --
            #Square
            {}
            {TRANSFORM}",
        sprite(colour, 100.0, 100.0)
    )
}

/// A scene with depth: cubes from a model on a grid, a light, and a camera that looks down.
pub(crate) fn deep_scene(cubes: u16) -> Result<String, fmt::Error> {
    let side = f32::from(cubes).sqrt().ceil();
    let mut text = String::from(
        "#Camera
        bevy_camera::components::Camera3d
        ",
    );
    // A turn of 45 degrees down.
    write!(
        text,
        "{TRANSFORM} {{
            translation: glam::Vec3 {{ x: 0.0, y: {height:?}, z: {height:?} }},
            rotation: glam::Quat {{ x: -0.38268343, y: 0.0, z: 0.0, w: 0.92387953 }},
        }}
        --
        #Sun
        bevy_light::directional_light::DirectionalLight {{ shadow_maps_enabled: true }}
        {TRANSFORM} {{
            rotation: glam::Quat {{ x: -0.5, y: 0.25, z: 0.0, w: 0.8291562 }},
        }}
        ",
        height = side * 1.2 + 2.0
    )?;
    for number in 0..cubes {
        let number = f32::from(number);
        let (row, column) = ((number / side).floor(), number % side);
        let half = (side - 1.0) / 2.0;
        let place = place((column - half) * 1.6, 0.0, (row - half) * 1.6);
        write!(
            text,
            "--
            #Cube{number}
            bevy_world_serialization::components::WorldAssetRoot(\"models/cube.gltf#Scene0\")
            {place}
            "
        )?;
    }
    Ok(text)
}

/// Writes a model of a cube in one colour, with its numbers in a file of its own.
pub(crate) fn write_cube(assets: &Path, colour: [f32; 3]) -> io::Result<()> {
    let axes = [[1.0_f32, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    let (mut places, mut normals, mut first) = (Vec::new(), Vec::new(), 0_u16);
    let mut corners: Vec<u8> = Vec::new();
    for (axis, normal) in axes.iter().enumerate() {
        for sign in [1.0, -1.0] {
            let (across, up) = (axes[(axis + 1) % 3], axes[(axis + 2) % 3]);
            for (a, b) in [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)] {
                for part in 0..3 {
                    let at = normal[part] * sign / 2.0 + across[part] * a * sign + up[part] * b;
                    places.extend(at.to_le_bytes());
                    normals.extend((normal[part] * sign).to_le_bytes());
                }
            }
            for corner in [0, 1, 2, 0, 2, 3] {
                corners.extend((first + corner).to_le_bytes());
            }
            first += 4;
        }
    }
    let (size, end) = (places.len(), places.len() * 2);
    let numbers = [places, normals, corners].concat();
    fs::write(assets.join("models/cube.bin"), &numbers)?;
    let [red, green, blue] = colour;
    let model = format!(
        r#"{{
  "asset": {{ "version": "2.0" }},
  "scene": 0,
  "scenes": [{{ "nodes": [0] }}],
  "nodes": [{{ "mesh": 0 }}],
  "materials": [{{ "pbrMetallicRoughness": {{
    "baseColorFactor": [{red:?}, {green:?}, {blue:?}, 1.0], "metallicFactor": 0.0
  }} }}],
  "meshes": [{{ "primitives": [{{
    "attributes": {{ "POSITION": 0, "NORMAL": 1 }}, "indices": 2, "material": 0
  }}] }}],
  "accessors": [
    {{ "bufferView": 0, "componentType": 5126, "count": 24, "type": "VEC3",
       "min": [-0.5, -0.5, -0.5], "max": [0.5, 0.5, 0.5] }},
    {{ "bufferView": 1, "componentType": 5126, "count": 24, "type": "VEC3" }},
    {{ "bufferView": 2, "componentType": 5123, "count": 36, "type": "SCALAR" }}
  ],
  "bufferViews": [
    {{ "buffer": 0, "byteOffset": 0, "byteLength": {size} }},
    {{ "buffer": 0, "byteOffset": {size}, "byteLength": {size} }},
    {{ "buffer": 0, "byteOffset": {end}, "byteLength": 72 }}
  ],
  "buffers": [{{ "uri": "cube.bin", "byteLength": {all} }}]
}}
"#,
        all = numbers.len()
    );
    fs::write(assets.join("models/cube.gltf"), model)
}
