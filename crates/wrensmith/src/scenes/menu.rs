// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The menu of a right click in the view. It is the one of the tree.
//!
//! The right button also flies the camera, so the menu comes when it goes up where it went down.

use gpui_kit::component::input::Paste;
use gpui_kit::component::native_menu::NativeMenu;
use gpui_kit::{Action, Context, Pixels, Point, Window};
use wrensmith_link::message;

use super::add::{Add, AddHere};
use super::things;
use super::view::SceneView;
use crate::engine::Aim;
use crate::language::Text;

/// Something in the menu of a right click.
pub(crate) enum Choice {
    Does(Text, Box<dyn Action>),
    /// A menu inside the menu, in groups.
    Inside(Text, Vec<Vec<Inner>>),
}

/// An item of a menu inside the menu.
pub(crate) struct Inner {
    pub(crate) name: Text,
    pub(crate) action: Box<dyn Action>,
    /// Whether it can do nothing now.
    pub(crate) is_off: bool,
}

fn native(groups: Vec<Vec<Choice>>) -> NativeMenu {
    groups.into_iter().fold(NativeMenu::new(), |menu, group| {
        let choices = group.into_iter();
        choices.fold(apart(menu), |menu, choice| match choice {
            Choice::Does(name, action) => menu.menu(name, action),
            Choice::Inside(name, groups) => {
                let inside = groups.into_iter().fold(NativeMenu::new(), |menu, group| {
                    let items = group.into_iter();
                    items.fold(apart(menu), |menu, item| {
                        menu.menu_with_disabled(item.name, item.is_off, item.action)
                    })
                });
                menu.submenu(name, inside)
            }
        })
    })
}

/// Puts a line under what is in a menu already.
fn apart(menu: NativeMenu) -> NativeMenu {
    if menu.is_empty() {
        menu
    } else {
        menu.separator()
    }
}

impl SceneView {
    /// Selects what is under the pointer, unless it is selected already, and opens the menu.
    pub(super) fn open_menu(
        &mut self,
        under: message::Point,
        at: Point<Pixels>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let Some(answer) = self.engine.read(cx).select_for_menu(under) else {
            return;
        };
        // The view can move before the person chooses something.
        self.clicked = self.engine.read(cx).place_at(under, cx);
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
                let groups = groups(selection.things.len(), aim, Box::new(AddHere));
                this.show_menu(groups, at, window, cx);
            }));
        })
        .detach();
    }

    /// Opens the menu for what is selected, in the middle of the view.
    pub(super) fn open_menu_with_a_key(&self, window: &mut Window, cx: &mut Context<Self>) {
        let engine = self.engine.read(cx);
        let count = engine.selected(&self.scene).len();
        let aim = engine.aim(&self.scene);
        let groups = groups(count, aim, Box::new(Add));
        self.show_menu(groups, self.middle.get(), window, cx);
    }

    fn show_menu(
        &self,
        groups: Vec<Vec<Choice>>,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // What is chosen goes to the part with the focus.
        self.focus.focus(window, cx);
        native(groups).show(at, window, cx);
    }
}

/// Returns the groups, where this action adds something. So many are selected.
fn groups(count: usize, aim: Option<Aim>, add: Box<dyn Action>) -> Vec<Vec<Choice>> {
    let add = Choice::Does(Text::new("add.command"), add);
    if count > 0 {
        let mut groups = things::on_a_thing(count, aim);
        groups.push(vec![add]);
        groups
    } else {
        let paste = Choice::Does(Text::new("menu.edit.paste"), Box::new(Paste));
        vec![vec![paste, add]]
    }
}
