// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The line over a scene whose cameras show a player nothing, or one over the other.

use gpui_kit::assets::IconName;
use gpui_kit::component::ActiveTheme;
use gpui_kit::component::live_region::LiveRegion;
use gpui_kit::{AnyElement, App, SharedString, Window};
use wrensmith_link::message::{Aims, NamedThing};
use wrensmith_project::Foreign;

use super::view::SceneView;
use crate::language::Text;
use crate::pieces::line;

/// Returns what a player would see of the cameras, when that is hardly what a person wants.
fn words(aims: &Aims) -> Option<SharedString> {
    if aims.all_off {
        return Some(Text::new("cameras.all_off").into());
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
    Some(words)
}

impl SceneView {
    pub(super) fn about_the_cameras(&self, window: &Window, cx: &App) -> Option<AnyElement> {
        let words = words(self.engine.read(cx).aims(&self.scene)?)?;
        let words = LiveRegion::new("why", words);
        let looks = (cx.theme().warning, IconName::TriangleAlert);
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
