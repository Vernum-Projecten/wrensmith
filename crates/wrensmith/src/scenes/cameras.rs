// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The line over a scene whose cameras are all off, or draw one over the other.

use gpui_kit::assets::IconName;
use gpui_kit::component::ActiveTheme;
use gpui_kit::component::live_region::LiveRegion;
use gpui_kit::{AnyElement, App, SharedString, Window};
use wrensmith_link::message::{Aims, NamedThing};
use wrensmith_project::Foreign;

use super::view::SceneView;
use crate::language::Text;
use crate::pieces::{is_tight, line, short_line};

/// Returns what is hardly what a person wants of the cameras, and the same in a few words.
fn words(aims: &Aims) -> Option<(SharedString, Text)> {
    if aims.all_off {
        let short = Text::new("cameras.all_off_short");
        return Some((Text::new("cameras.all_off").into(), short));
    }
    let [one, other] = aims.same_order.as_ref()?;
    let name = |of: &NamedThing| {
        let name = of.name.as_ref()?;
        Some(Foreign::<String>::from(name.as_str()).to_string())
    };
    let words = match (name(one), name(other)) {
        (Some(first), Some(second)) if one.thing != other.thing => {
            Text::new("cameras.same_order").with(&[("one", &first), ("other", &second)])
        }
        _ => Text::new("cameras.same_order_without_names").into(),
    };
    Some((words, Text::new("cameras.same_order_short")))
}

impl SceneView {
    pub(super) fn about_the_cameras(&self, window: &Window, cx: &App) -> Option<AnyElement> {
        let (words, short) = words(self.engine.read(cx).aims(&self.scene)?)?;
        let words = LiveRegion::new("why", words);
        let looks = (cx.theme().warning, IconName::TriangleAlert);
        if is_tight(window) {
            // The whole sentence would cover the tools.
            return Some(short_line(
                "about-cameras",
                looks,
                short.into(),
                words,
                None,
                cx,
            ));
        }
        Some(line(
            "about-cameras",
            looks,
            words,
            &self.words,
            [],
            window,
            cx,
        ))
    }
}
