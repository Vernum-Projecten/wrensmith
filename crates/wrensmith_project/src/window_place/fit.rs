// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::{Rect, Screen, WindowPlace};

/// The width of the title bar that is enough to take hold of a window.
const HANDLE: f32 = 120.0;

/// What a window needs to be of use.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindowLimits {
    /// The height of the title bar.
    pub title_bar_height: f32,
    /// The smallest width of the window.
    pub smallest_width: f32,
    /// The smallest height of the window, with its title bar.
    pub smallest_height: f32,
}

impl WindowPlace {
    /// Returns the place for the screens that are connected now.
    ///
    /// The place stays the same when its screen did not change and the title bar can be
    /// reached. Otherwise the window moves with its screen, or to the screen that shows most
    /// of it, or to the first of `screens`, so put the main screen first. It then fits in
    /// the usable part. A window that is too small grows. Returns nothing without a screen.
    #[must_use]
    pub fn fit(&self, screens: &[Screen], limits: WindowLimits) -> Option<Self> {
        let window = self
            .bounds
            .at_least(limits.smallest_width, limits.smallest_height);
        let own = self.own_screen(screens);
        let stayed = own.is_some_and(|screen| screen.bounds == self.screen_bounds);
        if stayed && title_bar_is_reachable(&window, screens, limits.title_bar_height) {
            return Some(Self {
                bounds: window,
                ..self.clone()
            });
        }
        let (screen, bounds) = match own {
            Some(screen) => {
                let moved = window.moved(&self.screen_bounds, &screen.bounds);
                (screen, moved)
            }
            None => (self.nearest_screen(screens)?, window),
        };
        Some(Self {
            bounds: bounds.into_rect(&screen.usable),
            mode: self.mode,
            screen_id: screen.id.clone(),
            screen_bounds: screen.bounds,
        })
    }

    /// Finds the screen of the window. Some systems give a screen a new id at each start, so
    /// one of the same size at the same position counts too.
    fn own_screen<'a>(&self, screens: &'a [Screen]) -> Option<&'a Screen> {
        let by_id = screens.iter().find(|screen| screen.id == self.screen_id);
        by_id.or_else(|| {
            screens
                .iter()
                .find(|screen| screen.bounds == self.screen_bounds)
        })
    }

    fn nearest_screen<'a>(&self, screens: &'a [Screen]) -> Option<&'a Screen> {
        let area = |screen: &Screen| {
            let (width, height) = self.bounds.shared(&screen.bounds);
            width * height
        };
        let mut best = screens.first()?;
        for screen in screens {
            if area(screen) > area(best) {
                best = screen;
            }
        }
        Some(best)
    }
}

/// Whether enough of the title bar is on one screen to drag the window with the mouse.
fn title_bar_is_reachable(window: &Rect, screens: &[Screen], height: f32) -> bool {
    let Some(title_bar) = Rect::new(window.x(), window.y(), window.width(), height) else {
        return false;
    };
    screens.iter().any(|screen| {
        let (width, shown) = title_bar.shared(&screen.usable);
        // Half a unit is lost when a system rounds a position.
        width + 0.5 >= HANDLE.min(window.width()) && shown + 0.5 >= height && width > 0.0
    })
}
