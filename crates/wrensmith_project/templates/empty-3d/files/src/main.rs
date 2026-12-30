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
        Camera3d
        Transform::from_xyz(-2.5, 4.5, 9.0).looking_at(Vec3::ZERO, Vec3::Y)
        --
        #Sun
        DirectionalLight {
            shadow_maps_enabled: true,
        }
        Transform::from_xyz(4.0, 8.0, 4.0).looking_at(Vec3::ZERO, Vec3::Y)
        --
        #Ground
        Mesh3d(asset_value(Plane3d::default().mesh().size(10.0, 10.0)))
        MeshMaterial3d::<StandardMaterial>(asset_value(Color::srgb_u8(70, 72, 78)))
        --
        #Cube
        Mesh3d(asset_value(Cuboid::new(1.0, 1.0, 1.0)))
        MeshMaterial3d::<StandardMaterial>(asset_value(Color::srgb_u8(200, 188, 164)))
        Transform::from_xyz(0.0, 0.5, 0.0)
    }
}
