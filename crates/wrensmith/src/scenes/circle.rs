// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The line over a scene that is inside itself, perhaps through others. A game shows nothing of it then.

use gpui_kit::assets::IconName;
use gpui_kit::component::ActiveTheme;
use gpui_kit::component::live_region::LiveRegion;
use gpui_kit::{AnyElement, Context, SharedString, Window};
use wrensmith_link::message::{Reason, SceneEdit, ThingNumber};
use wrensmith_project::{Foreign, scenes};

use super::unseen::edit_of;
use super::view::SceneView;
use crate::language::Text;
use crate::pieces::{line, line_button};

/// Says which two scenes are inside each other.
pub(super) fn words(reason: &Reason) -> SharedString {
    let name = |place: usize| {
        let file = reason.values.get(place)?.as_str();
        let file = file.strip_prefix(scenes::ASSETS).unwrap_or(file);
        Some(Foreign::<String>::from(file.trim_start_matches('/')).to_string())
    };
    let first = name(0).unwrap_or_default();
    // The engine only knows one of them.
    match name(1).filter(|second| *second != first) {
        Some(second) => {
            Text::new("reason.scenes_in_circle").with(&[("first", &first), ("second", &second)])
        }
        None => Text::new("reason.scene_is_in_itself").with(&[("name", &first)]),
    }
}

/// Returns the edit that takes out what leads to the circle.
fn takes_out(reason: &Reason) -> Option<SceneEdit> {
    let (key, things) = reason.values.get(2..)?.split_first()?;
    let things = things
        .iter()
        .map(|number| number.as_str().parse().map(ThingNumber));
    Some(SceneEdit::RemovePart {
        things: things.collect::<Result<_, _>>().ok()?,
        part: key.as_str().into(),
    })
}

impl SceneView {
    /// Says over the picture why a game shows nothing of this scene, with the button that takes the other one out.
    pub(super) fn about_the_circle(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let reason = self.engine.read(cx).circle(&self.scene)?;
        let (words, edit) = (words(reason), takes_out(reason)?);
        let name = Text::new("scene.take_out");
        let take = line_button("take-out", IconName::Unlink, name, window, cx);
        let take = take.on_click(cx.listener(move |this, _, window, cx| {
            // The button goes, and the keyboard stays in the view.
            this.focus.focus(window, cx);
            let question = edit_of(this.scene.clone(), edit.clone());
            let scenes = this.engine.read(cx).scenes().clone();
            scenes.update(cx, |scenes, cx| scenes.change(question, cx));
        }));
        let looks = (cx.theme().warning, IconName::TriangleAlert);
        let words = LiveRegion::new("why", words);
        Some(line(
            "in-circle",
            looks,
            words,
            &self.words,
            [take],
            window,
            cx,
        ))
    }
}
