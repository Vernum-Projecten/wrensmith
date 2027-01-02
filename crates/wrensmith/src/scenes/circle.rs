// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The line over a scene that is inside itself, perhaps through others. A game shows nothing of it then.

use gpui_kit::assets::IconName;
use gpui_kit::component::ActiveTheme;
use gpui_kit::component::live_region::LiveRegion;
use gpui_kit::{AnyElement, Context, SharedString, Window};
use wrensmith_link::message::{self, PathInProject, ReadTree, Reason, SceneEdit, SceneText};
use wrensmith_project::{Foreign, scenes};

use super::reasons;
use super::unseen::edit_of;
use super::view::SceneView;
use crate::language::Text;
use crate::pieces::{button_with_icon, line};

/// Returns the file of a scene as people know it.
fn name(reason: &Reason, place: usize) -> Option<String> {
    let file = reason.values.get(place)?.as_str();
    let file = file.strip_prefix(scenes::ASSETS).unwrap_or(file);
    Some(Foreign::<String>::from(file.trim_start_matches('/')).to_string())
}

/// Says which two scenes are inside each other. `scene` is the one that shows nothing because of them.
pub(super) fn words(reason: &Reason, scene: Option<&PathInProject>) -> SharedString {
    let first = name(reason, 0).unwrap_or_default();
    // The engine only knows one of them.
    let second = name(reason, 1).unwrap_or_else(|| first.clone());
    let held = reason.values.get(1).map(message::Text::as_str);
    let is_further_in = held.is_some() && held != scene.map(PathInProject::as_str);
    let text = match (is_further_in, first == second) {
        (false, false) => Text::new("reason.scenes_in_circle"),
        (false, true) => Text::new("reason.scene_is_in_itself"),
        (true, false) => Text::new("reason.circle_further_in"),
        (true, true) => Text::new("reason.scene_further_in_is_in_itself"),
    };
    text.with(&[("first", &first), ("second", &second)])
}

impl SceneView {
    /// Says over the picture why a game shows nothing of this scene, with the button that takes the other one out.
    pub(super) fn about_the_circle(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let reason = self.engine.read(cx).circle(&self.scene)?;
        let words = LiveRegion::new("why", words(reason, Some(&self.scene)));
        let (other, key) = (name(reason, 2)?, reason.values.get(3)?.as_str().into());
        let label = Text::new("scene.take_out").with(&[("name", &other)]);
        let take = button_with_icon("take-out", IconName::Unlink, label, cx);
        let take = take.on_click(cx.listener(move |this, _, window, cx| {
            // The button goes, and the keyboard stays in the view.
            this.focus.focus(window, cx);
            this.take_out(&key, cx);
        }));
        let looks = (cx.theme().warning, IconName::TriangleAlert);
        let scroll = &self.words;
        Some(line("in-circle", looks, words, scroll, [take], window, cx))
    }

    /// Takes the other scene out of each thing as one step of undo. The things stay, with the places that somebody chose.
    fn take_out(&self, key: &SceneText, cx: &Context<Self>) {
        let (key, scene) = (key.clone(), self.scene.clone());
        let scenes = self.engine.read(cx).scenes().clone();
        let tree = scenes.read(cx).ask(ReadTree {
            scene: scene.clone(),
        });
        let Some(tree) = tree else { return };
        cx.spawn(async move |_, cx| match tree.answer().await {
            Ok(tree) => {
                let things = tree.into_iter().map(|one| one.info);
                let things = things.filter(|thing| thing.parts.contains(&key));
                let things: Vec<_> = things.map(|thing| thing.thing).collect();
                // Somebody was faster.
                if things.is_empty() {
                    return;
                }
                let question = edit_of(scene, SceneEdit::RemovePart { things, part: key });
                scenes.update(cx, |scenes, cx| scenes.change(question, cx));
            }
            Err(error) => cx.update(|cx| reasons::tell_not_changed(&error, cx)),
        })
        .detach();
    }
}
