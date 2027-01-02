// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! With light, without light, or with the edges of every triangle.
//!
//! Bevy has no switch for a view without light. Each of its materials has one, so all of them get
//! it, and those that had light get it back later. The scene does not hear of that: only the
//! materials in the memory of the engine change.

use std::collections::HashSet;

use bevy::app::{App, PostUpdate, Update};
use bevy::asset::{AssetEvent, AssetEventSystems, AssetId, Assets};
use bevy::color::Color;
use bevy::ecs::change_detection::{DetectChanges as _, Res, ResMut};
use bevy::ecs::message::MessageReader;
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::IntoScheduleConfigs as _;
use bevy::pbr::StandardMaterial;
use bevy::pbr::wireframe::{WireframeConfig, WireframePlugin};
use bevy::render::renderer::RenderDevice;
use bevy::render::settings::WgpuFeatures;
use wrensmith_link::message::Shading;

use super::Shown;
use crate::pace::Redraw;
use crate::start::add_once;

pub(super) fn add_to(app: &mut App) {
    add_once(app, WireframePlugin::default());
    app.init_resource::<Darkened>()
        .add_systems(Update, (find_wireframe, show_edges))
        .add_systems(PostUpdate, take_light.after(AssetEventSystems));
}

/// Finds out whether this graphics card can draw the edges, by what `WireframePlugin` needs.
fn find_wireframe(device: Option<Res<RenderDevice>>, mut shown: ResMut<Shown>) {
    if let Some(device) = device
        && device.is_added()
    {
        let needed = WgpuFeatures::POLYGON_MODE_LINE | WgpuFeatures::IMMEDIATES;
        shown.has_wireframe = device.features().contains(needed);
    }
}

fn show_edges(shown: Res<Shown>, mut edges: ResMut<WireframeConfig>, mut redraw: ResMut<Redraw>) {
    let wanted = shown.shading == Shading::Wireframe && shown.has_wireframe;
    if edges.global != wanted {
        edges.global = wanted;
        edges.default_color = Color::srgb(0.05, 0.05, 0.05);
        redraw.ask();
    }
}

/// The materials that have light in the scene, and none in the view.
#[derive(Debug, Default, Resource)]
struct Darkened {
    all: HashSet<AssetId<StandardMaterial>>,
    /// Those that this engine changed, and Bevy has not told of yet.
    by_us: HashSet<AssetId<StandardMaterial>>,
}

fn take_light(
    shown: Res<Shown>,
    mut darkened: ResMut<Darkened>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut events: MessageReader<AssetEvent<StandardMaterial>>,
) {
    let darkened = &mut *darkened;
    let wants_light = shown.shading == Shading::Lit;
    let mut changed: Vec<AssetId<StandardMaterial>> = Vec::new();
    for event in events.read() {
        match event {
            AssetEvent::Added { id } | AssetEvent::Modified { id } => {
                // A file that was read again may have another material now.
                if !darkened.by_us.remove(id) {
                    darkened.all.remove(id);
                    changed.push(*id);
                }
            }
            AssetEvent::Removed { id } => {
                darkened.all.remove(id);
                darkened.by_us.remove(id);
            }
            _ => {}
        }
    }
    if wants_light {
        if !darkened.all.is_empty() {
            let mut all: Vec<_> = darkened.all.drain().collect();
            all.sort_unstable();
            for id in all {
                if let Some(mut material) = materials.get_mut(id) {
                    material.unlit = false;
                    darkened.by_us.insert(id);
                }
            }
        }
        return;
    }
    if shown.is_changed() {
        changed = materials.ids().collect();
    }
    for id in changed {
        let has_light = materials.get(id).is_some_and(|material| !material.unlit);
        if has_light && let Some(mut material) = materials.get_mut(id) {
            material.unlit = true;
            darkened.all.insert(id);
            darkened.by_us.insert(id);
        }
    }
}
