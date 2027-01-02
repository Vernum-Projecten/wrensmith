// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the view says while it looks through a camera of the scene: a line with the way back, and a frame.

use gpui_kit::assets::IconName;
use gpui_kit::base::TestSupportExt;
use gpui_kit::component::live_region::LiveRegion;
use gpui_kit::component::{ActiveTheme, Icon};
use gpui_kit::{
    AnyElement, App, Context, InteractiveElement, IntoElement, SharedString, Styled, Window, div,
};
use wrensmith_project::Foreign;

use super::tools;
use super::view::SceneView;
use crate::engine::{Engine, SeenThrough};
use crate::kinds::Kind;
use crate::language::Text;
use crate::pieces::{button, is_tight, line, short_line};
use crate::theme::scaled;

/// How thick the frame is, in the pixels of the designs.
const FRAME: f32 = 2.;

fn name(seen: &SeenThrough<'_>) -> SharedString {
    let name = seen.camera.and_then(|camera| camera.name.as_ref());
    match name {
        Some(name) => Foreign::<String>::from(name.as_str()).to_string().into(),
        None => Text::new("through.a_camera").into(),
    }
}

impl SceneView {
    /// Says through which camera the person looks, with the way back. In a small window and below another line it is the
    /// name and the button, and a screen reader hears all of it there too.
    pub(super) fn about_the_camera_of_the_view(
        &self,
        is_below_another: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let seen = self.engine.read(cx).seen_through(&self.scene)?;
        let (name, is_locked) = (name(&seen), seen.is_locked);
        let words = if is_locked {
            Text::new("through.locked")
        } else {
            Text::new("through.moves")
        };
        let words = LiveRegion::new("why", words.with(&[("name", &name)]));
        let icon = if is_locked {
            Icon::new(IconName::Lock)
        } else {
            Icon::new(Kind::Camera)
        };
        let back = button("my-view", tools::BACK);
        let back = back.on_click(cx.listener(|this, _, window, cx| {
            // The button goes, and the keyboard stays in the view.
            this.focus.focus(window, cx);
            this.engine.update(cx, Engine::look_from_my_view);
        }));
        let colour = cx.theme().drag_border;
        if !is_below_another && !is_tight(window) {
            let scroll = &self.words;
            return Some(line(
                "through",
                (colour, icon),
                words,
                scroll,
                [back],
                window,
                cx,
            ));
        }
        let looks = (colour, icon);
        Some(short_line("through", looks, name, words, Some(back), cx))
    }
}

/// Makes the frame around the whole view. The pointer goes through it.
pub(super) fn frame(cx: &App) -> impl IntoElement + use<> {
    div()
        .id("through-frame")
        .test_support()
        .absolute()
        .inset_0()
        .border(scaled(FRAME, cx))
        .border_color(cx.theme().drag_border)
}
