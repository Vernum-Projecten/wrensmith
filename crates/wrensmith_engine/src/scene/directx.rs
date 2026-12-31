// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Tells the user what Bevy 0.20 draws wrong with DirectX 12.
//!
//! naga 30 writes the shaders, and gives some of them the wrong number of a thing or of a point:
//! <https://github.com/gfx-rs/wgpu/issues/4564>. wgpu 31 has the repair. A test in `tests/it/sprites.rs`
//! fails when this can go.

use bevy::app::{App, Update};
use bevy::ecs::change_detection::{Res, ResMut};
use bevy::ecs::query::With;
use bevy::ecs::system::Query;
use bevy::mesh::morph::MeshMorphWeights;
use bevy::render::renderer::RenderAdapterInfo;
use bevy::sprite::Sprite;
use wgpu::Backend;
use wrensmith_link::message::ReasonCode;

use super::Problems;
use crate::trouble::Trouble;

const TEXT: &str = "This computer draws with DirectX 12, and Bevy 0.20 has a fault there. Sprites and \
                    outlines can be missing or in the wrong place, and a model that changes its shape \
                    can have the wrong one. The scene is right, but the game has the same fault on such a \
                    computer. A newer driver for the graphics card can bring Vulkan, which draws all of \
                    it right.";

pub(super) fn add_to(app: &mut App) {
    app.add_systems(Update, warn_of_wrong_shapes);
}

fn warn_of_wrong_shapes(
    card: Option<Res<RenderAdapterInfo>>,
    sprites: Query<(), With<Sprite>>,
    models: Query<(), With<MeshMorphWeights>>,
    mut problems: ResMut<Problems>,
) {
    if let Some(card) = card {
        let is_hit = is_hit(sprites.iter().count(), !models.is_empty());
        warn(&mut problems, card.backend, is_hit);
    }
}

/// The first sprite is always right. Outlines come from add-ons, which this view does not have.
const fn is_hit(sprites: usize, has_moving_shape: bool) -> bool {
    sprites > 1 || has_moving_shape
}

/// A scene hears of it once, and again when it had no such thing in between.
fn warn(problems: &mut Problems, backend: Backend, is_hit: bool) {
    if backend != Backend::Dx12 {
        return;
    }
    let trouble = Trouble::new(ReasonCode::WrongWithDirectX12, TEXT);
    if is_hit {
        problems.add(None, trouble);
    } else {
        problems.take_back(&trouble);
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;
    use std::thread;
    use std::time::Instant;

    use wgpu::{AdapterInfo, DeviceType};
    use wrensmith_link::app::Engine;
    use wrensmith_link::engine::{FromApp, Link};
    use wrensmith_link::message::{
        EditScene, Event, LoadScene, Question, SceneAuthor, SceneCommand, SceneEdit, ThingNumber,
        Undo,
    };
    use wrensmith_project::ProjectRoot;

    use super::*;
    use crate::desk::{self, LONG, Outcome, both_sides, scene};
    use crate::disk;
    use crate::pace::tests::{engine, round};
    use crate::questions::{self, Questions};
    use crate::scene::Files;

    /// A triangle that one morph target bends.
    const MODEL: &str = r#"{
        "asset": { "version": "2.0" }, "scene": 0, "scenes": [{ "nodes": [0] }],
        "nodes": [{ "mesh": 0 }],
        "meshes": [{ "weights": [0.5], "primitives": [
            { "attributes": { "POSITION": 0 }, "targets": [{ "POSITION": 1 }] }
        ] }],
        "accessors": [
            { "bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3",
              "min": [0, 0, 0], "max": [1, 1, 0] },
            { "bufferView": 1, "componentType": 5126, "count": 3, "type": "VEC3",
              "min": [0, 0, 1], "max": [0, 0, 1] }
        ],
        "bufferViews": [
            { "buffer": 0, "byteOffset": 0, "byteLength": 36 },
            { "buffer": 0, "byteOffset": 36, "byteLength": 36 }
        ],
        "buffers": [{ "byteLength": 72, "uri": "data:application/octet-stream;base64,AAAAAAAAAAAAAAAAAACAPwAAAAAAAAAAAAAAAAAAgD8AAAAAAAAAAAAAAAAAAIA/AAAAAAAAAAAAAIA/AAAAAAAAAAAAAIA/" }]
    }"#;

    const SPRITE: &str = "bevy_sprite::sprite::Sprite";

    /// What the app hears about DirectX 12: that something is drawn wrong, or that this is over.
    fn told(problems: &Problems) -> Vec<bool> {
        let code = ReasonCode::WrongWithDirectX12;
        let one = |event: &Event| match event {
            Event::Problem { reason, .. } => {
                (reason.as_ref().map(|reason| reason.code) == Some(code)).then_some(true)
            }
            Event::ProblemGone { reason, .. } => (*reason == code).then_some(false),
            _ => None,
        };
        problems.waiting().filter_map(one).collect()
    }

    #[test]
    fn only_what_directx_12_draws_wrong_is_told_and_once() {
        let count = |backend, sprites, has_moving_shape| {
            let mut problems = Problems::default();
            for _round in 0..2 {
                warn(&mut problems, backend, is_hit(sprites, has_moving_shape));
            }
            told(&problems).len()
        };
        assert_eq!(count(Backend::Dx12, 2, false), 1);
        assert_eq!(count(Backend::Dx12, 0, true), 1);
        assert_eq!(count(Backend::Dx12, 1, false), 0);
        for backend in [Backend::Vulkan, Backend::Metal] {
            assert_eq!(count(backend, 2, true), 0);
        }
    }

    #[test]
    fn a_problem_that_the_app_did_not_take_yet_is_not_told_after_its_end() {
        let mut problems = Problems::default();
        for is_hit in [true, false, true, false] {
            warn(&mut problems, Backend::Dx12, is_hit);
        }
        assert_eq!(told(&problems), [false]);
        warn(&mut problems, Backend::Dx12, true);
        assert_eq!(told(&problems), [false, true]);
    }

    /// An engine that takes its card for one with DirectX 12, and the app that asks it.
    struct Asker {
        app: App,
        editor: Engine,
        link: Link,
    }

    impl Asker {
        fn opens(around: &Path, text: &str) -> Outcome<Self> {
            fs::create_dir_all(around.join("assets"))?;
            fs::write(around.join(desk::SCENE), text)?;
            fs::write(around.join("assets/bends.gltf"), MODEL)?;
            let mut app = engine();
            let card = AdapterInfo::new(DeviceType::DiscreteGpu, Backend::Dx12);
            app.insert_resource(RenderAdapterInfo::new(card));
            app.world()
                .resource::<Files>()
                .open(ProjectRoot::open(around)?);
            let (editor, link) = both_sides(around)?;
            let mut asker = Self { app, editor, link };
            asker.ask(LoadScene { scene: scene() })?;
            Ok(asker)
        }

        fn ask<Q: Question>(&mut self, question: Q) -> Outcome {
            let answer = self.editor.ask(question, LONG);
            let answer = thread::spawn(move || answer.wait().map(drop));
            while !answer.is_finished() {
                if let Some(FromApp::Asked(asked)) =
                    self.link.next_within(std::time::Duration::from_millis(1))
                {
                    self.app.world_mut().resource_mut::<Questions>().add(asked);
                }
                self.round();
            }
            Ok(answer.join().map_err(|_panic| "a panic")??)
        }

        fn round(&mut self) {
            disk::work(self.app.world_mut());
            questions::work(self.app.world_mut());
            round(&mut self.app);
        }

        /// Works until the app would have heard this, and nothing else about DirectX 12.
        fn hears(&mut self, expected: &[bool]) {
            let start = Instant::now();
            loop {
                let told = told(self.app.world().resource::<Problems>());
                if told == expected {
                    return;
                }
                assert!(start.elapsed() < LONG, "{told:?} and not {expected:?}");
                self.round();
            }
        }

        /// As if the app took what it was told.
        fn takes(&mut self) {
            let mut problems = self.app.world_mut().resource_mut::<Problems>();
            problems.forget_waiting();
        }
    }

    #[test]
    fn a_scene_hears_it_as_long_as_it_has_a_second_sprite() -> Outcome {
        let around = tempfile::tempdir()?;
        let text = format!("#One {SPRITE} -- #Two {SPRITE}");
        let mut asker = Asker::opens(around.path(), &text)?;
        asker.hears(&[true]);
        asker.takes();
        asker.ask(EditScene {
            scene: scene(),
            command: SceneCommand {
                name: None,
                author: SceneAuthor::Person,
                edits: vec![SceneEdit::Remove {
                    things: vec![ThingNumber(2)],
                }],
                gesture: None,
            },
        })?;
        asker.hears(&[false]);
        asker.takes();
        asker.ask(Undo { scene: scene() })?;
        asker.hears(&[true]);
        Ok(())
    }

    /// The model comes from a file, as Bevy reads it, so this knows what Bevy gives such a one.
    #[test]
    fn a_scene_with_a_model_that_changes_its_shape_hears_it() -> Outcome {
        let around = tempfile::tempdir()?;
        let model = "bevy_world_serialization::components::WorldAssetRoot(\"bends.gltf#Scene0\")";
        let mut asker = Asker::opens(around.path(), &format!("#Bends {model}"))?;
        asker.hears(&[true]);
        Ok(())
    }
}
