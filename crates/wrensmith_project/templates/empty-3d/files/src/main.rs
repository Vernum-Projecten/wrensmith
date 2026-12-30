use bevy::prelude::*;

fn main() {
    App::new()
        .add_plugins(DefaultPlugins)
        .add_plugins(wrensmith_loader::BsnPlugin)
        .add_systems(Startup, first_scene)
        .run();
}

/// Opens the scene that the game starts with.
fn first_scene(mut commands: Commands) {
    commands.queue_spawn_scene(bsn! { :"scenes/first.bsn" });
}
