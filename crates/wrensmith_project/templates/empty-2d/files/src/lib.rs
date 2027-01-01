use bevy::prelude::*;

/// Starts the game. A phone calls this too, and it has no `main.rs`.
#[bevy_main]
pub fn main() {
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: {{title in Rust}}.into(),
                ..default()
            }),
            ..default()
        }))
        .add_plugins(wrensmith_loader::BsnPlugin)
        .add_systems(Startup, first_scene)
        .run();
}

/// Opens the scene that the game starts with.
fn first_scene(mut commands: Commands) {
    commands.queue_spawn_scene(bsn! { :"scenes/first.bsn" });
}
