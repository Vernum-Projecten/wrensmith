// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the 3D view says about things that a person hid or locked.

use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::component::ActiveTheme;
use gpui_kit::component::live_region::LiveRegion;
use gpui_kit::component::notification::NotificationType;
use gpui_kit::{AnyElement, App, Context, Entity, Window};
use wrensmith_link::message::{PathInProject, StepNumber, Undo};

use super::open::Opened;
use super::things::{self, Then};
use super::view::SceneView;
use crate::engine::{Apart, Engine, refuse};
use crate::language::Text;
use crate::messages::{self, Message, Offer, Topic};
use crate::pieces::{button_with_icon, line};

/// Says why the keys of the view leave the selection alone. What nobody sees is not changed there by accident.
pub(super) fn why_not(engine: &Engine, scene: &PathInProject, how: &[Apart]) -> Option<Text> {
    let things = engine.selected(scene);
    let has = |apart| how.contains(&apart) && engine.has_one_apart(scene, things, apart);
    if has(Apart::Hidden) {
        return Some(Text::new("things.one_is_hidden"));
    }
    has(Apart::Locked).then(|| Text::new("things.one_is_locked"))
}

/// Whether a command does nothing until everything shows, and says so. In the tree a person sees what they change.
///
/// Ask it when it is the turn of the command, because a click right before it can choose something else.
pub(super) fn has_to_show_first(
    engine: &Entity<Engine>,
    scene: &PathInProject,
    window: &Window,
    cx: &mut App,
) -> bool {
    let is_in_tree = |context: &gpui_kit::KeyContext| context.contains("SceneTree");
    if window.context_stack().iter().any(is_in_tree) {
        return false;
    }
    let why = why_not(engine.read(cx), scene, &[Apart::Hidden]);
    if let Some(why) = why {
        refuse(engine, scene, why, cx);
    }
    why.is_some()
}

/// Says that something hidden went with what a person removed, and offers to take that step back.
pub(crate) fn say_gone(
    engine: Entity<Engine>,
    scene: PathInProject,
    step: StepNumber,
    cx: &mut App,
) {
    let undo = move |cx: &mut App| {
        messages::withdraw(Topic::NotChanged, cx);
        let opened = engine.read(cx).scenes().read(cx).get(&scene);
        if matches!(opened, Some(Opened::IsOpen(state)) if state.undo == Some(step)) {
            let undo = Undo {
                scene: scene.clone(),
            };
            things::ask(engine.clone(), undo, scene.clone(), Then::Nothing, cx);
        }
    };
    let message = Message {
        // The next change takes it away.
        topic: Topic::NotChanged,
        kind: NotificationType::Info,
        title: messages::words(Text::new("things.hidden_is_gone")),
        lines: Vec::new(),
        offers: vec![Offer {
            id: "undo-gone",
            name: Text::new("menu.edit.undo"),
            act: Rc::new(undo),
        }],
        on_close: None,
    };
    messages::show(message, cx);
}

impl SceneView {
    /// Says over an empty picture that everything is hidden, and has the button that shows it.
    pub(super) fn about_the_hidden(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !self.engine.read(cx).is_all_hidden(&self.scene) {
            return None;
        }
        let name = Text::new("scene.all_hidden.show");
        let show = button_with_icon("show-all", IconName::Eye, name, cx);
        let show = show.on_click(cx.listener(|this, _, window, cx| {
            // The button goes, and the keyboard stays in the view.
            this.focus.focus(window, cx);
            let scene = &this.scene;
            this.engine
                .update(cx, |engine, cx| engine.show_all(scene, cx));
        }));
        let looks = (cx.theme().warning, IconName::EyeOff);
        let words = LiveRegion::new("why", Text::new("scene.all_hidden.text"));
        let scroll = &self.about_hidden;
        Some(line("all-hidden", looks, words, scroll, [show], window, cx))
    }
}
