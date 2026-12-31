// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::sync::mpsc::{Receiver, Sender, channel};

use bevy::platform::cell::SyncCell;
use bevy::render::render_resource::{Buffer, BufferDescriptor, BufferUsages};
use bevy::render::renderer::RenderDevice;

/// One is written by the graphics card, one waits, and one is on its way to the app.
const MOST: usize = 3;

/// Where a buffer goes when its picture is done. Without a buffer, only its place is free again.
pub(super) type GiveBack = Sender<Option<Buffer>>;

/// Buffers that take turns.
///
/// The number counts for all sizes together. While the user drags an edge, each picture has
/// another size, and a slow graphics card would otherwise get more and more work.
pub(super) struct Pool {
    in_use: usize,
    free: Vec<Buffer>,
    back: SyncCell<Receiver<Option<Buffer>>>,
    pub(super) give_back: GiveBack,
    lost_one: bool,
}

impl Pool {
    pub(super) fn new() -> Self {
        let (give_back, back) = channel();
        Self {
            in_use: 0,
            free: Vec::new(),
            back: SyncCell::new(back),
            give_back,
            lost_one: false,
        }
    }

    /// Whether another picture can be copied now.
    pub(super) fn has_room(&mut self) -> bool {
        for buffer in self.back.get().try_iter() {
            self.in_use = self.in_use.saturating_sub(1);
            self.lost_one |= buffer.is_none();
            self.free.extend(buffer);
        }
        self.in_use < MOST
    }

    /// Whether no picture is on its way.
    pub(super) const fn is_idle(&self) -> bool {
        self.in_use == 0
    }

    /// Whether a picture was lost since the last call. The app then lacks the newest one.
    pub(super) fn lost_one(&mut self) -> bool {
        std::mem::take(&mut self.lost_one)
    }

    /// Returns a buffer that nobody uses, and where to give it back. There is none when the
    /// graphics card or the app is behind.
    pub(super) fn take(&mut self, device: &RenderDevice, bytes: u64) -> Option<(Buffer, GiveBack)> {
        if !self.has_room() {
            return None;
        }
        // The ones of an old size are freed.
        self.free.retain(|buffer| buffer.size() == bytes);
        let buffer = self.free.pop().unwrap_or_else(|| {
            device.create_buffer(&BufferDescriptor {
                label: Some("picture for the app"),
                size: bytes,
                usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        });
        self.in_use = self.in_use.saturating_add(1);
        Some((buffer, self.give_back.clone()))
    }
}

#[cfg(test)]
mod tests {
    use super::{MOST, Pool};

    #[test]
    fn a_picture_that_failed_gives_its_place_back() {
        let mut pool = Pool::new();
        for _ in 0..10 {
            pool.in_use = MOST;
            assert!(!pool.has_room());
            pool.give_back.send(None).expect("the pool listens");
            assert!(pool.has_room());
            assert!(pool.lost_one(), "somebody has to draw it again");
            assert!(!pool.lost_one());
        }
    }
}
