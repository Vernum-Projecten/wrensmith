// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a person types in a field beside the view, and no scene has yet. A save and a close take it along.

use std::collections::BTreeMap;
use std::rc::Rc;

use gpui_kit::{App, Context, Entity, Window};
use wrensmith_link::message::PathInProject;

use super::OpenScenes;

/// Sends the text. With the window of the field it can say there why a text is no value.
type Send = Rc<dyn Fn(Option<&mut Window>, &mut App)>;

/// The places with fields in a window, such as the tree, by a name of their own.
pub(super) type Typed = BTreeMap<&'static str, Fields>;

pub(super) struct Fields {
    /// The scene that the text in a field is for.
    scene: Option<PathInProject>,
    send: Send,
}

impl OpenScenes {
    /// Notes who sends the text of these fields.
    pub(crate) fn fields_are_sent_by(
        &mut self,
        fields: &'static str,
        send: impl Fn(Option<&mut Window>, &mut App) + 'static,
    ) {
        let send = Rc::new(send);
        self.typed.insert(fields, Fields { scene: None, send });
    }

    /// Notes that one of these fields has a text for this scene, or that none has one.
    pub(crate) fn is_typed_for(
        &mut self,
        fields: &'static str,
        scene: Option<PathInProject>,
        cx: &mut Context<Self>,
    ) {
        if let Some(fields) = self.typed.get_mut(fields)
            && fields.scene != scene
        {
            fields.scene = scene;
            cx.notify();
        }
    }

    /// Whether a field has a text that this scene does not have yet.
    pub(crate) fn has_typed(&self, scene: &PathInProject) -> bool {
        let mut fields = self.typed.values();
        fields.any(|it| it.scene.as_ref() == Some(scene))
    }
}

/// Sends what stands in the fields of a window. The desk takes the questions in their order, so a save, a close or
/// [`Deciding::finish_edits`](super::Deciding::finish_edits) right behind this has the edits.
pub(crate) fn send_typed(
    scenes: &Entity<OpenScenes>,
    mut window: Option<&mut Window>,
    cx: &mut App,
) {
    let fields = scenes.read(cx).typed.values();
    let all: Vec<Send> = fields.map(|it| Rc::clone(&it.send)).collect();
    for send in all {
        send(window.as_deref_mut(), cx);
    }
}
