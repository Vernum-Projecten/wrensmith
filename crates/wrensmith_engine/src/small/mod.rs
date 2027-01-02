// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Small pictures of the models and pictures of a project, for a list of files (ADR 0061).
//!
//! The app starts an engine of its own for them, without a view. A model that takes too much memory or breaks the graphics
//! card ends only that one, and the view of the person never waits. So what is drawn here has the world for itself.

mod model;
mod shrink;

use std::any::TypeId;
use std::collections::VecDeque;
use std::path::Path;

use bevy::app::{App, Last, Plugin};
use bevy::asset::{AssetPath, AssetServer, LoadState, RecursiveDependencyLoadState, UntypedHandle};
use bevy::ecs::resource::Resource;
use bevy::ecs::world::World;
use bevy::gltf::Gltf;
use bevy::image::Image;
use wrensmith_link::Trouble;
use wrensmith_link::engine::Reply;
use wrensmith_link::message::{
    DrawSmallPicture, PathInProject, ReasonCode, Refusal, SmallPicture, Text,
};

use crate::pace::Redraw;
use crate::scene::{self, ASSETS, Files, explain_file};
use model::Model;

/// The sides that a small picture can have, in pixels.
const SIDES: std::ops::RangeInclusive<u32> = 16..=512;

/// So many rounds without reading mean that nothing more comes, also when a texture is missing.
const CALM: u8 = 2;

pub(crate) struct SmallPlugin;

impl Plugin for SmallPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SmallPictures>().add_systems(Last, work);
        model::add_to(app);
    }
}

/// The small pictures that the app waits for.
#[derive(Default, Resource)]
pub(crate) struct SmallPictures {
    waiting: VecDeque<Wanted>,
    now: Option<Work>,
    /// The files of the one before. Bevy gives the same content for the same path until it let go of it, also when the
    /// file has another one now.
    before: Vec<AssetPath<'static>>,
}

impl SmallPictures {
    /// Whether another round has to come soon.
    pub(crate) fn is_busy(&self) -> bool {
        self.now.is_some() || !self.waiting.is_empty()
    }
}

struct Wanted {
    question: DrawSmallPicture,
    reply: Reply<DrawSmallPicture>,
}

struct Work {
    wanted: Wanted,
    /// Keeps the file and all that belongs to it.
    file: UntypedHandle,
    stage: Stage,
}

enum Stage {
    Reads { calm: u8 },
    Draws(Box<Model>),
}

/// Takes the question of the app. It is answered when its turn comes.
pub(crate) fn ask(world: &mut World, question: DrawSmallPicture, reply: Reply<DrawSmallPicture>) {
    if world.resource::<Files>().project().is_none() {
        reply.refuse(Refusal::NoProject);
    } else if !SIDES.contains(&question.side) || scene::in_view(world).is_some() {
        reply.refuse(Refusal::NotUnderstood);
    } else {
        let wanted = Wanted { question, reply };
        world
            .resource_mut::<SmallPictures>()
            .waiting
            .push_back(wanted);
    }
}

/// Goes one step on with the picture that is made now.
fn work(world: &mut World) {
    let Some(mut now) = next(world) else { return };
    if now.wanted.reply.is_cancelled() {
        end(world, now, Err(Refusal::Cancelled));
        return;
    }
    let step = match &mut now.stage {
        Stage::Reads { calm } => read(world, &now.file, calm),
        Stage::Draws(model) => model.go_on(world),
    };
    match step {
        Step::Waits => world.resource_mut::<SmallPictures>().now = Some(now),
        Step::Draws(scene) => {
            now.stage = Stage::Draws(Box::new(Model::place(
                world,
                scene,
                now.wanted.question.side,
            )));
            world.resource_mut::<SmallPictures>().now = Some(now);
        }
        Step::IsAPicture => {
            let made = shrink::picture(world, &now.file, now.wanted.question.side);
            end(world, now, made.map_err(refuse));
        }
        Step::Done(made) => end(world, now, made.map_err(refuse)),
    }
}

/// What comes of one step.
enum Step {
    Waits,
    /// The file is a model, and this stands in it.
    Draws(bevy::asset::Handle<bevy::world_serialization::WorldAsset>),
    /// The file is a picture.
    IsAPicture,
    /// The content of a PNG file, or why there is none.
    Done(Result<Vec<u8>, Trouble>),
}

/// Returns the one that goes on, or begins with the next one.
fn next(world: &mut World) -> Option<Work> {
    let mut all = world.resource_mut::<SmallPictures>();
    if let Some(now) = all.now.take() {
        return Some(now);
    }
    if all.waiting.is_empty() {
        return None;
    }
    let server = world.resource::<AssetServer>();
    let before = &world.resource::<SmallPictures>().before;
    if before
        .iter()
        .any(|file| !server.get_path_ids(file).is_empty())
    {
        // The side of Bevy that draws lets them go too, and it works only when there is something to draw.
        world.resource_mut::<Redraw>().ask();
        return None;
    }
    let wanted = world.resource_mut::<SmallPictures>().waiting.pop_front()?;
    let Some(path) = in_assets(&wanted.question.file) else {
        let text = "Only files in the folder `assets` have a small picture.";
        wanted
            .reply
            .refuse(refuse(Trouble::new(ReasonCode::NotAFile, text)));
        return None;
    };
    let kind = if is_model(path.path()) {
        TypeId::of::<Gltf>()
    } else {
        TypeId::of::<Image>()
    };
    world.resource::<Files>().loading().listen();
    let file = scene::files_now(world).load(kind, path);
    Some(Work {
        wanted,
        file,
        stage: Stage::Reads { calm: 0 },
    })
}

fn in_assets(file: &PathInProject) -> Option<AssetPath<'static>> {
    let path = file.as_str().strip_prefix(ASSETS)?.strip_prefix('/')?;
    Some(AssetPath::from_path_buf(path.into()))
}

fn is_model(path: &Path) -> bool {
    let kind = path.extension().and_then(|kind| kind.to_str());
    kind.is_some_and(|kind| {
        ["glb", "gltf"]
            .iter()
            .any(|one| kind.eq_ignore_ascii_case(one))
    })
}

/// Waits for the file and for all that it names. A texture that is missing is left out.
fn read(world: &World, file: &UntypedHandle, calm: &mut u8) -> Step {
    let server = world.resource::<AssetServer>();
    let Some((own, _, all)) = server.get_load_states(file) else {
        return Step::Waits;
    };
    match own {
        LoadState::Failed(error) => return Step::Done(Err(explain_file(&error))),
        LoadState::Loaded => {}
        _ => return Step::Waits,
    }
    let is_over = match all {
        RecursiveDependencyLoadState::Loaded => true,
        // It fails with the first one, and others can still be on their way.
        RecursiveDependencyLoadState::Failed(_) => {
            let is_calm = !world.resource::<Files>().loading().is_reading();
            *calm = if is_calm { calm.saturating_add(1) } else { 0 };
            *calm >= CALM
        }
        _ => false,
    };
    if !is_over {
        return Step::Waits;
    }
    if file.type_id() == TypeId::of::<Image>() {
        return Step::IsAPicture;
    }
    match model::scene_of(world, file) {
        Some(scene) => Step::Draws(scene),
        None => Step::Done(Err(model::nothing())),
    }
}

/// Answers, and lets everything of the file go.
fn end(world: &mut World, work: Work, made: Result<Vec<u8>, Refusal>) {
    let Work {
        wanted,
        file,
        stage,
    } = work;
    if let Stage::Draws(model) = stage {
        model.remove(world);
    }
    drop(file);
    let heard = world.resource::<Files>().loading().heard();
    let files: Vec<PathInProject> = heard
        .into_iter()
        .filter_map(|name| name.try_into().ok())
        .collect();
    let server = scene::files_now(world);
    let paths = files.iter().filter_map(in_assets);
    world.resource_mut::<SmallPictures>().before = paths.map(|path| server.whole(path)).collect();
    match made {
        Ok(png) => {
            let mut picture = SmallPicture::default();
            picture.png = png.into();
            picture.files = files;
            wanted.reply.give(picture);
        }
        Err(refusal) => wanted.reply.refuse(refusal),
    }
}

fn refuse(why: Trouble) -> Refusal {
    Refusal::NoPicture {
        problem: Text::shortened(&why.text),
        reason: Some(why.into_reason()),
    }
}
