// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a glTF model asks for, before Bevy makes anything of it.
//!
//! The numbers in such a file can stand for far more than its size: a part that stands in many
//! places, values that no data stands behind, one picture for many textures. Bevy believes them.

#[cfg(test)]
mod tests;

use std::borrow::Cow;
use std::collections::BTreeMap;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use bevy::gltf::gltf::Glb;
use bevy::gltf::gltf::json::accessor::{Accessor, ComponentType, Type};
use bevy::gltf::gltf::json::extras::RawValue;
use bevy::gltf::gltf::json::mesh::{Mesh, Primitive, Semantic};
use bevy::gltf::gltf::json::scene::Node;
use bevy::gltf::gltf::json::validation::Checked;
use bevy::gltf::gltf::json::{Index, Root, deserialize};
use percent_encoding::percent_decode_str;

use super::limits::{Beyond, MEBIBYTE};
use super::picture::check_picture;

/// The deepest that the parts of a model stand inside each other. Bevy calls itself for each one.
const DEEPEST: usize = 256;

/// The most parts that all scenes of a model make, as many as a scene may have. A part with two
/// places doubles what is in it, so 34 parts could make thousands of millions.
const MOST_PARTS: u64 = 1_000_000;

/// The most that a whole model unpacks to, 8 GiB. That is a hundred textures of 4096 by 4096 with
/// room for shapes, and more than most graphics cards hold.
const LARGEST_MODEL: u64 = 8192 * MEBIBYTE;

/// The most that values without data of their own take, 256 MiB. A model may say that everything
/// is zero but for a few values, which is meant for small changes of a shape.
const MOST_WITHOUT_DATA: u64 = 256 * MEBIBYTE;

/// About what a part takes in the world, in the scene that Bevy makes and on the way to the
/// graphics card, 4 KiB.
const ONE_PART: u64 = 4096;

/// What a joint takes for each piece of a shape that it moves: its number, and its place now and in
/// the picture before.
const ONE_JOINT: u64 = 8 + 2 * 64;

/// What a change of a shape takes for each of its points. Bevy keeps nine numbers of four bytes,
/// also for the ones that the file leaves out.
const ONE_CHANGE: u64 = 36;

/// The files beside the model.
pub(super) trait Beside {
    /// Returns how large a file is, if it can be found.
    fn size(&self, name: &str) -> Option<u64>;
    /// Reads a file.
    fn read(&self, name: &str) -> Option<Vec<u8>>;
    /// Hears of a picture that stands in a file of its own.
    fn note_picture(&self, name: &str);
}

/// What a model takes.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) struct Sizes {
    /// The data in it and beside it, which its reader holds until it is done.
    pub(super) data: u64,
    /// The things, shapes and pictures that are made of it.
    pub(super) made: u64,
}

/// Refuses a model that asks for too much.
///
/// Every file comes here, because the settings beside it can call any file a model. What is no
/// model, or a broken one, is for its reader to judge.
pub(super) fn check_model(
    bytes: &[u8],
    longest: u32,
    beside: &impl Beside,
) -> Result<Sizes, Beyond> {
    let binary = Glb::from_slice(bytes).ok();
    let text = binary.as_ref().map_or(bytes, |binary| &*binary.json);
    if text.trim_ascii_start().first() != Some(&b'{') {
        return Ok(Sizes::default());
    }
    // The same reader as in Bevy, so both see the same model.
    let Ok(root) = deserialize::from_slice::<Root>(text) else {
        return Ok(Sizes::default());
    };
    let data = binary.as_ref().and_then(|binary| binary.bin.as_deref());
    let model = Model { root, data, beside };
    let parts = model.check_tree()?;
    let sizes = Sizes {
        data: model.check_buffers()?,
        made: [parts, model.check_values()?, model.check_pictures(longest)?]
            .into_iter()
            .fold(0, u64::saturating_add),
    };
    if sizes.data.saturating_add(sizes.made) > LARGEST_MODEL {
        return Err(Beyond::Model {
            most: LARGEST_MODEL,
        });
    }
    Ok(sizes)
}

/// It counts more than its data holds.
const MISFIT: Beyond = Beyond::ModelMisfit {
    most: LARGEST_MODEL,
};

/// What Bevy makes for a part in one place, with all that is in it.
#[derive(Clone, Copy, Default)]
struct Takes {
    parts: u64,
    /// What it takes beside [`ONE_PART`]. Bevy copies names and notes for each place.
    bytes: u64,
}

impl Takes {
    const fn and(self, other: Self) -> Self {
        Self {
            parts: self.parts.saturating_add(other.parts),
            bytes: self.bytes.saturating_add(other.bytes),
        }
    }
}

/// Returns the length of a name, or of the notes of a part.
fn text(text: Option<&impl Text>) -> u64 {
    text.map_or(0, |text| length(text.text().as_bytes()))
}

trait Text {
    fn text(&self) -> &str;
}

impl Text for String {
    fn text(&self) -> &str {
        self
    }
}

impl Text for Box<RawValue> {
    fn text(&self) -> &str {
        self.get()
    }
}

struct Model<'a, B> {
    root: Root,
    /// The data in the same file, which only a `.glb` file has.
    data: Option<&'a [u8]>,
    beside: &'a B,
}

impl<B: Beside> Model<'_, B> {
    /// Checks that no part stands inside itself, and not too deep. Returns what the parts take that
    /// all scenes of the model make.
    ///
    /// In glTF each part has one place. Bevy also draws a part that has more of them, once for
    /// each, and models that many people use have such parts. So all places count.
    fn check_tree(&self) -> Result<u64, Beyond> {
        let nodes = &self.root.nodes;
        let children = |node: usize| {
            let children = nodes.get(node).and_then(|node| node.children.as_ref());
            let children = children.into_iter().flatten().map(Index::value);
            children.filter(|child| *child < nodes.len())
        };
        let takes = self.what_nodes_take();
        // Bevy keeps the names on the way to each part, to find what a movement moves.
        let has_movements = !self.root.animations.is_empty();
        let mut ways = vec![0_u64; nodes.len()];
        // For each part, the places that are not looked at yet and how deep the deepest one is.
        let mut places = vec![(0_usize, 1_usize); nodes.len()];
        for child in (0..nodes.len()).flat_map(children) {
            if let Some((left, _)) = places.get_mut(child) {
                *left = left.saturating_add(1);
            }
        }
        let outside = places.iter().enumerate();
        let outside = outside.filter_map(|(node, (left, _))| (*left == 0).then_some(node));
        // Each part comes after all that hold it. One in a circle never comes.
        let mut order: Vec<usize> = outside.collect();
        let mut next = 0;
        while let Some(node) = order.get(next).copied() {
            next = next.saturating_add(1);
            let depth = places.get(node).map_or(1, |(_, depth)| *depth);
            if depth > DEEPEST {
                return Err(Beyond::Depth { most: DEEPEST });
            }
            let name = nodes.get(node).map_or(0, |node| text(node.name.as_ref()));
            let way = ways.get_mut(node).map_or(0, |way| {
                *way = way.saturating_add(name);
                *way
            });
            for child in children(node) {
                if let Some(longest) = ways.get_mut(child) {
                    *longest = way.max(*longest);
                }
                if let Some((left, deepest)) = places.get_mut(child) {
                    *deepest = depth.saturating_add(1).max(*deepest);
                    *left = left.saturating_sub(1);
                    if *left == 0 {
                        order.push(child);
                    }
                }
            }
        }
        if order.len() < nodes.len() {
            return Err(Beyond::Circle);
        }
        let mut all = vec![Takes::default(); nodes.len()];
        for node in order.into_iter().rev() {
            let below = children(node).filter_map(|child| all.get(child).copied());
            let own = takes.get(node).copied().unwrap_or_default();
            let with_below = below.fold(own, Takes::and);
            if let Some(all) = all.get_mut(node) {
                *all = with_below;
            }
        }
        let outside = self.root.scenes.iter().flat_map(|scene| &scene.nodes);
        let outside = outside.filter_map(|node| all.get(node.value()).copied());
        let Takes { parts, bytes } = outside.fold(Takes::default(), Takes::and);
        if parts > MOST_PARTS {
            return Err(Beyond::Parts {
                parts,
                most: MOST_PARTS,
            });
        }
        let ways = ways.into_iter().filter(|_| has_movements);
        // Bevy also keeps each shape once by itself, with its texts.
        let shapes = self.root.meshes.iter().map(|mesh| self.shape(mesh).bytes);
        let bytes = ways.chain(shapes).fold(bytes, u64::saturating_add);
        Ok(parts.saturating_mul(ONE_PART).saturating_add(bytes))
    }

    /// Returns for each node what Bevy makes for it in one place: a part for itself, one for each
    /// piece of its shape and one for its light.
    fn what_nodes_take(&self) -> Vec<Takes> {
        // Many nodes can have the same shape.
        let shapes: Vec<Takes> = self
            .root
            .meshes
            .iter()
            .map(|mesh| self.shape(mesh))
            .collect();
        let nodes = self.root.nodes.iter().map(|node| {
            let own = Takes {
                parts: 1,
                bytes: text(node.name.as_ref()).saturating_add(text(node.extras.as_ref())),
            };
            let shape = node.mesh.and_then(|shape| shapes.get(shape.value()));
            let shape = shape.copied().unwrap_or_default();
            let skin = node.skin.and_then(|skin| self.root.get(skin));
            let joints = skin.map_or(0, |skin| length(&skin.joints));
            let joints = joints.saturating_mul(ONE_JOINT);
            let skin = Takes {
                parts: 0,
                bytes: joints.saturating_mul(shape.parts),
            };
            own.and(shape).and(skin).and(self.light(node))
        });
        nodes.collect()
    }

    fn shape(&self, mesh: &Mesh) -> Takes {
        let own = text(mesh.name.as_ref()).saturating_mul(2);
        let own = own.saturating_add(text(mesh.extras.as_ref()));
        let pieces = mesh.primitives.iter().map(|piece| {
            let look = piece.material.and_then(|look| self.root.get(look));
            // Bevy puts both names together, and also keeps each one.
            let look = look.map_or(0, |look| {
                let name = text(look.name.as_ref()).saturating_mul(2);
                name.saturating_add(text(look.extras.as_ref()))
            });
            Takes {
                parts: 1,
                bytes: [own, text(piece.extras.as_ref()), look]
                    .into_iter()
                    .fold(0, u64::saturating_add),
            }
        });
        let first = mesh.primitives.first();
        let changes = first.and_then(|piece| piece.targets.as_ref());
        let changes = changes.map_or(0, |changes| length(changes));
        let weights = mesh.weights.as_ref().map_or(0, |weights| length(weights));
        let weights = Takes {
            parts: 0,
            bytes: changes.max(weights).saturating_mul(4),
        };
        pieces.fold(weights, Takes::and)
    }

    fn light(&self, node: &Node) -> Takes {
        let light = node.extensions.as_ref();
        let light = light.and_then(|more| more.khr_lights_punctual.as_ref());
        let Some(light) = light else {
            return Takes::default();
        };
        let light = self.root.get(light.light);
        Takes {
            parts: 1,
            bytes: light.map_or(0, |light| {
                text(light.name.as_ref()).saturating_add(text(light.extras.as_ref()))
            }),
        }
    }

    /// Returns how much the data takes. Bevy reads a file again for each buffer that names it.
    fn check_buffers(&self) -> Result<u64, Beyond> {
        let mut all = 0_u64;
        for buffer in &self.root.buffers {
            let real = match buffer.uri.as_deref().map(Source::of) {
                None => self.data.map(length),
                Some(Source::Here(bytes)) => bytes.as_deref().map(length),
                Some(Source::Beside(name)) => self.beside.size(&name),
            };
            // Its reader says when a file is missing.
            if real.is_some_and(|real| real < buffer.byte_length.0) {
                return Err(MISFIT);
            }
            all = all.saturating_add(real.unwrap_or(0));
        }
        for view in &self.root.buffer_views {
            let start = view.byte_offset.map_or(0, |start| start.0);
            let end = start.saturating_add(view.byte_length.0);
            let buffer = self.root.get(view.buffer);
            if buffer.is_some_and(|buffer| end > buffer.byte_length.0) {
                return Err(MISFIT);
            }
        }
        Ok(all)
    }

    /// Returns how much memory all shapes, movements and skins take.
    fn check_values(&self) -> Result<u64, Beyond> {
        let mut without_data = 0_u64;
        for accessor in &self.root.accessors {
            let (count, one) = (accessor.count.0, size_of_one(accessor));
            let sparse = accessor.sparse.as_ref().map_or(0, |sparse| sparse.count.0);
            if sparse > count {
                return Err(MISFIT);
            }
            let view = accessor.buffer_view.and_then(|view| self.root.get(view));
            let Some(view) = view else {
                without_data = without_data.saturating_add(count.saturating_mul(one));
                continue;
            };
            let step = view.byte_stride.map(|step| u64::try_from(step.0));
            let step = step.and_then(Result::ok).unwrap_or(one);
            let start = accessor.byte_offset.map_or(0, |start| start.0);
            let last = count.saturating_sub(1).saturating_mul(step);
            let end = start.saturating_add(last).saturating_add(one);
            // Without a step every value would be the same few bytes.
            if count > 0 && (end > view.byte_length.0 || step < one) {
                return Err(MISFIT);
            }
        }
        if without_data > MOST_WITHOUT_DATA {
            return Err(Beyond::Model {
                most: MOST_WITHOUT_DATA,
            });
        }
        // Bevy reads the values again for each part that names them.
        let shapes = self.root.meshes.iter().flat_map(|mesh| &mesh.primitives);
        let shapes = shapes.map(|shape| self.size_of_shape(shape));
        let samplers = self.root.animations.iter();
        let samplers = samplers.flat_map(|animation| &animation.samplers);
        let samplers = samplers.flat_map(|sampler| [sampler.input, sampler.output]);
        let skins = self.root.skins.iter();
        let skins = skins.filter_map(|skin| skin.inverse_bind_matrices);
        let others = samplers.chain(skins).map(|values| self.size_of(values));
        Ok(shapes.chain(others).fold(0, u64::saturating_add))
    }

    fn size_of(&self, values: Index<Accessor>) -> u64 {
        let accessor = self.root.get(values);
        accessor.map_or(0, |accessor| {
            accessor.count.0.saturating_mul(size_of_one(accessor))
        })
    }

    fn size_of_shape(&self, shape: &Primitive) -> u64 {
        let values = shape.attributes.values().chain(&shape.indices);
        let values = values.map(|values| self.size_of(*values));
        let points = shape.attributes.get(&Checked::Valid(Semantic::Positions));
        let points = points.and_then(|points| self.root.get(*points));
        let changes = shape.targets.as_ref().map_or(0, |changes| length(changes));
        let changes = changes
            .saturating_mul(points.map_or(0, |points| points.count.0))
            .saturating_mul(ONE_CHANGE);
        values.fold(changes, u64::saturating_add)
    }

    /// Returns how much the pictures inside the model unpack to. Bevy unpacks one again for each
    /// texture that shows it. A picture in a file of its own is checked when that file is read.
    fn check_pictures(&self, longest: u32) -> Result<u64, Beyond> {
        let mut shown: BTreeMap<usize, u64> = BTreeMap::new();
        for texture in &self.root.textures {
            let times = shown.entry(texture.source.value()).or_default();
            *times = times.saturating_add(1);
        }
        // By buffer, so that each one is read once and only one at a time is in memory.
        let mut inside: BTreeMap<usize, Vec<(usize, usize, u64)>> = BTreeMap::new();
        let mut all = 0_u64;
        for (at, picture) in self.root.images.iter().enumerate() {
            let times = shown.get(&at).copied().unwrap_or(0);
            match picture.uri.as_deref().map(Source::of) {
                Some(Source::Here(Some(bytes))) => {
                    let unpacked = check_picture(&bytes, longest)?;
                    all = all.saturating_add(unpacked.saturating_mul(times));
                }
                Some(Source::Beside(name)) => self.beside.note_picture(&name),
                _ => {}
            }
            let view = picture.buffer_view.and_then(|view| self.root.get(view));
            if let Some(view) = view {
                let start = view.byte_offset.map_or(0, |start| start.0);
                let end = start.saturating_add(view.byte_length.0);
                if let (Ok(start), Ok(end)) = (usize::try_from(start), usize::try_from(end)) {
                    let inside = inside.entry(view.buffer.value()).or_default();
                    inside.push((start, end, times));
                }
            }
        }
        for (buffer, pictures) in inside {
            let Some(bytes) = self.bytes_of(buffer) else {
                continue;
            };
            for (start, end, times) in pictures {
                let picture = bytes.get(start..end).unwrap_or_default();
                let unpacked = check_picture(picture, longest)?;
                all = all.saturating_add(unpacked.saturating_mul(times));
            }
        }
        Ok(all)
    }

    fn bytes_of(&self, buffer: usize) -> Option<Cow<'_, [u8]>> {
        let uri = self.root.buffers.get(buffer)?.uri.as_deref();
        match uri.map(Source::of) {
            None => self.data.map(Cow::Borrowed),
            Some(Source::Here(bytes)) => bytes.map(Cow::Owned),
            Some(Source::Beside(name)) => self.beside.read(&name).map(Cow::Owned),
        }
    }
}

/// Returns the bytes of one value.
fn size_of_one(accessor: &Accessor) -> u64 {
    let number = match &accessor.component_type {
        Checked::Valid(kind) => match kind.0 {
            ComponentType::I8 | ComponentType::U8 => 1,
            ComponentType::I16 | ComponentType::U16 => 2,
            ComponentType::U32 | ComponentType::F32 => 4,
        },
        Checked::Invalid => 4,
    };
    let numbers = match &accessor.type_ {
        Checked::Valid(Type::Scalar) => 1,
        Checked::Valid(Type::Vec2) => 2,
        Checked::Valid(Type::Vec3) => 3,
        Checked::Valid(Type::Vec4 | Type::Mat2) => 4,
        Checked::Valid(Type::Mat3) => 9,
        Checked::Valid(Type::Mat4) | Checked::Invalid => 16,
    };
    number * numbers
}

/// Where the data of a buffer or a picture is.
enum Source {
    /// In the text of the model, if it can be read.
    Here(Option<Vec<u8>>),
    /// In a file with this name.
    Beside(String),
}

impl Source {
    fn of(uri: &str) -> Self {
        let uri = percent_decode_str(uri).decode_utf8_lossy();
        let inside = uri.strip_prefix("data:");
        let Some((about, text)) = inside.and_then(|data| data.split_once(',')) else {
            return Self::Beside(uri.into_owned());
        };
        Self::Here(if about.ends_with(";base64") {
            STANDARD.decode(text).ok()
        } else {
            Some(text.as_bytes().to_owned())
        })
    }
}

fn length<T>(list: &[T]) -> u64 {
    u64::try_from(list.len()).unwrap_or(u64::MAX)
}
