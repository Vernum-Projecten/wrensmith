// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The screens and measures of GPUI in the form of the file.

use std::rc::Rc;

use gpui_kit::{App, Bounds, DisplayId, Pixels, PlatformDisplay, point, px, size};
use wrensmith_project::window_place::{Rect, Screen, WindowPlace};

/// Returns the screens that are connected, the main one first.
pub(super) fn all(cx: &App) -> Vec<Screen> {
    displays(cx).iter().filter_map(screen).collect()
}

/// Returns the screen that a place is on.
pub(super) fn display(place: &WindowPlace, cx: &App) -> Option<DisplayId> {
    let displays = displays(cx);
    let on = |display: &&Rc<dyn PlatformDisplay>| {
        screen(display).is_some_and(|screen| {
            screen.id == place.screen_id && screen.bounds == place.screen_bounds
        })
    };
    let by_place = |display: &&Rc<dyn PlatformDisplay>| {
        rect(display.bounds()).is_some_and(|bounds| bounds == place.screen_bounds)
    };
    let found = displays.iter().find(on);
    let found = found.or_else(|| displays.iter().find(by_place));
    found.map(|display| display.id())
}

fn displays(cx: &App) -> Vec<Rc<dyn PlatformDisplay>> {
    let mut displays = cx.displays();
    let main = cx.primary_display().map(|main| main.id());
    // Sorting keeps the order of the others.
    displays.sort_by_key(|display| Some(display.id()) != main);
    displays
}

pub(super) fn screen(display: &Rc<dyn PlatformDisplay>) -> Option<Screen> {
    let bounds = rect(display.bounds())?;
    Some(Screen {
        id: id(display.as_ref(), &bounds),
        bounds,
        usable: rect(display.visible_bounds()).unwrap_or(bounds),
    })
}

/// Returns a name for the screen that stays the same at the next start.
///
/// X11 gives every screen the same empty id, and a screen of Wayland can lack a name. Its
/// position and size stand in for that.
fn id(display: &dyn PlatformDisplay, bounds: &Rect) -> String {
    match display.uuid() {
        Ok(id) if !id.is_nil() => id.to_string(),
        Ok(_) | Err(_) => format!(
            "{},{} {}x{}",
            bounds.x(),
            bounds.y(),
            bounds.width(),
            bounds.height()
        ),
    }
}

pub(super) fn rect(bounds: Bounds<Pixels>) -> Option<Rect> {
    let Bounds { origin, size } = bounds;
    Rect::new(
        origin.x.into(),
        origin.y.into(),
        size.width.into(),
        size.height.into(),
    )
}

#[expect(
    clippy::disallowed_methods,
    reason = "the system places windows in pixels"
)]
pub(super) fn bounds(rect: &Rect) -> Bounds<Pixels> {
    Bounds::new(
        point(px(rect.x()), px(rect.y())),
        size(px(rect.width()), px(rect.height())),
    )
}
