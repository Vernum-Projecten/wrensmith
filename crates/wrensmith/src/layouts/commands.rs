// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The commands for layouts, and the two questions that they ask.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::base::actions::{Cancel, Confirm};
use gpui_kit::component::button::{Button, ButtonVariant, ButtonVariants};
use gpui_kit::component::dialog::DialogFooter;
use gpui_kit::component::input::{Input, InputEvent, InputState, SelectAll};
use gpui_kit::component::label::Label;
use gpui_kit::component::live_region::LiveRegion;
use gpui_kit::component::{ActiveTheme, WindowExt, v_flex};
use gpui_kit::{
    Action, App, AppContext, ClickEvent, Context, Entity, FocusHandle, Focusable, IntoElement,
    ParentElement, Render, SharedString, Styled, Subscription, Window, actions,
};
use schemars::JsonSchema;
use serde::Deserialize;

use super::names;
use crate::language::Text;
use crate::menus::{MenuName, Menus, Name, Place};
use crate::pieces::OffBecause;
use crate::theme::{TextSizes, scaled};

/// The group of the View menu that holds the commands for layouts.
const LAYOUTS: u16 = 40;
/// The group behind it, for the layouts themselves.
pub(super) const NAMED: u16 = 41;

/// The most letters that a name can have, so that it stays readable in a menu.
const LONGEST: usize = 40;

actions!(
    layout,
    [
        /// Asks for a name and saves the layout under it.
        Save,
        /// Puts every panel where the app has it.
        Reset,
        /// Asks whether the layout in use can be deleted.
        Delete,
    ]
);

/// Puts the panels where a layout with a name has them.
#[expect(
    clippy::unsafe_derive_deserialize,
    reason = "GPUI derives an unsafe method, which does not depend on the values"
)]
#[derive(Action, Clone, Debug, Deserialize, Eq, JsonSchema, PartialEq)]
#[action(namespace = layout)]
pub(crate) struct Use {
    /// The name that a person gave.
    pub(crate) name: SharedString,
}

pub(crate) fn add_items(menus: &mut Menus) {
    let place = |order| Place(MenuName::View, LAYOUTS, order);
    menus.item(place(10), Text::new("menu.view.save_layout"), Save);
    menus.item(place(20), Text::new("menu.view.reset_layout"), Reset);
    menus.item(place(30), Text::new("menu.view.delete_layout"), Delete);
}

/// Adds the layouts with a name. The palette has them, and so has the button in the window.
pub(super) fn add_named(menus: &mut Menus, names: &[SharedString]) {
    for (order, name) in (0..).zip(names) {
        let text = Name::Named(Text::new("layout.use"), name.clone());
        let action = Use { name: name.clone() };
        menus.command(Place(MenuName::View, NAMED, order), text, action);
    }
}

/// Whether this is the name of the layout of the app, in any language that the app has. The
/// person can choose another language later.
fn is_ours(name: &str) -> bool {
    let name = name.to_lowercase();
    let mut ours = Text::new("layout.usual").in_every_language();
    ours.any(|ours| ours.to_lowercase() == name)
}

/// The field for a name, with what will happen below it.
struct NameField {
    input: Entity<InputState>,
    _changes: Subscription,
}

impl NameField {
    fn name(&self, cx: &App) -> SharedString {
        self.input.read(cx).value().trim().to_owned().into()
    }

    /// Returns why the name cannot be saved.
    fn problem(&self, cx: &App) -> Option<Text> {
        if self.name(cx).is_empty() {
            return Some(Text::new("layout.save.needs_a_name"));
        }
        let (hint, works) = self.hint(cx);
        (!works).then_some(hint)
    }

    /// Returns why the name does not work, or what it will do.
    fn hint(&self, cx: &App) -> (Text, bool) {
        let name = self.name(cx);
        if name.is_empty() {
            (Text::new("layout.save.what_it_is"), false)
        } else if name.chars().count() > LONGEST {
            (Text::new("layout.save.too_long"), false)
        } else if is_ours(&name) {
            (Text::new("layout.save.taken"), false)
        } else if names(cx).contains(&name) {
            (Text::new("layout.save.replaces"), true)
        } else {
            (Text::new("layout.save.what_it_is"), true)
        }
    }
}

impl Render for NameField {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (hint, _) = self.hint(cx);
        v_flex()
            .text_normal()
            .gap_2()
            .child(Label::new(Text::new("layout.save.name")))
            .child(
                Input::new(&self.input)
                    .bg_field(cx)
                    .aria_label(Text::new("layout.save.name")),
            )
            .child(
                LiveRegion::new("hint", hint)
                    .text_small()
                    .text_color(cx.theme().muted_foreground),
            )
    }
}

/// The buttons below the field. They know when the name works.
struct NameButtons {
    field: Entity<NameField>,
    _changes: Subscription,
}

impl Render for NameButtons {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let problem = self.field.read(cx).problem(cx);
        DialogFooter::new()
            .flex_wrap()
            .child(
                Button::new("cancel")
                    .label(Text::new("layout.cancel"))
                    .on_click(|_, window, cx| window.dispatch_action(Box::new(Cancel), cx)),
            )
            .child(
                Button::new("save")
                    .primary()
                    .label(Text::new("layout.save.save"))
                    .off_because(problem)
                    .on_click(|_, window, cx| {
                        window.dispatch_action(Box::new(Confirm { secondary: false }), cx);
                    }),
            )
    }
}

/// Asks for the name of a layout, and gives it to `save`.
pub(crate) fn ask_name(
    now: Option<&str>,
    window: &mut Window,
    cx: &mut App,
    save: impl Fn(SharedString, &mut Window, &mut App) + 'static,
) {
    let now = now.unwrap_or_default().to_owned();
    let input = cx.new(|cx| InputState::new(window, cx).default_value(now));
    let field = cx.new(|cx| NameField {
        input: input.clone(),
        _changes: cx.subscribe(&input, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        }),
    });
    let buttons = cx.new(|cx| NameButtons {
        field: field.clone(),
        _changes: cx.observe(&field, |_, _, cx| cx.notify()),
    });
    let save = Rc::new(save);
    let before = window.focused(cx);
    let is_new = Cell::new(true);
    window.open_dialog(cx, move |dialog, window, cx| {
        if is_new.replace(false) {
            input.focus_handle(cx).focus(window, cx);
            // The first letter then replaces the old name.
            window.on_next_frame(|window, cx| window.dispatch_action(Box::new(SelectAll), cx));
        }
        dialog
            .title(SharedString::from(Text::new("layout.save.title")))
            .width(scaled(400., cx))
            .child(field.clone())
            .footer(buttons.clone())
            .on_close(give_back(before.clone()))
            .on_ok({
                let (field, save) = (field.clone(), Rc::clone(&save));
                move |_, window, cx| {
                    let (_, works) = field.read(cx).hint(cx);
                    if works {
                        save(field.read(cx).name(cx), window, cx);
                    }
                    works
                }
            })
    });
}

/// Gives the focus back to what had it before a dialog.
///
/// GPUI Kit does that itself after the Enter key too, but only at the end of the movement of the
/// dialog. By then [`keep_focus`](crate::window) gave it to the window.
pub(crate) fn give_back(
    before: Option<FocusHandle>,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    move |_, window, cx| {
        if let Some(before) = &before {
            before.focus(window, cx);
        }
    }
}

/// Asks before a layout is deleted, because that cannot be undone.
pub(crate) fn ask_to_delete(
    name: &str,
    window: &mut Window,
    cx: &mut App,
    delete: impl Fn(&mut Window, &mut App) + 'static,
) {
    let name = name.to_owned();
    let delete = Rc::new(delete);
    let before = window.focused(cx);
    window.open_alert_dialog(cx, move |alert, _, cx| {
        let delete = Rc::clone(&delete);
        alert
            .title(Text::new("layout.delete.title").with(&[("name", &name)]))
            .description(SharedString::from(Text::new("layout.delete.text")))
            .on_close(give_back(before.clone()))
            .width(scaled(400., cx))
            .confirm()
            .ok_text(Text::new("layout.delete.delete"))
            .ok_variant(ButtonVariant::Danger)
            .cancel_text(Text::new("layout.cancel"))
            .on_ok(move |_, window, cx| {
                delete(window, cx);
                true
            })
    });
}
