// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The row of menus inside a main window. macOS has them at the top of the screen.

use std::cell::Cell;
use std::mem;
use std::rc::Rc;

use gpui_kit::base::LogicalStyledExt;
use gpui_kit::component::h_flex;
use gpui_kit::component::menu::AppMenuBar;
use gpui_kit::{
    App, Div, Entity, FocusHandle, InteractiveElement, IntoElement, ParentElement, SharedString,
    Styled, Window, canvas, div, rems,
};

use crate::app::logo::Logo;

/// Returns the titles of the menus as the app has them now.
fn titles(cx: &App) -> Vec<SharedString> {
    let menus = cx.get_menus().unwrap_or_default();
    menus.into_iter().map(|menu| menu.name).collect()
}

pub(super) struct MenuRow {
    logo: Logo,
    menus: Entity<AppMenuBar>,
    /// The titles in the row, which can be older than the menus of the app.
    titles: Vec<SharedString>,
    /// Is around the titles.
    focus: FocusHandle,
    /// The menus of the app changed since the row took them.
    is_old: bool,
    /// The title that gets the focus as soon as the new ones are drawn.
    goes_to: Rc<Cell<Option<usize>>>,
}

impl std::fmt::Debug for MenuRow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MenuRow").finish_non_exhaustive()
    }
}

impl MenuRow {
    pub(super) fn new(cx: &mut App) -> Self {
        Self {
            logo: Logo::small(),
            menus: AppMenuBar::new(cx),
            titles: titles(cx),
            focus: cx.focus_handle(),
            is_old: false,
            goes_to: Rc::default(),
        }
    }

    /// Returns the part that says when a menu opens or closes.
    pub(super) const fn menus(&self) -> &Entity<AppMenuBar> {
        &self.menus
    }

    pub(super) const fn is_old(&mut self) {
        self.is_old = true;
    }

    /// Gives the row the menus as they are now, and keeps the focus on the same title.
    ///
    /// While a menu is open it does nothing. Call it again when the menu closes.
    ///
    /// NOTE: gpui-component 1.2.0, `AppMenuBar::reload`: it makes every title again, and the focus is lost with them.
    pub(super) fn renew(&mut self, window: &mut Window, cx: &mut App) {
        if !self.is_old {
            return;
        }
        let mut title = None;
        if self.focus.contains_focused(window, cx) {
            title = if self.focus.is_focused(window) {
                // The menus changed again before the new titles were drawn.
                self.goes_to.get()
            } else {
                self.title_with_focus(window, cx)
            };
            if title.is_none() {
                return;
            }
        }
        self.is_old = false;
        self.menus.update(cx, AppMenuBar::reload);
        let old = mem::replace(&mut self.titles, titles(cx));
        let Some(title) = title else {
            return;
        };
        let name = old.get(title);
        let place = self.titles.iter().position(|it| Some(it) == name);
        // The new titles can have the focus once they are drawn.
        self.focus.focus(window, cx);
        // A title that is gone leaves the focus to the first one.
        self.goes_to.set(Some(place.unwrap_or(0)));
    }

    /// Returns the place of the title that has the focus, counted with the Tab key from the start of the row.
    fn title_with_focus(&self, window: &mut Window, cx: &mut App) -> Option<usize> {
        let had_it = window.focused(cx)?;
        self.focus.focus(window, cx);
        let place = (0..self.titles.len()).find(|_| {
            window.focus_next(cx);
            had_it.is_focused(window)
        });
        had_it.focus(window, cx);
        place
    }

    /// Puts the focus on the title it was on. It acts after the frame and before the next key.
    fn puts_focus_back(&self) -> impl IntoElement + use<> {
        let (goes_to, row) = (Rc::clone(&self.goes_to), self.focus.clone());
        let after = move |window: &mut Window, cx: &mut App| {
            let Some(title) = goes_to.take() else {
                return;
            };
            let row = row.clone();
            window.defer(cx, move |window, cx| {
                if row.is_focused(window) {
                    for _ in 0..=title {
                        window.focus_next(cx);
                    }
                }
            });
        };
        canvas(|_, _, _| {}, move |_, (), window, cx| after(window, cx))
            .absolute()
            .size_0()
    }

    pub(super) fn draw(&self, cx: &App) -> Div {
        h_flex()
            .flex_row_dir(cx)
            .h_full()
            // Menus that do not fit scroll, and never lie under the window buttons.
            .min_w_0()
            .gap_2()
            .child(self.logo.show(rems(1.25)).flex_shrink_0())
            .child(
                div()
                    .track_focus(&self.focus)
                    .h_full()
                    .min_w_0()
                    .child(self.menus.clone())
                    .child(self.puts_focus_back()),
            )
    }
}
