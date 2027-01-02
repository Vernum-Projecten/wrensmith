// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The menu of a right click in the view. It is the one of the tree.
//!
//! The right button also flies the camera, so the menu comes when it goes up where it went down.

use gpui_kit::component::native_menu::NativeMenu;
use gpui_kit::{Context, Pixels, Point, Window};
use wrensmith_link::message;

use super::things;
use super::view::SceneView;
use crate::engine::Aim;

impl SceneView {
    /// Selects what is under the pointer, unless it is selected already, and opens the menu.
    pub(super) fn open_menu(
        &self,
        under: message::Point,
        at: Point<Pixels>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let Some(answer) = self.engine.read(cx).select_for_menu(under) else {
            return;
        };
        cx.spawn_in(window, async move |this, cx| {
            let Ok(selection) = answer.await else {
                return;
            };
            // Fails when the tab closed in the meantime.
            drop(this.update_in(cx, |this, window, cx| {
                // The news about it can still be on its way.
                let aim = match selection.things.as_slice() {
                    [thing] => this.engine.read(cx).aim_of(&this.scene, *thing),
                    _ => None,
                };
                this.show_menu((!selection.things.is_empty(), aim), at, window, cx);
            }));
        })
        .detach();
    }

    /// Opens the menu for what is selected, in the middle of the view.
    pub(super) fn open_menu_with_a_key(&self, window: &mut Window, cx: &mut Context<Self>) {
        let engine = self.engine.read(cx);
        let has_things = !engine.selected(&self.scene).is_empty();
        let aim = engine.aim(&self.scene);
        self.show_menu((has_things, aim), self.middle.get(), window, cx);
    }

    fn show_menu(
        &self,
        (has_things, aim): (bool, Option<Aim>),
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // What is chosen goes to the part with the focus.
        self.focus.focus(window, cx);
        let groups = if has_things {
            things::on_a_thing(aim)
        } else {
            things::on_nothing()
        };
        let menu = groups.into_iter().fold(NativeMenu::new(), |menu, group| {
            let menu = if menu.is_empty() {
                menu
            } else {
                menu.separator()
            };
            let choices = group.into_iter();
            choices.fold(menu, |menu, (name, action)| menu.menu(name, action))
        });
        menu.show(at, window, cx);
    }
}
