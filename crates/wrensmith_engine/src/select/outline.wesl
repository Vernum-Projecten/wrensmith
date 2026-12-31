// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

// Turns a picture with only the selected things into a line around them, and into one between two of
// them that touch. The rest lets the scene through.

import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;

struct Outline {
    line: vec4<f32>,
    edge: vec4<f32>,
    // The width of the line and of the dark edge around it, in pixels.
    width: f32,
    edge_width: f32,
    // Whether another colour means another thing.
    has_numbers: u32,
    // Whether the things show too, with only the dark edge around them.
    keeps_things: u32,
}

@group(0) @binding(0) var things: texture_2d<f32>;
@group(0) @binding(1) var things_sampler: sampler;
@group(0) @binding(2) var<uniform> outline: Outline;

const DIRECTIONS: u32 = 16u;

fn thing_at(at: vec2<f32>) -> vec4<f32> {
    let size = vec2<i32>(textureDimensions(things));
    let place = clamp(vec2<i32>(floor(at)), vec2(0), size - 1);
    return textureLoad(things, place, 0);
}

fn covered(at: vec2<f32>) -> f32 {
    return clamp(thing_at(at).a, 0.0, 1.0);
}

// How much of a ring around a place is on another thing, from 0 to 1. On a straight border it is
// about a half, and that counts as all.
fn other_around(here: vec3<f32>, at: vec2<f32>, radius: f32) -> f32 {
    var others = 0.0;
    for (var step = 0u; step < DIRECTIONS; step++) {
        let angle = 6.2831853 * f32(step) / f32(DIRECTIONS);
        let there = thing_at(at + radius * vec2(cos(angle), sin(angle)));
        let is_other = any(abs(there.rgb - here) > vec3(0.0005));
        others += select(0.0, 1.0, is_other && there.a > 0.99);
    }
    return clamp(3.0 * others / f32(DIRECTIONS), 0.0, 1.0);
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

// Puts so much of the line and of its dark edge together.
fn mixed(line: f32, edge: f32) -> vec4<f32> {
    let all = line + edge;
    if all <= 0.0 {
        return vec4(0.0);
    }
    return vec4((outline.line.rgb * line + outline.edge.rgb * edge) / all, all);
}

@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let at = in.position.xy;
    let here = thing_at(at);
    let inside = clamp(here.a, 0.0, 1.0);
    if outline.keeps_things != 0u {
        let near = max(covered_around(at, 1.0), covered_around(at, outline.edge_width));
        return vec4(here.rgb, inside + near * (1.0 - inside) * outline.edge.a);
    }
    if inside > 0.99 {
        if outline.has_numbers == 0u {
            return vec4(0.0);
        }
        let between = outline.width / 2.0;
        let line = other_around(here.rgb, at, between) * outline.line.a;
        let around = other_around(here.rgb, at, between + outline.edge_width);
        return mixed(line, around * (1.0 - line) * outline.edge.a);
    }
    let near = max(covered_around(at, 1.0), covered_around(at, outline.width));
    let far = max(near, covered_around(at, outline.width + outline.edge_width));
    let line = near * (1.0 - inside) * outline.line.a;
    let edge = far * (1.0 - inside) * (1.0 - line) * outline.edge.a;
    return mixed(line, edge);
}
