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

/// Returns the screen of a window as the list of all screens has it.
///
/// Wayland with a scale such as 150 percent gives a screen another size in the list than it
/// gives in a window, and a place would then seem to come from a screen that changed.
pub(super) fn of_window(display: &Rc<dyn PlatformDisplay>, cx: &App) -> Option<Screen> {
    let shown = (display.id(), screen(display)?);
    let listed = displays(cx);
    let listed = listed
        .iter()
        .filter_map(|one| Some((one.id(), screen(one)?)));
    Some(as_listed(shown, listed))
}

fn as_listed(
    (id, shown): (DisplayId, Screen),
    mut listed: impl Iterator<Item = (DisplayId, Screen)>,
) -> Screen {
    let same = listed.find(|(other, _)| *other == id);
    same.map_or(shown, |(_, screen)| screen)
}

fn screen(display: &Rc<dyn PlatformDisplay>) -> Option<Screen> {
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

#[cfg(test)]
mod tests {
    use gpui_kit::DisplayId;
    use wrensmith_project::window_place::{Rect, Screen, WindowLimits, WindowMode, WindowPlace};

    use super::as_listed;

    fn screen(name: &str, width: f32, height: f32) -> Screen {
        let bounds = Rect::new(0., 0., width, height).unwrap();
        Screen {
            id: name.to_owned(),
            bounds,
            usable: bounds,
        }
    }

    /// GPUI takes the real scale of 1.5 for the screen of a window, and 2 for the list.
    #[test]
    fn a_window_keeps_its_size_on_wayland_with_a_scale_between_two_numbers() {
        let own = (DisplayId::new(7), screen("DP-1", 2560., 1440.));
        let listed = [
            (DisplayId::new(6), screen("eDP-1", 1280., 720.)),
            (DisplayId::new(7), screen("DP-1", 1920., 1080.)),
        ];
        let saved = as_listed(own, listed.iter().cloned());
        let place = WindowPlace {
            bounds: Rect::new(0., 0., 2300., 1300.).unwrap(),
            mode: WindowMode::Normal,
            screen_id: saved.id,
            screen_bounds: saved.bounds,
        };
        let limits = WindowLimits {
            title_bar_height: 32.,
            smallest_width: 800.,
            smallest_height: 500.,
        };
        let listed = listed.map(|(_, screen)| screen);
        assert_eq!(place.fit(&listed, limits), Some(place));
    }
}
