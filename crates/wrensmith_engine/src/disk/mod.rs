// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What other programs do to the files of the scenes that are open here, and to the folder of the project.
//!
//! The engine writes nothing. A thread looks whether a file changed, away from the loop that draws.

#[cfg(test)]
mod tests;
mod watch;

use bevy::app::{App, Plugin};
use bevy::ecs::change_detection::Mut;
use bevy::ecs::world::World;
use wrensmith_link::Trouble;
use wrensmith_link::message::{Event, FolderFound, ReasonCode};
use wrensmith_project::{ProjectRoot, WrongFolder};
use wrensmith_scene::file::Look;
use wrensmith_scene::{Changes, ReadAgainError};

use crate::scene::{self, Files, Problems, Scenes, describe};
use watch::{Seen, Watch};

pub(crate) struct DiskPlugin;

impl Plugin for DiskPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Watch>();
    }
}

/// Takes what the thread found out, and tells it what to look at. Call it in each round.
pub(crate) fn work(world: &mut World) {
    world.resource_scope(|world, mut watch: Mut<Watch>| {
        while let Some(seen) = watch.take() {
            take_look(world, seen);
        }
        watch.follow(world.resource::<Scenes>(), world.resource::<Files>());
    });
    // Any thread that opens a file can see that the folder is not in its place.
    let project = world.resource::<Files>().project();
    for wrong in project.iter().flat_map(ProjectRoot::take_seen) {
        let found = match wrong {
            WrongFolder::Away => FolderFound::Nothing,
            WrongFolder::Another => FolderFound::Another,
        };
        let event = Event::FolderMissing { found };
        world.resource_mut::<Problems>().push(event);
    }
}

/// Does what belongs to a file that another program changed, or that is there again.
///
/// A file that is no scene any more changes nothing, because that program can still be at work.
fn take_look(world: &mut World, seen: Seen) {
    let Seen {
        path,
        place,
        known,
        look,
    } = seen;
    let opened = world.resource::<Scenes>().get(&path);
    if opened.is_none_or(|opened| opened.place != place) {
        return;
    }
    let mut refused = None;
    scene::edit(world, &path, |scene| {
        // Something else is known since then. The watch looks again.
        if scene.known() != known {
            return Changes::default();
        }
        match look {
            Ok(Look::Changed(text)) => match scene.read_again(&text) {
                Ok(done) => return done.changes,
                Err(ReadAgainError::InTheWay(_) | ReadAgainError::NoScene(_)) => {}
                Err(error) => refused = Some(describe(&error)),
            },
            Ok(Look::Gone) => scene.file_is_gone(),
            Ok(_) | Err(_) => {}
        }
        Changes::default()
    });
    if let Some(why) = refused {
        let trouble = Trouble::new(ReasonCode::SceneBroken, why.clone()).with(&why);
        scene::tell_problem(world, &path, trouble);
    }
}
