// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

// Fills a mesh with the colour in its tag, without any light. The holes of its material stay holes.

import bevy_pbr::render::{
    forward_io::VertexOutput,
    mesh_functions::get_tag,
};

struct Holes {
    place: mat3x3<f32>,
    alpha: f32,
    // What is less solid than this is a hole.
    least: f32,
    // Which of the two places on a picture that a point can have.
    channel: u32,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> holes: Holes;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var picture: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var picture_sampler: sampler;

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    var solid = holes.alpha;
    @if(VERTEX_COLORS)
    solid *= in.color.a;
    var uv = vec2(0.0);
    @if(VERTEX_UVS_A)
    uv = in.uv;
    @if(VERTEX_UVS_B) {
        if holes.channel == 1u {
            uv = in.uv_b;
        }
    }
    solid *= textureSample(picture, picture_sampler, (holes.place * vec3(uv, 1.0)).xy).a;
    if solid < holes.least {
        discard;
    }
    return unpack4x8unorm(get_tag(in.instance_index));
}
