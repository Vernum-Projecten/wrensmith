// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The menu of a component: changes how a rotation shows, takes the component off its thing or says why it has to stay,
//! and opens its documentation.

use gpui_kit::component::menu::{PopupMenu, PopupMenuItem, ShowContextMenu};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    App, BorrowAppContext, Context, FocusHandle, InteractiveElement, ParentElement, SharedString,
    Styled, Subscription, WeakEntity, Window, actions, div, rems,
};
use wrensmith_link::message::{SceneEdit, ThingNumber};
use wrensmith_ui_open::open_page_of;

use super::content::{Field, Part, Stays};
use super::documentation::{DOCS, page_of};
use super::editing::{Key, all_by_person};
use super::view::foreign;
use super::{Inspector, Shows};
use crate::engine::Apart;
use crate::language::Text;
use crate::menus::{MenuName, Menus, Name, Place};

actions!(
    inspector,
    [
        /// Takes the component with the focus off its thing.
        RemoveComponent,
    ]
);

/// The widest menu in root sizes, so a long reason takes two rows and not half of the window.
const WIDEST: f32 = 16.;

pub(crate) fn add_items(menus: &mut Menus) {
    menus.command(
        Place(MenuName::Edit, 25, 90),
        Text::new("inspector.remove.command"),
        RemoveComponent,
    );
}

/// What gets the focus in a component.
#[derive(Debug)]
pub(super) struct Handles {
    /// All of it. The next one with the Tab key is its title.
    pub(super) part: FocusHandle,
    /// The place in the title where its menu opens.
    pub(super) menu: FocusHandle,
    _hears: [Subscription; 3],
}

/// Names the command after the component with the focus.
fn name_it(name: &Name, cx: &mut App) {
    if cx.has_global::<Menus>() {
        cx.update_global(|menus: &mut Menus, _| menus.name(&RemoveComponent, name));
    }
}

impl Inspector {
    /// Gives each component what can have the focus.
    pub(super) fn prepare_titles(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Shows::Thing(shown) = &self.shows else {
            return;
        };
        let all = shown.content.parts.iter();
        let kinds: Vec<String> = all.map(|part| part.kind.clone()).collect();
        self.titles.retain(|kind, _| kinds.contains(kind));
        for kind in kinds {
            if self.titles.contains_key(&kind) {
                continue;
            }
            let (part, menu) = (cx.focus_handle(), cx.focus_handle());
            // Only then is the title behind it on the screen, without a list of commands over it.
            let passes_on = cx.on_focus(&part, window, |this, window, cx| {
                if std::mem::take(&mut this.goes_to_title) {
                    window.focus_next(cx);
                }
            });
            let of_part = kind.clone();
            let comes = cx.on_focus_in(&part, window, move |this, _, cx| {
                let title = this.part_of(&of_part).map(|part| foreign(&part.title));
                if let Some(title) = title {
                    let words = Text::new("inspector.remove.command_named");
                    name_it(&Name::Named(words, title), cx);
                }
            });
            let goes = cx.on_focus_out(&part, window, |_, _, _, cx| {
                name_it(&Text::new("inspector.remove.command").into(), cx);
            });
            let handles = Handles {
                part,
                menu,
                _hears: [passes_on, comes, goes],
            };
            self.titles.insert(kind, handles);
        }
    }

    fn part_of(&self, kind: &str) -> Option<&Part> {
        let Shows::Thing(shown) = &self.shows else {
            return None;
        };
        shown.content.parts.iter().find(|part| part.kind == kind)
    }

    /// Says why a component has to stay.
    fn why_it_stays(&self, part: &Part, cx: &App) -> Option<SharedString> {
        let Shows::Thing(shown) = &self.shows else {
            return None;
        };
        let engine = self.project.read(cx).engine().read(cx);
        if engine.has_one_apart(&shown.scene, &[shown.thing], Apart::Locked) {
            return Some(if shown.content.name.is_empty() {
                Text::new("inspector.remove.locked").into()
            } else {
                let name = foreign(&shown.content.name);
                Text::new("inspector.remove.locked_named").with(&[("name", &name)])
            });
        }
        Some(match part.stays.as_ref()? {
            Stays::NeededBy(title) => {
                Text::new("inspector.remove.needed").with(&[("part", &foreign(title))])
            }
            Stays::FromScene(Some(file)) => {
                Text::new("inspector.remove.from_scene").with(&[("scene", &foreign(file))])
            }
            Stays::FromScene(None) => Text::new("inspector.remove.from_other_scene").into(),
            Stays::NotInFile => Text::new("inspector.remove.not_in_file").into(),
            Stays::NotKnown if shown.has_engine => Text::new("inspector.note.coming").into(),
            Stays::NotKnown => Text::new("inspector.no_engine").into(),
        })
    }

    /// Lets a component hear the command and the keys for its menu.
    pub(super) fn hears_remove<E: InteractiveElement>(
        &self,
        element: E,
        kind: &str,
        cx: &Context<Self>,
    ) -> E {
        let (of_command, of_keys) = (kind.to_owned(), kind.to_owned());
        let element = match self.titles.get(kind) {
            Some(handles) => element.track_focus(&handles.part),
            None => element,
        };
        element
            .on_action(cx.listener(move |this, _: &RemoveComponent, window, cx| {
                this.remove(&of_command, window, cx);
            }))
            // The title has the focus and not the words in it, which have the menu.
            .on_action(cx.listener(move |this, _: &ShowContextMenu, window, cx| {
                this.open_menu_of(&of_keys, window, cx);
            }))
    }

    /// Returns what fills the menu of a title when it opens.
    pub(super) fn menu_on(
        kind: &str,
        cx: &Context<Self>,
    ) -> impl Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu + 'static {
        let (this, kind) = (cx.weak_entity(), kind.to_owned());
        move |menu, window, cx| match this.upgrade() {
            Some(inspector) => inspector.read(cx).menu_of(&kind, menu, window, cx, &this),
            None => menu,
        }
    }

    fn menu_of(
        &self,
        kind: &str,
        menu: PopupMenu,
        window: &Window,
        cx: &Context<PopupMenu>,
        this: &WeakEntity<Self>,
    ) -> PopupMenu {
        let (Some(part), Shows::Thing(shown)) = (self.part_of(kind), &self.shows) else {
            return menu;
        };
        let why = self.why_it_stays(part, cx);
        let (this, kind) = (this.clone(), kind.to_owned());
        let mut rows = part.rows.iter().chain(&part.more);
        let turn = rows.find(|row| matches!(row.field, Field::Turn(_)));
        let as_four = turn.map(|row| {
            let (this, part) = (this.clone(), row.part.clone());
            PopupMenuItem::new(Text::new("inspector.show_four"))
                .checked(self.is_four(&Key::of(row, 0)))
                .on_click(move |_, window, cx| {
                    let (this, part) = (this.clone(), part.clone());
                    // The menu gives the focus back first.
                    window.defer(cx, move |window, cx| {
                        // Fails when the panel is gone.
                        drop(this.update(cx, |this, cx| this.change_unit(&part, window, cx)));
                    });
                })
        });
        let remove = PopupMenuItem::new(Text::new("inspector.remove.remove"))
            .disabled(why.is_some())
            .on_click(move |_, window, cx| {
                let (this, kind) = (this.clone(), kind.clone());
                // The menu gives the focus back first.
                window.defer(cx, move |window, cx| {
                    // Fails when the panel is gone.
                    drop(this.update(cx, |this, cx| this.remove(&kind, window, cx)));
                });
            });
        // Every change here is for the last one of several.
        let only_one = (shown.selected > 1).then(|| {
            if shown.content.name.is_empty() {
                return Text::new("inspector.remove.only_last").into();
            }
            let name = foreign(&shown.content.name);
            Text::new("inspector.remove.only_one").with(&[("name", &name)])
        });
        let menu = menu
            .max_w(rems(WIDEST).to_pixels(window.rem_size()))
            .when_some(as_four, |menu, item| menu.item(item).separator())
            .item(remove);
        let menu = match why.or(only_one) {
            Some(words) => menu.item(
                PopupMenuItem::element({
                    let words = words.clone();
                    move |_, _| div().min_w_0().flex_1().child(words.clone())
                })
                .accessibility_label(words)
                .disabled(true),
            ),
            None => menu,
        };
        let project = self.project.read(cx);
        match page_of(&part.kind, project.bevy_version()) {
            Some(page) => {
                let words = Text::new("inspector.documentation");
                let open = PopupMenuItem::new(words)
                    .on_click(move |_, _, cx| open_page_of(DOCS, &page, cx));
                menu.separator().item(open)
            }
            None => menu,
        }
    }

    /// Opens the menu of a title from the keyboard, as a right-click on it does.
    pub(super) fn open_menu_of(&self, kind: &str, window: &mut Window, cx: &mut App) {
        if let Some(handles) = self.titles.get(kind) {
            handles.menu.dispatch_action(&ShowContextMenu, window, cx);
        }
    }

    /// Takes a component off the thing as one step to undo, and goes to the next title. When it has to stay, its menu
    /// says why.
    pub(super) fn remove(&mut self, kind: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(part) = self.part_of(kind) else {
            return;
        };
        if self.why_it_stays(part, cx).is_some() {
            self.open_menu_of(kind, window, cx);
            return;
        }
        let keys = part.keys.clone();
        let Shows::Thing(shown) = &self.shows else {
            return;
        };
        let (scene, thing): (_, ThingNumber) = (shown.scene.clone(), shown.thing);
        self.go_past(kind, window, cx);
        let edits = keys.into_iter().map(|part| SceneEdit::RemovePart {
            things: vec![thing],
            part,
        });
        let question = all_by_person(scene, edits.collect(), None);
        let scenes = self.project.read(cx).engine().read(cx).scenes().clone();
        scenes.update(cx, |scenes, cx| scenes.change(question, cx));
        cx.notify();
    }

    /// Gives the focus to the title behind this one, or to the one before it when it is the last. What the file does not
    /// have can go along with this one.
    fn go_past(&mut self, kind: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Shows::Thing(shown) = &self.shows else {
            return;
        };
        let parts = &shown.content.parts;
        let at = parts.iter().position(|part| part.kind == kind);
        let beside = at.and_then(|at| {
            let (before, behind) = parts.split_at_checked(at)?;
            let stays = |part: &&Part| !part.keys.is_empty();
            let next = behind.iter().skip(1).find(stays);
            next.or_else(|| before.iter().rfind(stays))
        });
        match beside.and_then(|part| self.titles.get(&part.kind)) {
            Some(handles) => {
                self.goes_to_title = true;
                handles.part.focus(window, cx);
            }
            None => self.focus.focus(window, cx),
        }
    }
}
