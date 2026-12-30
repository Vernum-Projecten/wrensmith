use bevy::prelude::*;

fn main() {
    App::new()
        .add_plugins(DefaultPlugins)
        .add_systems(Startup, first_scene.spawn())
        .run();
}

/// The scene that the game opens with.
fn first_scene() -> impl SceneList {
    bsn_list! {
        #Camera
        Camera2d
        --
        #Square
        Sprite {
            color: Color::srgb_u8(200, 188, 164),
            custom_size: {Some(Vec2::splat(100.0))},
        }
    }
}
