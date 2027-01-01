// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the 3D view says about things that a person hid or locked.

use gpui_kit::assets::IconName;
use gpui_kit::component::ActiveTheme;
use gpui_kit::component::live_region::LiveRegion;
use gpui_kit::{AnyElement, App, Context, Entity, Window};

use super::reasons;
use super::view::SceneView;
use crate::engine::{Apart, Engine};
use crate::language::Text;
use crate::pieces::{line, line_button};

/// Says why the keys of the view leave the selection alone. What nobody sees is not changed there by accident.
pub(super) fn why_not(engine: &Engine, how: &[Apart]) -> Option<Text> {
    let scene = engine.scene_in_view()?;
    let things = engine.selected(scene);
    let has = |apart| how.contains(&apart) && engine.has_one_apart(scene, things, apart);
    if has(Apart::Hidden) {
        return Some(Text::new("things.one_is_hidden"));
    }
    has(Apart::Locked).then(|| Text::new("things.one_is_locked"))
}

/// Whether a command waits until everything shows, and says so. In the tree a person sees what they change.
pub(super) fn has_to_show_first(engine: &Entity<Engine>, window: &Window, cx: &mut App) -> bool {
    let is_in_tree = |context: &gpui_kit::KeyContext| context.contains("SceneTree");
    if window.context_stack().iter().any(is_in_tree) {
        return false;
    }
    let why = why_not(engine.read(cx), &[Apart::Hidden]);
    if let Some(why) = why {
        reasons::say_not_changed(why.into(), cx);
    }
    why.is_some()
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
        let show = line_button("show-all", IconName::Eye, name, window, cx);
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
