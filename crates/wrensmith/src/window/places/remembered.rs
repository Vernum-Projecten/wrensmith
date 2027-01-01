// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Notices where a window goes.

use std::time::Duration;

use gpui_kit::{
    App, AppContext, Bounds, Context, Entity, OperatingSystem, Pixels, Size, Subscription, Task,
    Window, WindowBounds,
};
use wrensmith_project::window_place::{Rect, WindowMode, WindowPlace};

use super::{Places, Which, known, save, screens};
use crate::menus::SYSTEM;

/// How long a window stands still before its place is saved.
pub(super) const QUIET: Duration = Duration::from_millis(500);

/// Remembers the place of one window. Its window keeps it.
#[derive(Debug)]
pub(crate) struct Remembered {
    which: Which,
    /// Position and size of the window when it last filled no screen.
    normal: Option<Rect>,
    latest: Option<WindowPlace>,
    /// What this window saved.
    saved: Option<WindowPlace>,
    /// How we asked for it. The system can make an ordinary window first, and enlarge it later.
    asked: WindowMode,
    /// Where it opened, as we asked and as the system made it. Empty after the first move.
    opened: Vec<WindowPlace>,
    /// Waits until the window stands still.
    quiet: Option<Task<()>>,
    _moves: Subscription,
}

impl Remembered {
    /// Follows a window that just opened, when the app keeps places.
    pub(crate) fn new(which: Which, window: &mut Window, cx: &mut App) -> Option<Entity<Self>> {
        if !cx.has_global::<Places>() {
            return None;
        }
        let known = known(&which, gpui_kit::Size::default(), cx);
        let this = cx.new(|cx| {
            cx.on_release(Self::save_now).detach();
            let mut this = Self {
                which,
                normal: known.as_ref().map(|place| place.bounds),
                latest: None,
                saved: None,
                asked: known
                    .as_ref()
                    .map_or(WindowMode::Normal, |place| place.mode),
                opened: Vec::new(),
                quiet: None,
                _moves: cx.observe_window_bounds(window, Self::moved),
            };
            // The old place stays in the file until the window goes elsewhere, because a
            // screen that is gone now can come back.
            this.opened.extend(known);
            this.opened.extend(this.measure(window, cx));
            this
        });
        let open = &mut cx.global_mut::<Places>().open;
        open.retain(|window| window.upgrade().is_some());
        open.push(this.downgrade());
        Some(this)
    }

    /// Counts a size that the app gave this window as one that it opened with.
    pub(super) fn grew(&mut self, which: &Which, size: Size<Pixels>) {
        if self.which != *which {
            return;
        }
        let larger = self.opened.iter().filter_map(|place| {
            let (x, y) = (place.bounds.x(), place.bounds.y());
            Some(WindowPlace {
                bounds: Rect::new(x, y, size.width.into(), size.height.into())?,
                ..place.clone()
            })
        });
        let larger: Vec<_> = larger.collect();
        self.opened.extend(larger);
    }

    /// Runs for every small step of a move, so it writes nothing.
    fn moved(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.latest = self.measure(window, cx).or(self.latest.take());
        self.reached();
        self.quiet = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(QUIET).await;
            // Fails when the window closed, and that saved the place already.
            drop(this.update_in(cx, Self::settled));
        }));
    }

    /// Only now it is sure whether the system finished making the window large.
    fn settled(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(place) = self.measure(window, cx) {
            if place.mode == WindowMode::Normal {
                self.normal = Some(place.bounds);
            }
            self.latest = Some(place);
            // X11 tells when a window became full screen, but not when it was maximised.
            self.reached();
        }
        self.save_now(cx);
    }

    /// Notices that the window is as we asked for. Another mode from then on is a choice of
    /// the person.
    fn reached(&mut self) {
        let mode = self.latest.as_ref().map(|place| place.mode);
        if mode == Some(self.asked) {
            self.opened.retain(|place| place.mode == self.asked);
        }
    }

    /// Saves the last place when it is new.
    pub(super) fn save_now(&mut self, cx: &mut App) {
        if self.latest == self.saved {
            return;
        }
        if let Some(place) = self.latest.clone() {
            // Coming to the front reports the place too.
            if self.opened.iter().any(|opened| is_same(opened, &place)) {
                return;
            }
            self.opened.clear();
            self.saved = Some(place.clone());
            if let Some(saving) = save(self.which.clone(), place, cx) {
                saving.detach();
            }
        }
    }

    fn measure(&self, window: &Window, cx: &App) -> Option<WindowPlace> {
        // Windows calls a window in the taskbar an ordinary one, also when it was maximised.
        if SYSTEM == OperatingSystem::Windows && !window.is_visible() {
            return None;
        }
        let display = window.display(cx).or_else(|| cx.primary_display())?;
        let screen = screens::of_window(&display, cx)?;
        // With the shadow on Linux, because opening a window counts it too.
        let reported = window.window_bounds();
        let mode = match reported {
            // X11 does not report this one in the bounds.
            _ if window.is_fullscreen() => WindowMode::FullScreen,
            WindowBounds::Fullscreen(_) => WindowMode::FullScreen,
            WindowBounds::Maximized(_) => WindowMode::Maximized,
            WindowBounds::Windowed(_) => WindowMode::Normal,
        };
        let reported = reported.get_bounds();
        let bounds = if mode == WindowMode::Normal {
            screens::rect(outside_to_inside(reported, window))?
        } else {
            // X11 reports the screen here, so our own measure is better.
            self.normal.or_else(|| screens::rect(reported))?
        };
        Some(WindowPlace {
            bounds,
            mode,
            screen_id: screen.id,
            screen_bounds: screen.bounds,
        })
    }
}

/// Whether two places differ by no more than a system rounds a size to whole pixels.
fn is_same(one: &WindowPlace, other: &WindowPlace) -> bool {
    let sides = |place: &WindowPlace| {
        let it = &place.bounds;
        [it.x(), it.y(), it.width(), it.height()]
    };
    let near = |(a, b): (f32, f32)| (a - b).abs() <= 1.;
    one.mode == other.mode
        && one.screen_id == other.screen_id
        && one.screen_bounds == other.screen_bounds
        && sides(one).into_iter().zip(sides(other)).all(near)
}

/// Returns the size that makes the same window again.
///
/// On macOS, GPUI measures a window with its title bar and opens one without. The window
/// would grow by its title bar at each start.
fn outside_to_inside(
    bounds: Bounds<gpui_kit::Pixels>,
    window: &Window,
) -> Bounds<gpui_kit::Pixels> {
    if SYSTEM == OperatingSystem::Mac {
        Bounds::new(bounds.origin, window.viewport_size())
    } else {
        bounds
    }
}
