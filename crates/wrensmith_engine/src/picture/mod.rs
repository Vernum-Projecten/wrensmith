// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! From the memory of the graphics card to the app.
//!
//! Bevy's `Readback` does nearly this. It hands over the pixels one round later, in a copy that
//! took 25.6 MB for a large view, and without a word about which picture they are. So the steps of
//! Bevy's example `headless_renderer` are here, with three buffers that take turns, and the link
//! gets the memory that the graphics card wrote to.

mod copy;
mod marks;
mod pipelines;
mod pool;
mod send;

use std::sync::Mutex;
use std::sync::mpsc::Sender;

use bevy::app::{App, Plugin};
use bevy::ecs::schedule::IntoScheduleConfigs as _;
use bevy::render::{ExtractSchedule, Render, RenderApp, RenderSystems};

use copy::Copier;
pub(crate) use copy::{Outlook, look_ahead};
use pipelines::Pipelines;
pub(crate) use send::{Copied, hand_over};

/// Copies every picture of the view and gives it to the thread behind the sender.
pub(crate) struct PicturePlugin(pub(crate) Mutex<Option<Sender<Copied>>>);

impl Plugin for PicturePlugin {
    fn build(&self, app: &mut App) {
        let to = self.0.lock().ok().and_then(|mut to| to.take());
        let (Some(to), Some(render)) = (to, app.get_sub_app_mut(RenderApp)) else {
            return;
        };
        render
            .insert_resource(Copier::new(to))
            .init_resource::<Pipelines>()
            .add_systems(ExtractSchedule, copy::note_view)
            .add_systems(
                Render,
                (
                    copy::mark
                        .after(RenderSystems::Prepare)
                        .before(RenderSystems::Render),
                    copy::copy.after(RenderSystems::Render),
                ),
            );
    }
}
