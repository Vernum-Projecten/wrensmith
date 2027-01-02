// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a person sees of this game, also while nobody plays.

use avian3d::prelude::*;
use bevy::prelude::*;
use bevy_hanabi::HanabiPlugin;
use bevy_mod_outline::OutlinePlugin;

/// What a crate holds.
#[derive(Clone, Component, Debug, Default, PartialEq, Reflect)]
#[reflect(Component, Default)]
#[require(Transform, Visibility)]
pub enum Cargo {
    /// Nothing.
    #[default]
    Empty,
    /// So many apples.
    Apples(u32),
}

/// A flat ring around a thing.
#[derive(Clone, Component, Debug, Reflect)]
#[reflect(Component, Default)]
#[require(Transform, Visibility)]
pub struct Ring {
    /// From the middle to the edge, in metres.
    #[reflect(@0.1_f32..=10.0_f32)]
    pub radius: f32,
}

impl Default for Ring {
    fn default() -> Self {
        Self { radius: 1.0 }
    }
}

/// Nearly every game has states. The rings show only while the yard is open.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq, States)]
pub enum Yard {
    #[default]
    Open,
    Closed,
}

/// The sound of a ring. Loading it must work where nothing plays.
#[derive(Resource)]
struct Bell(#[expect(dead_code, reason = "nobody rings it")] Handle<AudioSource>);

pub struct LooksPlugin;

impl Plugin for LooksPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            PhysicsPlugins::default(),
            PhysicsDebugPlugin,
            OutlinePlugin::EXTRUDE_VERTEX,
            HanabiPlugin,
        ))
        .init_state::<Yard>()
        .add_systems(Startup, load_bell)
        .add_systems(
            Update,
            (
                draw_crates,
                draw_rings
                    .run_if(in_state(Yard::Open))
                    .run_if(resource_exists::<Bell>),
            ),
        );
    }
}

fn load_bell(files: Res<AssetServer>, mut commands: Commands) {
    commands.insert_resource(Bell(files.load("bell.ogg")));
}

fn draw_rings(
    rings: Query<(Entity, &Ring), Changed<Ring>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut commands: Commands,
) {
    for (thing, ring) in &rings {
        commands.entity(thing).insert((
            Mesh3d(meshes.add(Torus::new(ring.radius * 0.7, ring.radius))),
            MeshMaterial3d(materials.add(flat(Color::srgb(0.0, 0.8, 0.1)))),
        ));
    }
}

fn draw_crates(
    crates: Query<(Entity, &Cargo), Changed<Cargo>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut commands: Commands,
) {
    for (thing, cargo) in &crates {
        let color = match cargo {
            Cargo::Empty => Color::srgb(0.6, 0.5, 0.4),
            Cargo::Apples(_) => Color::srgb(0.9, 0.0, 0.0),
        };
        commands.entity(thing).insert((
            Mesh3d(meshes.add(Cuboid::new(1.0, 1.0, 1.0))),
            MeshMaterial3d(materials.add(flat(color))),
        ));
    }
}

fn flat(base_color: Color) -> StandardMaterial {
    StandardMaterial {
        base_color,
        unlit: true,
        ..default()
    }
}
