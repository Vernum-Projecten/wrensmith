// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

// Fills a mesh with the colour of its thing. The holes of its material stay holes.

import bevy_pbr::render::{
    forward_io::VertexOutput,
    mesh_functions::get_tag,
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::alpha_discard,
};

@fragment
fn fragment(
    in: VertexOutput,
    @builtin(front_facing) is_front: bool,
) -> @location(0) vec4<f32> {
    let material = pbr_input_from_standard_material(in, is_front).material;
    let solid = alpha_discard(material.flags, material.alpha_cutoff, material.base_color).a;
    // Numbers that follow each other get colours that are far apart.
    let mixed = get_tag(in.instance_index) * 2654435769u;
    let colour = vec3<u32>(mixed >> 24u, mixed >> 16u, mixed >> 8u) & vec3(255u);
    return vec4(vec3<f32>(colour) / 255.0, step(0.05, solid));
}
