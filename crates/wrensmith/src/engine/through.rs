// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The camera of a scene that the view looks through. The engine moves it in the picture, and here each move becomes an
//! edit, which is one step of undo.

use std::time::{Duration, Instant};

use async_channel::{Receiver, Sender};
use gpui_kit::Context;
use wrensmith_desk::DeskError;
use wrensmith_link::message::{
    CameraInGame, CameraMove, HandleSpace, MoveThings, PathInProject, ReasonCode, Refusal,
    SceneAuthor, ThingAt, ThingMove, ThingNumber,
};

use super::{Apart, Engine};
use crate::messages::{self, Topic};
use crate::scenes::reasons::tell_not_changed;

/// Moves that follow each other so fast are one, such as the lines of a wheel.
const ONE_MOVE: Duration = Duration::from_millis(600);

/// The camera, and the last move of one.
#[derive(Debug, Default)]
pub(super) struct Through {
    now: Option<(PathInProject, ThingNumber)>,
    last: Option<Move>,
    /// Who waits until the view left the camera.
    waiting: Vec<Sender<()>>,
}

#[derive(Debug)]
struct Move {
    scene: PathInProject,
    camera: ThingNumber,
    gesture: u64,
    at: Instant,
}

/// What the view says about the camera.
pub(crate) struct SeenThrough<'a> {
    pub(crate) camera: Option<&'a CameraInGame>,
    /// Neither the camera nor the view moves then.
    pub(crate) is_locked: bool,
}

impl Engine {
    /// Lets the view look through a camera of the scene in it.
    pub(crate) fn look_through(&mut self, camera: ThingNumber, cx: &mut Context<Self>) {
        self.move_camera(CameraMove::Through(camera), cx);
    }

    /// Looks again from where the person looked before.
    pub(crate) fn look_from_my_view(&mut self, cx: &mut Context<Self>) {
        self.move_camera(CameraMove::Back {}, cx);
    }

    /// Leaves the camera before its scene closes, because a move that still goes on is no edit yet. What comes back ends
    /// when the last place went to the desk.
    pub(crate) fn end_the_move(
        &mut self,
        closes: impl Fn(&PathInProject) -> bool,
        cx: &mut Context<Self>,
    ) -> Option<Receiver<()>> {
        self.through
            .now
            .as_ref()
            .filter(|(scene, _)| closes(scene))?;
        let (tells, hears) = async_channel::bounded(1);
        self.through.waiting.push(tells);
        self.look_from_my_view(cx);
        Some(hears)
    }

    /// Returns the camera that the view of a scene looks through.
    pub(crate) fn through(&self, scene: &PathInProject) -> Option<ThingNumber> {
        let (of, camera) = self.through.now.as_ref()?;
        (of == scene).then_some(*camera)
    }

    /// Returns what the view of a scene says about it.
    pub(crate) fn seen_through(&self, scene: &PathInProject) -> Option<SeenThrough<'_>> {
        let thing = self.through(scene)?;
        let cameras = self.aims(scene).map(|aims| &aims.cameras);
        Some(SeenThrough {
            camera: cameras.and_then(|all| all.iter().find(|camera| camera.thing == thing)),
            is_locked: self.has_one_apart(scene, &[thing], Apart::Locked),
        })
    }

    /// Hears from the engine through what it looks.
    pub(super) fn hear_of_the_camera(
        &mut self,
        scene: Option<&PathInProject>,
        camera: Option<ThingNumber>,
        cx: &mut Context<Self>,
    ) {
        let now = scene.cloned().zip(camera);
        if now.is_none() {
            self.through.waiting.clear();
        }
        if self.through.now != now {
            self.through.now = now;
            cx.notify();
        }
    }

    /// Forgets the camera, because no engine draws the scene any more.
    pub(super) fn forget_the_camera(&mut self) {
        self.through.now = None;
        self.through.waiting.clear();
    }

    /// Writes where a camera came to rest. Another scene can be in the view since then.
    pub(super) fn write_the_place(
        &mut self,
        scene: PathInProject,
        place: &ThingAt,
        without_transform: Vec<ThingNumber>,
        cx: &mut Context<Self>,
    ) {
        let (camera, at) = (place.thing, cx.background_executor().now());
        let last = self.through.last.as_ref().filter(|last| {
            last.scene == scene
                && last.camera == camera
                && at.saturating_duration_since(last.at) < ONE_MOVE
        });
        let new = || self.scenes.update(cx, |scenes, _| scenes.new_gesture());
        let gesture = last.map_or_else(new, |last| last.gesture);
        self.through.last = Some(Move {
            scene: scene.clone(),
            camera,
            gesture,
            at,
        });
        let question = MoveThings {
            scene: scene.clone(),
            things: vec![camera],
            by: ThingMove::To {
                translation: place.translation,
                rotation: place.rotation,
                without_transform,
            },
            space: HandleSpace::World,
            author: SceneAuthor::Person,
            gesture: Some(gesture),
        };
        let Some(asked) = self.scenes.read(cx).ask(question) else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let answer = asked.answer().await;
            // Fails when the window closed in the meantime.
            drop(this.update(cx, |this, cx| match answer {
                Ok(_) => messages::withdraw(Topic::NotChanged, cx),
                // It is there already, or its scene closed.
                Err(error) if has_nothing_to_do(&error) => {}
                Err(error) => {
                    tell_not_changed(&error, cx);
                    if this.through(&scene) == Some(camera) {
                        // The camera stays where the scene has it, and the view goes back there.
                        this.look_through(camera, cx);
                    }
                }
            }));
        })
        .detach();
    }
}

/// Whether the camera is where it was, or nobody has its scene open any more.
fn has_nothing_to_do(error: &DeskError) -> bool {
    match error {
        DeskError::Refused(Refusal::SceneNotOpen) => true,
        DeskError::Refused(Refusal::EditRefused { reason, .. }) => {
            let code = reason.as_ref().map(|reason| reason.code);
            code == Some(ReasonCode::NothingNamed)
        }
        _ => false,
    }
}
