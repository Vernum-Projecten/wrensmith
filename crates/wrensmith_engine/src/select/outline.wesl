// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

// Turns a picture with only the selected things into a line around them. The rest lets the scene
// through.

import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;

struct Outline {
    line: vec4<f32>,
    edge: vec4<f32>,
    // The width of the line and of the dark edge around it, in pixels.
    width: f32,
    edge_width: f32,
}

@group(0) @binding(0) var things: texture_2d<f32>;
@group(0) @binding(1) var things_sampler: sampler;
@group(0) @binding(2) var<uniform> outline: Outline;

const DIRECTIONS: u32 = 16u;

fn covered(at: vec2<f32>) -> f32 {
    let size = vec2<i32>(textureDimensions(things));
    let place = clamp(vec2<i32>(floor(at)), vec2(0), size - 1);
    return clamp(textureLoad(things, place, 0).a, 0.0, 1.0);
}

// The most that something covers in a ring around a place.
fn covered_around(at: vec2<f32>, radius: f32) -> f32 {
    var most = 0.0;
    for (var step = 0u; step < DIRECTIONS; step++) {
        let angle = 6.2831853 * f32(step) / f32(DIRECTIONS);
        most = max(most, covered(at + radius * vec2(cos(angle), sin(angle))));
    }
    return most;
}

@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let at = in.position.xy;
    let inside = covered(at);
    let near = max(covered_around(at, 1.0), covered_around(at, outline.width));
    let far = max(near, covered_around(at, outline.width + outline.edge_width));
    let line = near * (1.0 - inside) * outline.line.a;
    let edge = far * (1.0 - inside) * (1.0 - line) * outline.edge.a;
    let all = line + edge;
    if all <= 0.0 {
        return vec4(0.0);
    }
    return vec4((outline.line.rgb * line + outline.edge.rgb * edge) / all, all);
}
