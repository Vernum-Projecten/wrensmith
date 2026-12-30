// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use bevy::platform::cell::SyncCell;
use bevy::render::render_resource::{Buffer, BufferDescriptor, BufferUsages};
use bevy::render::renderer::RenderDevice;

/// One is written by the graphics card, one waits, and one is on its way to the app.
const MOST: usize = 3;

/// How long the graphics card may take for a picture. Bevy hears about it when it fails.
const LONGEST: Duration = Duration::from_secs(1);

/// Buffers that take turns, all of one size.
pub(super) struct Pool {
    bytes: u64,
    made: usize,
    back: SyncCell<Receiver<Buffer>>,
    give_back: Sender<Buffer>,
}

impl Pool {
    pub(super) fn new() -> Self {
        let (give_back, back) = channel();
        Self {
            bytes: 0,
            made: 0,
            back: SyncCell::new(back),
            give_back,
        }
    }

    /// Returns a buffer that nobody uses, and where to give it back.
    ///
    /// Buffers of another size go away when they come back, because nobody listens any more.
    pub(super) fn take(
        &mut self,
        device: &RenderDevice,
        bytes: u64,
    ) -> Option<(Buffer, Sender<Buffer>)> {
        if self.bytes != bytes {
            *self = Self::new();
            self.bytes = bytes;
        }
        let back = self.back.get();
        let buffer = match back.try_recv() {
            Ok(buffer) => buffer,
            Err(_) if self.made < MOST => {
                self.made = self.made.saturating_add(1);
                device.create_buffer(&BufferDescriptor {
                    label: Some("picture for the app"),
                    size: bytes,
                    usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                })
            }
            Err(_) => back.recv_timeout(LONGEST).ok()?,
        };
        Some((buffer, self.give_back.clone()))
    }
}
