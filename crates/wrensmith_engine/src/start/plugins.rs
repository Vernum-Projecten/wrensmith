// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::BTreeSet;
use std::sync::Mutex;
use std::sync::mpsc::Sender;

use bevy::DefaultPlugins;
use bevy::app::{App, AppExit, PluginGroup as _, TerminalCtrlCHandlerPlugin};
use bevy::ecs::error::{BevyError, ErrorContext, FallbackErrorHandler};
use bevy::ecs::world::World;
use bevy::render::RenderPlugin;
use bevy::render::error_handler::{RenderError, RenderErrorHandler, RenderErrorPolicy};
use bevy::render::pipelined_rendering::PipelinedRenderingPlugin;
use bevy::render::settings::RenderCreation;
use bevy::tasks::{IoTaskPool, TaskPoolBuilder};
use bevy::utils::default;
use bevy::window::{ExitCondition, Window, WindowPlugin};
use tracing::error;

use crate::disk::DiskPlugin;
use crate::gaze::GazePlugin;
use crate::input::InputPlugin;
use crate::pace::{Breakage, PacePlugin};
use crate::picture::{Copied, PicturePlugin};
use crate::questions::QuestionPlugin;
use crate::scene::{FILE_THREADS, Files, ScenePlugin};
use crate::select::SelectPlugin;
use crate::show::ShowPlugin;
use crate::tools::ToolsPlugin;
use crate::view::ViewPlugin;

use super::lamps::LampPlugin;

/// The stack of a thread that reads files. The reader of models calls itself for each part inside
/// another one, and the usual 2 MiB are too few for the deepest model that we let in.
const STACK_FOR_FILES: usize = 16 * 1024 * 1024;

/// Makes the threads that read files before Bevy does, which has no setting for their stack. Bevy
/// makes four on most computers too, and only one with few cores, where a single slow file would
/// stop all others.
fn start_file_threads() {
    IoTaskPool::get_or_init(|| {
        TaskPoolBuilder::new()
            .num_threads(FILE_THREADS)
            .thread_name("IO Task Pool".to_owned())
            .stack_size(STACK_FOR_FILES)
            .build()
    });
}

/// Builds the Bevy app of the engine.
pub(crate) fn app(graphics: RenderCreation, pictures: Sender<Copied>, files: Files) -> App {
    start_file_threads();
    let mut app = App::new();
    // Before the plugins, because the asset server asks for its sources when it is made.
    app.add_plugins(ScenePlugin::sources(files));
    app.add_plugins(
        DefaultPlugins
            .build()
            .set(RenderPlugin {
                render_creation: graphics,
                ..default()
            })
            .set(WindowPlugin {
                // The handles and cameras of Bevy read the mouse from a primary window. This one
                // has no screen.
                primary_window: Some(Window::default()),
                exit_condition: ExitCondition::DontExit,
                close_when_requested: false,
                ..default()
            })
            .set(ScenePlugin::assets())
            // It waits for the next picture to end the process, and a still view has none.
            .disable::<TerminalCtrlCHandlerPlugin>()
            // It draws each picture beside the work for the next one, so an input shows later.
            .disable::<PipelinedRenderingPlugin>(),
    );
    app.add_plugins((
        LampPlugin,
        InputPlugin,
        ViewPlugin,
        (GazePlugin, SelectPlugin, ShowPlugin, ToolsPlugin),
        ScenePlugin,
        QuestionPlugin,
        DiskPlugin,
        PacePlugin,
        PicturePlugin(Mutex::new(Some(pictures))),
    ));
    app.insert_resource(FallbackErrorHandler(go_on))
        .insert_resource(RenderErrorHandler(stop_drawing));
    app
}

/// Goes on after a system that returned an error, because a strange scene is no reason to end.
/// A panic stays one.
fn go_on(mut error: BevyError, context: ErrorContext) {
    static TOLD: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
    if let Some(panic) = error.take_payload() {
        std::panic::resume_unwind(panic);
    }
    // The error itself can hold values of the scene. Many come back in every picture.
    let name = context.name().to_string();
    let is_new = TOLD.lock().is_ok_and(|mut told| told.insert(name.clone()));
    if is_new {
        error!(kind = context.kind(), name, "a part of Bevy failed");
    }
}

/// Ends the engine when the graphics card fails. The app starts it again.
fn stop_drawing(error: &RenderError, main: &mut World, _: &mut World) -> RenderErrorPolicy {
    error!(kind = ?error.ty, "the graphics card failed");
    main.insert_resource(Breakage::of(error));
    main.write_message(AppExit::error());
    RenderErrorPolicy::StopRendering
}
