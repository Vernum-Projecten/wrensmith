// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the 3D view says while the next click is for a field.

use gpui_kit::assets::IconName;
use gpui_kit::component::ActiveTheme;
use gpui_kit::component::live_region::LiveRegion;
use gpui_kit::{AnyElement, Context, Window};

use super::view::SceneView;
use crate::engine::Engine;
use crate::language::Text;
use crate::pieces::{button, line};

impl SceneView {
    /// Says what the next click is for, and has a button that ends it.
    pub(super) fn about_the_click(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let field = self.engine.read(cx).points_for(&self.scene)?;
        let words = Text::new("scene.pointing.text").with(&[("name", field)]);
        let stop = button("stop-pointing", Text::new("scene.pointing.stop"));
        let stop = stop.on_click(cx.listener(|this, _, window, cx| {
            // The button goes, and the keyboard stays in the view.
            this.focus.focus(window, cx);
            this.engine.update(cx, Engine::end_pointing);
        }));
        let looks = (cx.theme().muted_foreground, IconName::Crosshair);
        let words = LiveRegion::new("points", words);
        let scroll = &self.about_pointing;
        Some(line("pointing", looks, words, scroll, [stop], window, cx))
    }
}
