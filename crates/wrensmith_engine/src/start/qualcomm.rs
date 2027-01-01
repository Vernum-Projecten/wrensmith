// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Draws without the parts of Bevy 0.20 that lose things on graphics cards of Qualcomm.
//!
//! With the drivers of 2026 for Snapdragon computers, solid or see-through things are gone, or the driver
//! stops the card: <https://redirect.github.com/bevyengine/bevy/issues/24777>. The processor does the work
//! of these parts here. This file can go when Bevy or the driver has the repair.

use bevy::app::{App, Plugin};
use bevy::ecs::schedule::IntoScheduleConfigs as _;
use bevy::ecs::system::ResMut;
use bevy::light::cluster::GlobalClusterSettings;
use bevy::render::batching::gpu_preprocessing::{GpuPreprocessingMode, GpuPreprocessingSupport};
use bevy::render::{RenderApp, RenderStartup, init_gpu_resource};
use tracing::warn;

/// The numbers of Qualcomm. A driver for DirectX 12 can give the second one, which is `QCOM` in letters.
const QUALCOMM: [u32; 2] = [0x5143, 0x4D4F_4351];

/// Whether the maker of the graphics card with this number is Qualcomm.
pub(super) fn is_the_maker(vendor: u32) -> bool {
    QUALCOMM.contains(&vendor)
}

/// Switches GPU preprocessing, indirect drawing and GPU clustering off.
///
/// Add it after the plugins of Bevy. Without preprocessing Bevy marks each camera with `NoIndirectDrawing`
/// itself, also those for shadows.
pub(super) struct ByTheProcessor;

impl Plugin for ByTheProcessor {
    fn build(&self, app: &mut App) {
        let Some(render) = app.get_sub_app_mut(RenderApp) else {
            return;
        };
        // Bevy asks twice what the card can do: for its plugins, where an answer that is there already
        // counts, and again for each card that it opens.
        render.insert_resource(NOTHING).add_systems(
            RenderStartup,
            switch_off.after(init_gpu_resource::<GpuPreprocessingSupport>),
        );
        warn!(
            "a graphics card of Qualcomm: without GPU preprocessing, indirect drawing and GPU clustering"
        );
    }

    fn finish(&self, app: &mut App) {
        if let Some(mut settings) = app.world_mut().get_resource_mut::<GlobalClusterSettings>() {
            settings.gpu_clustering = None;
        }
    }
}

const NOTHING: GpuPreprocessingSupport = GpuPreprocessingSupport {
    max_supported_mode: GpuPreprocessingMode::None,
};

fn switch_off(mut support: ResMut<GpuPreprocessingSupport>) {
    *support = NOTHING;
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::channel;

    use bevy::ecs::query::{Has, With};
    use bevy::light::cluster::GlobalClusterSettings;
    use bevy::pbr::RenderMeshInstances;
    use bevy::render::RenderApp;
    use bevy::render::batching::gpu_preprocessing::GpuPreprocessingSupport;
    use bevy::render::camera::ExtractedCamera;
    use bevy::render::view::NoIndirectDrawing;
    use wrensmith_link::message::{PixelSize, ViewSize};

    use super::{ByTheProcessor, is_the_maker};
    use crate::scene::Files;
    use crate::start::{graphics, plugins};
    use crate::view;

    #[test]
    fn only_qualcomm_is_hit() {
        assert!(is_the_maker(0x5143));
        assert_eq!(0x4D4F_4351_u32.to_le_bytes(), *b"QCOM");
        assert!(is_the_maker(0x4D4F_4351));
        // AMD, Apple, Arm, Broadcom, Intel, Mesa, Microsoft and NVIDIA. wgpu gives 0 on a Mac.
        for other in [
            0x1002, 0x106B, 0x13B5, 0x14E4, 0x8086, 0x1_0005, 0x1414, 0x10DE, 0,
        ] {
            assert!(!is_the_maker(other), "{other:#x}");
        }
    }

    /// Draws with the real card, and tells whether Bevy preprocesses, prepares the meshes, draws indirectly
    /// and clusters on it.
    fn parts(is_qualcomm: bool) -> [bool; 4] {
        let (copied, _pictures) = channel();
        let mut app = plugins::app(graphics::tests::creation(), copied, Files::default());
        if is_qualcomm {
            app.add_plugins(ByTheProcessor);
        }
        app.finish();
        app.cleanup();
        let size = PixelSize::new(64, 64).and_then(|size| ViewSize::new(size, 1.0));
        view::resize(app.world_mut(), size.expect("a size"));
        for _ in 0..3 {
            app.update();
        }
        let render = app.sub_app_mut(RenderApp).world_mut();
        let preprocesses = render.resource::<GpuPreprocessingSupport>().is_available();
        let meshes = render.resource::<RenderMeshInstances>();
        let prepares = matches!(meshes, RenderMeshInstances::GpuBuilding(_));
        let clusters = render.resource::<GlobalClusterSettings>().gpu_clustering;
        let mut cameras = render.query_filtered::<Has<NoIndirectDrawing>, With<ExtractedCamera>>();
        let direct: Vec<bool> = cameras.iter(render).collect();
        assert!(!direct.is_empty(), "nothing is drawn");
        [
            preprocesses,
            prepares,
            direct.contains(&false),
            clusters.is_some(),
        ]
    }

    #[test]
    fn the_processor_does_the_work_on_qualcomm_only() {
        assert_eq!(parts(true), [false; 4]);
        let [preprocesses, prepares, _, clusters] = parts(false);
        // Bevy draws indirectly only on cards that can do all it needs for that.
        assert!(preprocesses && prepares && clusters);
    }
}
