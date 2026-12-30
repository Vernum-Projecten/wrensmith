// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::panic::{self, AssertUnwindSafe};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use bevy::render::renderer::{RenderDevice, initialize_renderer};
use bevy::render::settings::{RenderCreation, RenderResources, WgpuSettings};
use bevy::tasks::block_on;
use tracing::{error, info};

/// The graphics card, or a driver that draws with the processor.
pub(super) struct Graphics(RenderResources);

impl Graphics {
    /// Finds what can draw, as Bevy does it for every game.
    ///
    /// The variables of Bevy count, such as `WGPU_BACKEND` and `WGPU_FORCE_FALLBACK_ADAPTER`.
    pub(super) fn find() -> Option<Self> {
        let settings = WgpuSettings::default();
        let backends = settings.backends?;
        // Bevy panics when it finds nothing. `RenderPlugin` would do the same later, and the app
        // could not tell that from a crash.
        let found = panic::catch_unwind(AssertUnwindSafe(|| {
            block_on(initialize_renderer(backends, None, &settings))
        }));
        let graphics = Self(found.ok()?);
        let card = &graphics.0.2;
        info!(
            name = card.name,
            driver = card.driver,
            version = card.driver_info,
            backend = ?card.backend,
            kind = ?card.device_type,
            "the engine draws with this"
        );
        Some(graphics)
    }

    pub(super) fn device(&self) -> RenderDevice {
        self.0.0.clone()
    }

    /// Whether the processor does the drawing.
    pub(super) fn is_software(&self) -> bool {
        // Bevy does not hand on the type of this value.
        format!("{:?}", self.0.2.device_type) == "Cpu"
    }

    /// Starts to listen whether the card is still there. Call it when the Bevy app is ready.
    ///
    /// This takes the place of what Bevy does with the news. Most work on a card that is gone
    /// panics before Bevy looks, and then nobody would know why.
    pub(super) fn watch(device: &RenderDevice) -> CardWatch {
        let lost = Arc::new(AtomicBool::new(false));
        let tell = Arc::clone(&lost);
        let device = device.wgpu_device();
        device.set_device_lost_callback(move |why, _| {
            error!(?why, "the graphics card is gone");
            tell.store(true, Ordering::Release);
        });
        CardWatch(lost)
    }

    pub(super) fn into_creation(self) -> RenderCreation {
        self.0.into()
    }
}

/// Knows whether the graphics card is still there.
#[derive(Clone, Debug)]
pub(crate) struct CardWatch(Arc<AtomicBool>);

impl CardWatch {
    /// Returns what to tell the user when the card is gone.
    pub(crate) fn lost(&self) -> Option<&'static str> {
        self.0
            .load(Ordering::Acquire)
            .then_some("The connection to the graphics card was lost, so the view stopped.")
    }
}
