// SPDX-FileCopyrightText: Bevy contributors
// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

// Adapted from `infinite_grid.wesl` of Bevy 0.20.1, https://github.com/bevyengine/bevy, in
// crates/bevy_dev_tools/src. Changed: it is a material, the distance of the lines follows the
// height of the camera, and a view from the side gets a grid that stands upright.

import bevy_pbr::render::mesh_view_bindings::view;
import bevy_pbr::render::view_transformations::position_ndc_to_world;
import bevy_pbr::render::view_transformations::position_world_to_clip;

struct Grid {
    // The colours of the lines through the middle of the world, by the axis that they follow.
    x_axis: vec4<f32>,
    y_axis: vec4<f32>,
    z_axis: vec4<f32>,
    small: vec4<f32>,
    large: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> grid: Grid;

struct Corner {
    @builtin(position) position: vec4<f32>,
    @location(0) place: vec2<f32>,
}

// One triangle that is larger than the view.
@vertex
fn vertex(@location(0) position: vec3<f32>) -> Corner {
    return Corner(vec4(position.xy, 0.5, 1.0), position.xy);
}

struct Pixel {
    @location(0) color: vec4<f32>,
    @builtin(frag_depth) depth: f32,
}

// How dark the edge of the lines through the middle is.
const EDGE: f32 = 0.45;

// How strongly a line covers this pixel. Lines are one pixel wide.
fn lines(at: vec2<f32>, wide: vec2<f32>) -> f32 {
    let away = abs(fract(at - 0.5) - 0.5) / wide;
    return 1.0 - min(min(away.x, away.y), 1.0);
}

@fragment
fn fragment(in: Corner) -> Pixel {
    let near = position_ndc_to_world(vec3(in.place, 1.0));
    let far = position_ndc_to_world(vec3(in.place, 0.001));
    let direction = normalize(far - near);
    let has_depth = view.clip_from_view[3][3] == 0.0;
    let forward = -view.world_from_view[2].xyz;

    // The ground, or an upright plane when the view looks along the ground without depth.
    var across = vec3(1.0, 0.0, 0.0);
    var along = vec3(0.0, 0.0, 1.0);
    if !has_depth && abs(forward.y) < 0.01 {
        along = vec3(0.0, 1.0, 0.0);
        if abs(forward.x) > abs(forward.z) {
            across = vec3(0.0, 0.0, 1.0);
        }
    }
    let normal = cross(across, along);
    let distance = -dot(normal, near) / dot(direction, normal);
    let place = near + direction * distance;
    let clip = position_world_to_clip(place);

    var height = abs(view.world_position.y);
    if !has_depth {
        height = 2.0 / view.clip_from_view[1][1];
    }
    // The lines are 1 unit apart near the ground, then 10, then 100.
    let scale = pow(10.0, floor(log2(max(height, 20.0) / 20.0) / log2(10.0)));
    let at = vec2(dot(place, across), dot(place, along)) / scale;
    let wide = fwidth(at);
    let small = lines(at, wide) * grid.small.a;
    let large = lines(at / 10.0, wide / 10.0) * grid.large.a;
    // The two through the middle are twice as wide, with a dark edge that shows them on every ground.
    let from_axis = abs(at) / wide;
    let to_axis = clamp(1.5 - from_axis, vec2(0.0), vec2(1.0));
    let edge = clamp(2.5 - from_axis, vec2(0.0), vec2(1.0)) * EDGE;

    var color = mix(grid.small.rgb, grid.large.rgb, step(0.001, large));
    var strength = max(small, large);
    // The line where the second number is 0 follows the first axis.
    let first = across.x * grid.x_axis.rgb + across.z * grid.z_axis.rgb;
    let second = along.y * grid.y_axis.rgb + along.z * grid.z_axis.rgb;
    if max(edge.x, edge.y) > strength {
        color = vec3(0.0);
        strength = max(edge.x, edge.y);
    }
    color = mix(color, first, to_axis.y);
    strength = max(strength, to_axis.y);
    color = mix(color, second, to_axis.x);
    strength = max(strength, to_axis.x);

    // Far lines and those seen from the side run together, so they fade.
    if has_depth {
        let steep = abs(dot(normal, direction));
        let reach = 100.0 * scale;
        let away = -(view.view_from_world * vec4(place, 1.0)).z;
        let fade = mix(clamp(1.0 - away / reach, 0.0, 1.0), 1.0, steep);
        strength *= fade * min(4.0 * steep, 1.0);
    }
    if distance <= 0.0 {
        strength = 0.0;
    }
    return Pixel(vec4(color, max(strength, 0.0)), clip.z / clip.w);
}
