// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::BTreeSet;
use std::sync::Mutex;
use std::sync::mpsc::Sender;

use bevy::app::{App, AppExit, Plugin, PluginGroup, PluginGroupBuilder};
use bevy::ecs::error::{BevyError, ErrorContext, FallbackErrorHandler};
use bevy::ecs::world::World;
use bevy::render::RenderPlugin;
use bevy::render::error_handler::{RenderError, RenderErrorHandler, RenderErrorPolicy};
use bevy::render::settings::RenderCreation;
use bevy::tasks::{IoTaskPool, TaskPoolBuilder};
use bevy::time::{Time, Virtual};
use bevy::utils::default;
use bevy::window::{ExitCondition, Window, WindowPlugin};
use tracing::error;

use crate::gaze::GazePlugin;
use crate::input::InputPlugin;
use crate::pace::{Breakage, PacePlugin};
use crate::picture::{Copied, PicturePlugin};
use crate::questions::QuestionPlugin;
use crate::scene::{FILE_THREADS, Files, ScenePlugin};
use crate::select::SelectPlugin;
use crate::show::ShowPlugin;
#[cfg(feature = "own")]
use crate::small::SmallPlugin;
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

/// The plugins of Bevy that the view needs, in the order of `DefaultPlugins`.
///
/// A game can have more of Bevy than the engine, and `DefaultPlugins` holds all of it. So the engine names its own, and
/// none that opens a window, plays a sound, or listens to a controller comes along (ADR 0046). Two others are left out:
/// - `TerminalCtrlCHandlerPlugin` waits for the next picture to end the process, and a still view has none.
/// - `PipelinedRenderingPlugin` draws each picture beside the work for the next one, so an input shows later.
struct OfBevy;

impl PluginGroup for OfBevy {
    fn build(self) -> PluginGroupBuilder {
        PluginGroupBuilder::start::<Self>()
            .add(bevy::app::PanicHandlerPlugin)
            .add(bevy::app::TaskPoolPlugin::default())
            .add(bevy::diagnostic::FrameCountPlugin)
            .add(bevy::time::TimePlugin)
            .add(bevy::transform::TransformPlugin)
            .add(bevy::diagnostic::DiagnosticsPlugin)
            .add(bevy::input::InputPlugin)
            .add(WindowPlugin::default())
            .add(bevy::a11y::AccessibilityPlugin)
            .add(bevy::asset::AssetPlugin::default())
            .add(bevy::world_serialization::WorldSerializationPlugin)
            .add(bevy::scene::ScenePlugin)
            .add(RenderPlugin::default())
            .add(bevy::image::ImagePlugin::default())
            .add(bevy::mesh::MeshPlugin)
            .add(bevy::camera::CameraPlugin)
            .add(bevy::light::LightPlugin)
            .add(bevy::core_pipeline::CorePipelinePlugin)
            .add(bevy::post_process::PostProcessPlugin)
            .add(bevy::anti_alias::AntiAliasPlugin)
            .add(bevy::sprite::SpritePlugin)
            .add(bevy::sprite_render::SpriteRenderPlugin)
            .add(bevy::text::TextPlugin)
            .add(bevy::gltf::GltfPlugin::default())
            .add(bevy::pbr::PbrPlugin::default())
            .add(bevy::animation::AnimationPlugin)
            .add(bevy::gizmos::GizmoPlugin)
            .add(bevy::gizmos_render::GizmoRenderPlugin)
            .add(bevy_state::app::StatesPlugin)
            .add_group(bevy::picking::DefaultPickingPlugins)
    }
}

/// What a plugin of a game needs to load a sound. Without the type of it, loading one is a panic. Nothing plays.
#[cfg(feature = "bevy_audio")]
fn know_sounds(app: &mut App) {
    use bevy::asset::AssetApp as _;
    use bevy::audio::{AudioLoader, AudioSource, GlobalVolume, Pitch};

    app.init_asset::<AudioSource>()
        .init_asset::<Pitch>()
        .init_asset_loader::<AudioLoader>()
        .init_resource::<GlobalVolume>();
}

/// Adds a plugin of Bevy that a game can have named for its view too. Bevy panics when one comes twice.
pub(crate) fn add_once(app: &mut App, plugin: impl Plugin) {
    fn is_there<P: Plugin>(app: &App, _: &P) -> bool {
        app.is_plugin_added::<P>()
    }
    if !is_there(app, &plugin) {
        app.add_plugins(plugin);
    }
}

/// Builds the Bevy app of the engine. What `more` adds finds the plugins of Bevy there, and comes before our own.
pub(crate) fn app(
    graphics: RenderCreation,
    pictures: Sender<Copied>,
    files: Files,
    more: impl FnOnce(&mut App),
) -> App {
    start_file_threads();
    let mut app = App::new();
    // Before the plugins, because the asset server asks for its sources when it is made.
    app.add_plugins(ScenePlugin::sources(files));
    app.add_plugins(
        OfBevy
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
            .set(ScenePlugin::assets()),
    );
    #[cfg(feature = "bevy_audio")]
    app.add_plugins(know_sounds);
    more(&mut app);
    app.add_plugins((
        LampPlugin,
        InputPlugin,
        ViewPlugin,
        (GazePlugin, SelectPlugin, ShowPlugin, ToolsPlugin),
        ScenePlugin,
        QuestionPlugin,
        PacePlugin,
        PicturePlugin(Mutex::new(Some(pictures))),
    ));
    #[cfg(feature = "own")]
    app.add_plugins(SmallPlugin);
    // Nobody plays here. No step of a physics runs, and an animation gets no time. The cameras follow the real time.
    app.world_mut().resource_mut::<Time<Virtual>>().pause();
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

#[cfg(test)]
mod tests {
    use std::sync::mpsc::channel;

    use bevy::gizmos::transform_gizmo::TransformGizmoPlugin;
    use bevy::pbr::wireframe::WireframePlugin;
    use bevy_camera_controller::pan_orbit_camera::extensions::anchor_indicator::AnchorIndicatorPlugin;

    use super::app;
    use crate::scene::Files;
    use crate::start::graphics;

    #[test]
    fn a_game_can_name_a_plugin_of_bevy_that_the_engine_uses_too() {
        let (copied, _pictures) = channel();
        let creation = graphics::tests::creation();
        let mut app = app(creation, copied, Files::default(), |app| {
            app.add_plugins((
                WireframePlugin::default(),
                TransformGizmoPlugin,
                AnchorIndicatorPlugin,
            ));
        });
        app.finish();
        app.cleanup();
        app.update();
    }
}
