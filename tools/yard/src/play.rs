// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What happens while somebody plays. The view never adds this.

use bevy::prelude::*;

use crate::looks::Yard;

/// Walks to and fro.
#[derive(Clone, Component, Debug, Default, Reflect)]
#[reflect(Component, Default)]
#[require(Transform)]
pub struct Patrol {
    /// The length of the way, in metres.
    pub distance: f32,
    /// Metres in a second.
    pub speed: f32,
}

pub struct PlayPlugin;

impl Plugin for PlayPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, (walk, close));
    }
}

fn walk(time: Res<Time>, mut guards: Query<(&Patrol, &mut Transform)>) {
    for (patrol, mut place) in &mut guards {
        let way = (time.elapsed_secs() * patrol.speed).sin();
        place.translation.x = way * patrol.distance / 2.0;
    }
}

/// New rings stay unseen once the yard is closed.
fn close(keys: Res<ButtonInput<KeyCode>>, mut yard: ResMut<NextState<Yard>>) {
    if keys.just_pressed(KeyCode::KeyC) {
        yard.set(Yard::Closed);
    }
}
