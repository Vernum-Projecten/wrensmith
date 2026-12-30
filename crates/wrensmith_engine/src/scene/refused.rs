// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a scene may name and the engine does not make.
//!
//! A world of Bevy (`.scn`, `.scn.ron`) would run in the engine as it is. It can name itself and
//! grow for ever, it can change resources that stay after the scene is closed, and a type in it
//! that is no component makes Bevy panic. A `.bsn` file and a model can do none of that.

use std::io;

use bevy::app::App;
use bevy::asset::io::Reader;
use bevy::asset::{AssetApp as _, AssetLoader, LoadContext};
use bevy::ecs::change_detection::ResMut;
use bevy::ecs::lifecycle::Insert;
use bevy::ecs::observer::On;
use bevy::ecs::system::{Commands, Query};
use bevy::reflect::TypePath;
use bevy::window::PrimaryWindow;
use bevy::world_serialization::{DynamicWorld, DynamicWorldRoot};
use wrensmith_link::message::ReasonCode;

use super::problems::{Problems, file_of};
use crate::trouble::Trouble;

pub(super) const NO_WORLDS: &str = "The view leaves this file out, because the engine shows no \
                                    worlds of Bevy (`.scn`, `.scn.ron`). It stays in the scene.";

/// Takes the place of the reader of Bevy for these files, so that they are not even read.
#[derive(TypePath)]
struct WorldRefuser;

#[expect(
    clippy::unused_async_trait_impl,
    reason = "Bevy asks for it, and there is nothing to wait for"
)]
impl AssetLoader for WorldRefuser {
    type Asset = DynamicWorld;
    type Settings = ();
    type Error = io::Error;

    async fn load(
        &self,
        _: &mut dyn Reader,
        (): &(),
        _: &mut LoadContext<'_>,
    ) -> Result<DynamicWorld, io::Error> {
        Err(io::Error::new(io::ErrorKind::Unsupported, NO_WORLDS))
    }

    fn extensions(&self) -> &[&str] {
        &["scn", "scn.ron"]
    }
}

pub(super) fn add_to(app: &mut App) {
    app.register_asset_loader(WorldRefuser)
        .add_observer(refuse_worlds)
        .add_observer(refuse_windows);
}

/// Takes the world away before Bevy makes its things. The settings beside a file can ask for the
/// reader of Bevy by its name, so refusing to read is not enough.
fn refuse_worlds(
    added: On<Insert<DynamicWorldRoot>>,
    worlds: Query<&DynamicWorldRoot>,
    mut problems: ResMut<Problems>,
    mut commands: Commands,
) {
    let path = worlds.get(added.entity).ok().and_then(|world| world.path());
    let file = path.and_then(file_of);
    problems.add(file, Trouble::new(ReasonCode::WorldOfBevy, NO_WORLDS));
    commands
        .entity(added.entity)
        .try_remove::<DynamicWorldRoot>();
}

/// The view is the one main window. With a second one Bevy finds neither.
fn refuse_windows(
    added: On<Insert<PrimaryWindow>>,
    mut problems: ResMut<Problems>,
    mut commands: Commands,
) {
    problems.add(
        None,
        Trouble::new(
            ReasonCode::SecondWindow,
            "The view leaves the main window of this scene out, because it has a window of its \
             own. It stays in the scene.",
        ),
    );
    commands.entity(added.entity).try_remove::<PrimaryWindow>();
}
