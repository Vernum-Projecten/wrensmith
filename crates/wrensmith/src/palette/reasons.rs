// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Why a command in the list can do nothing now, when neither the project nor its window says it.

use gpui_kit::Action;
use gpui_kit::component::input::{Redo, Undo};

use crate::inspector::RemoveComponent;
use crate::language::Text;
use crate::menus::Item;
use crate::project::CloseProject;
use crate::scenes::{things, tools};
use crate::{assets, panels, scene_tree, theme};

/// `is_there` says whether the part of the window with the focus can run a command.
pub(super) fn usual(item: &Item, is_there: &dyn Fn(&dyn Action) -> bool) -> Option<Text> {
    let is = |other: &dyn Action| item.action().is_some_and(|it| it.partial_eq(other));
    if is(&Undo) {
        return Some(Text::new("scene.no_undo"));
    }
    if is(&Redo) {
        return Some(Text::new("scene.no_redo"));
    }
    if is(&tools::Wireframe) && item.state().off.is_some() {
        return Some(Text::new("tools.why_no_wireframe"));
    }
    if let Some(why) = item.action().and_then(tools::why_not) {
        return Some(why);
    }
    if let Some(why) = item.action().and_then(things::why_not) {
        return Some(why);
    }
    if let Some(why) = item.action().and_then(scene_tree::commands::why_not) {
        return Some(why);
    }
    if is(&RemoveComponent) {
        return Some(Text::new("inspector.remove.nothing"));
    }
    if let Some(why) = item.action().and_then(assets::commands::why_not) {
        return Some(why);
    }
    if item.is_edit() {
        return Some(Text::new("palette.why.no_text"));
    }
    let action = item.action()?;
    if let Some(why) = theme::why_not(action) {
        return Some(why);
    }
    if !is_there(&CloseProject) {
        return Some(Text::new("palette.why.no_project"));
    }
    panels::why_not(action, is_there)
}
