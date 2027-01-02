// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a person typed or chose in a field beside the view, and no scene has yet. A save and a close take it along.

use std::collections::BTreeMap;
use std::rc::Rc;

use async_channel::Receiver;
use gpui_kit::{App, AppContext, Context, Entity, SharedString, Task, Window};
use wrensmith_link::message::PathInProject;

use super::OpenScenes;

/// With the window of the field it says there why something is no value, and without it a message says why the desk
/// refuses it.
type Send = Rc<dyn Fn(Option<&mut Window>, &mut App) -> Sent>;

/// What became of the texts in the fields.
#[derive(Default)]
pub(crate) struct Sent {
    /// Ends when the desk took or refused everything. Dropping it takes nothing back. Nothing when no scene gets an
    /// edit, or when all of them stand in the row of the desk already.
    pub(crate) wait: Option<Task<()>>,
    /// A sentence for each text that cannot be saved.
    pub(crate) no_value: Vec<SharedString>,
}

/// The fields in one part of a window.
#[derive(Default)]
struct Fields {
    /// The scene that a text in them is for.
    scene: Option<PathInProject>,
    /// Undo took typing in one of them back.
    can_redo: bool,
    send: Option<Send>,
}

/// All fields of a window, by the name of their part.
#[derive(Default)]
pub(super) struct Typed(BTreeMap<&'static str, Fields>);

impl OpenScenes {
    /// Notes who sends what stands in the fields of this part of the window.
    pub(crate) fn fields_are_sent_by(
        &mut self,
        part: &'static str,
        send: impl Fn(Option<&mut Window>, &mut App) -> Sent + 'static,
    ) {
        self.typed.0.entry(part).or_default().send = Some(Rc::new(send));
    }

    /// Notes that a field of this part has a text for this scene, or that none has one.
    pub(crate) fn is_typed_for(
        &mut self,
        part: &'static str,
        scene: Option<PathInProject>,
        cx: &mut Context<Self>,
    ) {
        let fields = self.typed.0.entry(part).or_default();
        if fields.scene != scene {
            fields.scene = scene;
            cx.notify();
        }
    }

    /// Notes whether redo can bring typing back in a field of this part.
    pub(crate) fn can_redo_in(
        &mut self,
        part: &'static str,
        can_redo: bool,
        cx: &mut Context<Self>,
    ) {
        let fields = self.typed.0.entry(part).or_default();
        if fields.can_redo != can_redo {
            fields.can_redo = can_redo;
            cx.notify();
        }
    }

    pub(crate) fn can_redo_typing(&self) -> bool {
        self.typed.0.values().any(|fields| fields.can_redo)
    }

    /// Returns the scene for which a text stands in a field.
    pub(crate) fn typed_in(&self) -> Option<&PathInProject> {
        self.typed
            .0
            .values()
            .find_map(|fields| fields.scene.as_ref())
    }

    /// Whether a field has a text that this scene does not have yet.
    pub(crate) fn has_typed(&self, scene: &PathInProject) -> bool {
        let mut all = self.typed.0.values();
        all.any(|fields| fields.scene.as_ref() == Some(scene))
    }
}

/// Sends what stands in the fields. The desk takes the questions in their order.
pub(crate) fn send_typed(
    scenes: &Entity<OpenScenes>,
    mut window: Option<&mut Window>,
    cx: &mut App,
) -> Sent {
    let all = scenes.read(cx).typed.0.values();
    let all: Vec<_> = all.filter_map(|fields| fields.send.clone()).collect();
    let (mut waits, mut no_value) = (Vec::new(), Vec::new());
    for send in all {
        let sent = send(window.as_deref_mut(), cx);
        waits.extend(sent.wait);
        no_value.extend(sent.no_value);
    }
    let wait = (!waits.is_empty()).then(|| {
        cx.background_spawn(async move {
            for wait in waits {
                wait.await;
            }
        })
    });
    Sent { wait, no_value }
}

/// Waits for work that nobody holds. Each piece of it has the other end of a channel, which closes with it.
pub(crate) fn until_done(all: Vec<Receiver<()>>, cx: &App) -> Option<Task<()>> {
    (!all.is_empty()).then(|| {
        cx.background_spawn(async move {
            for one in all {
                while one.recv().await.is_ok() {}
            }
        })
    })
}
