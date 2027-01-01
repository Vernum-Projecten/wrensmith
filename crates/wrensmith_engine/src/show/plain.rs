// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! One colour without light, for what helps to edit and is no part of the scene.

use bevy::app::App;
use bevy::asset::{Asset, Handle, embedded_asset};
use bevy::color::{Alpha as _, Color, ColorToPacked as _};
use bevy::image::Image;
use bevy::material::AlphaMode;
use bevy::math::Mat3;
use bevy::mesh::{MeshTag, MeshVertexBufferLayoutRef, UvChannel};
use bevy::pbr::{
    Material, MaterialPipeline, MaterialPipelineKey, MaterialPlugin, StandardMaterial,
};
use bevy::reflect::TypePath;
use bevy::render::render_resource::{
    AsBindGroup, Face, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError,
};
use bevy::shader::ShaderRef;

const SHADER: &str = "embedded://wrensmith_engine/show/plain.wesl";

/// What is less solid than this shows nothing, because a colour has 256 steps.
const NOTHING: f32 = 1.0 / 255.0;

pub(super) fn add_to(app: &mut App) {
    embedded_asset!(app, "plain.wesl");
    app.add_plugins(MaterialPlugin::<Plain>::default());
}

/// Returns what a mesh with a [`Plain`] material needs to have a colour.
pub(crate) fn tag(colour: Color) -> MeshTag {
    MeshTag::new(u32::from_le_bytes(colour.to_linear().to_u8_array()))
}

/// Where a material lets something through.
#[derive(Clone, Debug, ShaderType)]
struct Holes {
    place: Mat3,
    alpha: f32,
    least: f32,
    channel: u32,
}

/// Gives a mesh the one colour in its tag, see [`tag`].
///
/// This is no [`StandardMaterial`], because the graphics card would get the whole arithmetic of the
/// light with it. On a system that keeps no finished shader that takes seconds.
#[derive(Asset, AsBindGroup, Clone, Debug, TypePath)]
#[bind_group_data(Side)]
pub(crate) struct Plain {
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

impl From<&Plain> for Side {
    fn from(of: &Plain) -> Self {
        of.side
    }
}

impl Material for Plain {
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

impl Plain {
    /// Returns a material with the same holes.
    pub(crate) fn like(source: Option<&StandardMaterial>) -> Plain {
        let source = source.cloned().unwrap_or_default();
        let least = match source.alpha_mode {
            // Bevy adds the light of a premultiplied one whatever its alpha is, so all of it can be seen.
            AlphaMode::Opaque | AlphaMode::Premultiplied => 0.0,
            AlphaMode::Mask(least) => least,
            _ => NOTHING,
        };
        Plain {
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

    #[cfg(test)]
    pub(crate) const fn least(&self) -> f32 {
        self.holes.least
    }
}

#[cfg(test)]
mod tests {
    use bevy::color::Color;
    use bevy::material::AlphaMode;
    use bevy::pbr::StandardMaterial;

    use super::Plain;

    #[test]
    fn what_can_be_seen_has_a_line() {
        for (alpha_mode, alpha, shows) in [
            (AlphaMode::Opaque, 0.0, true),
            (AlphaMode::Mask(0.5), 0.4, false),
            (AlphaMode::Mask(0.5), 0.6, true),
            (AlphaMode::Blend, 0.02, true),
            (AlphaMode::Add, 0.0, false),
            (AlphaMode::Premultiplied, 0.0, true),
        ] {
            let holes = Plain::like(Some(&StandardMaterial {
                base_color: Color::srgba(1.0, 1.0, 1.0, alpha),
                alpha_mode,
                ..StandardMaterial::default()
            }))
            .holes;
            assert_eq!(holes.alpha >= holes.least, shows, "{alpha_mode:?} {alpha}");
        }
    }
}
