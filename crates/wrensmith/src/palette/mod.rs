// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The command palette: every command of the app in one list that a person can search.
//!
//! It reads the same table as the menus, so a feature that adds its item is in both. A command
//! that has nothing to act on is in the list too, in grey, so that a person learns it exists.

mod reasons;
mod search;
#[cfg(test)]
mod tests;

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::base::{LogicalStyledExt, TestSupportExt};
use gpui_kit::component::command::{Command, CommandItem, CommandState};
use gpui_kit::component::kbd::Kbd;
use gpui_kit::component::label::Label;
use gpui_kit::component::live_region::LiveRegion;
use gpui_kit::component::{ActiveTheme, Icon, IndexPath, Sizable, WindowExt, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    Action, App, AppContext, Context, Entity, FocusHandle, Focusable, InteractiveElement,
    IntoElement, ParentElement, Pixels, Render, Role, SharedString, StatefulInteractiveElement,
    Styled, WeakEntity, Window, actions, div, rems,
};

use crate::language::Text;
use crate::menus::{self, Item, MenuName, Menus, Off, Place, WINDOW_CONTEXT};
use crate::panels::documents::DOCUMENT_CONTEXT;
use crate::theme::{TextSizes, scaled};
use search::Words;

actions!(
    palette,
    [
        /// Opens the list of all commands.
        OpenPalette,
    ]
);

pub(crate) fn add_items(menus: &mut Menus) {
    menus.item_with_keys(
        Place(MenuName::View, 10, 10),
        Text::new("menu.view.command_palette"),
        OpenPalette,
        "mod-shift-p",
    );
}

/// The space of a row of GPUI Kit above and below what we draw in it, in root sizes.
const ROW_ABOVE: f32 = 0.375;
/// The same at its sides.
const ROW_BESIDE: f32 = 0.5;
/// The room at the end of a row for the scroll bar. GPUI Kit 1.2.0 lays the bar over the rows, and has no setting
/// for it.
const BAR: f32 = 1.;

/// One command.
struct Entry {
    name: SharedString,
    place: SharedString,
    words: Words,
    action: Box<dyn Action>,
    keys: Option<Kbd>,
    now: Now,
}

/// What a command can do at this moment.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct Now {
    is_checked: bool,
    /// Something in the window can run it.
    is_available: bool,
    /// Why nothing can.
    why_not: Option<Text>,
}

impl Now {
    fn of(
        item: &Item,
        before: &FocusHandle,
        why_not: &WhyNot,
        window: &Window,
        cx: &App,
    ) -> Option<Self> {
        let action = item.action()?;
        let is_there = |action: &dyn Action| window.is_action_available_in(action, before, cx);
        let why_not = why_not(action, cx);
        let is_available =
            item.state().off != Some(Off::Grey) && why_not.is_none() && is_there(action);
        let why_not = why_not.or_else(|| {
            let is_off = !is_available;
            is_off.then(|| reasons::usual(item, &is_there)).flatten()
        });
        Some(Self {
            is_checked: item.state().checked,
            is_available,
            why_not,
        })
    }
}

/// Says why a command can do nothing now in the window, when there are words for it.
pub(crate) type WhyNot = dyn Fn(&dyn Action, &App) -> Option<Text>;

/// Collects the commands for the part of the window that has the focus.
fn entries(before: &FocusHandle, why_not: &WhyNot, window: &Window, cx: &App) -> Vec<Entry> {
    let menus = cx.global::<Menus>();
    let items = menus.items().iter().filter_map(|item| {
        let action = item.action()?;
        if action.partial_eq(&OpenPalette) {
            return None;
        }
        let (name, place) = (item.name(), item.menu());
        Some(Entry {
            words: Words::new(&name, &place),
            name,
            place,
            keys: [WINDOW_CONTEXT, DOCUMENT_CONTEXT]
                .iter()
                .find_map(|part| Kbd::binding_for_action(action, Some(part), window)),
            now: Now::of(item, before, why_not, window, cx)?,
            action: action.boxed_clone(),
        })
    });
    items.collect()
}

struct Palette {
    list: Entity<CommandState>,
    entries: Vec<Entry>,
    /// The entries that fit what was typed, in the order of the list.
    found: Vec<usize>,
    /// The place of the chosen row. The rows read it while they are drawn.
    selected: Rc<Cell<usize>>,
    /// Had the focus before, so the command acts on it.
    before: FocusHandle,
    /// Takes the place of `before` when that goes away, such as the button that stops a build.
    home: FocusHandle,
    why_not: Rc<WhyNot>,
}

impl Palette {
    /// Looks again at what each command can do. A build that ends while the palette is open changes that.
    ///
    /// The rows keep their places, so that Enter runs what the person was reading. Returns whether
    /// something changed.
    fn look_again(&mut self, window: &Window, cx: &App) -> bool {
        self.before = self.part(window);
        let mut is_new = false;
        let items = cx.global::<Menus>().items();
        for entry in &mut self.entries {
            let is_it = |item: &&Item| {
                let action = item.action();
                action.is_some_and(|action| action.partial_eq(entry.action.as_ref()))
            };
            let item = items.iter().find(is_it);
            let now = item.and_then(|it| Now::of(it, &self.before, &*self.why_not, window, cx));
            let now = now.unwrap_or_default();
            is_new |= entry.now != now;
            entry.now = now;
        }
        is_new
    }

    /// Returns the part of the window that a command acts on.
    fn part(&self, window: &Window) -> FocusHandle {
        let is_there = self.before.is_rendered(window);
        let part = if is_there { &self.before } else { &self.home };
        part.clone()
    }

    /// Returns the command of a row.
    fn row(&self, row: usize) -> Option<&Entry> {
        self.entries.get(*self.found.get(row)?)
    }

    fn search(&mut self, typed: &str, cx: &mut Context<Self>) {
        let found = search::find(self.entries.iter().map(|entry| &entry.words), typed);
        // What a person can run comes first.
        let (mut can, cannot): (Vec<_>, Vec<_>) = found.into_iter().partition(|index| {
            let entry = self.entries.get(*index);
            entry.is_some_and(|entry| entry.now.is_available)
        });
        can.extend(cannot);
        self.found = can;
        self.selected.set(0);
        cx.notify();
    }

    fn run(&self, index: IndexPath, window: &mut Window, cx: &mut App) {
        let entry = self.row(index.row);
        let Some(entry) = entry.filter(|entry| entry.now.is_available) else {
            return;
        };
        let (action, before) = (entry.action.boxed_clone(), self.part(window));
        // It gives the focus back, and after that the command can move it on.
        window.close_dialog(cx);
        window.defer(cx, move |window, cx| {
            before.dispatch_action(action.as_ref(), window, cx);
        });
    }

    /// Draws the entry at a place in the list.
    fn item(&self, index: usize, entry: usize) -> Option<CommandItem> {
        let entry = self.entries.get(entry)?;
        let (name, place) = (entry.name.clone(), entry.place.clone());
        let keys = entry.keys.clone();
        let Now {
            is_checked,
            is_available,
            why_not,
        } = entry.now;
        // The label is what a screen reader says. GPUI Kit does not tell it about the mark.
        let label = match (is_available, is_checked) {
            (false, _) if let Some(reason) = why_not => {
                let named = [
                    ("name", name.as_str()),
                    ("reason", &SharedString::from(reason)),
                ];
                Text::new("palette.not_now_because").with(&named)
            }
            (false, _) => Text::new("palette.not_now").with(&[("name", &name)]),
            (true, true) => Text::new("palette.is_on").with(&[("name", &name)]),
            (true, false) => name.clone(),
        };
        let selected = Rc::clone(&self.selected);
        // A row that GPUI Kit calls disabled is out of reach for the arrow keys.
        let item = CommandItem::new().label(label).child(move |_, cx| {
            h_flex()
                .flex_row_dir(cx)
                .relative()
                .w_full()
                .pe(rems(BAR), cx)
                .gap_2()
                .text_normal()
                .when(!is_available, |this| {
                    this.text_color(cx.theme().muted_foreground)
                })
                // GPUI Kit draws the chosen row in the grey of a menu, also below the scroll bar. This lies
                // over that row, up to its edges.
                .when(selected.get() == index, |this| {
                    this.child(
                        div()
                            .absolute()
                            .top(-rems(ROW_ABOVE))
                            .bottom(-rems(ROW_ABOVE))
                            .inset_s(-rems(ROW_BESIDE), cx)
                            .inset_e(-rems(ROW_BESIDE), cx)
                            .bg(cx.theme().popover)
                            .child(
                                div()
                                    .absolute()
                                    .top_0()
                                    .bottom_0()
                                    .inset_s(rems(0.), cx)
                                    .inset_e(rems(BAR), cx)
                                    .rounded(cx.theme().radius)
                                    .bg(cx.theme().list_active)
                                    .edge_of_choice(true, cx),
                            ),
                    )
                })
                .child(
                    div()
                        .flex()
                        .flex_row_dir(cx)
                        .flex_wrap()
                        .flex_1()
                        .min_w_0()
                        .gap_x_2()
                        .child(name.clone())
                        .child(
                            div()
                                .text_color(cx.theme().muted_foreground)
                                .child(place.clone()),
                        )
                        .children(why_not.map(|reason| {
                            let reason = SharedString::from(reason);
                            div().w_full().min_w_0().text_small().child(reason)
                        })),
                )
                .children(keys.clone().map(|keys| div().flex_shrink_0().child(keys)))
                .when(is_checked, |this| {
                    this.child(Icon::new(IconName::Check).xsmall().flex_shrink_0())
                })
        });
        Some(item)
    }
}

impl Render for Palette {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // The window answers for what it drew last, so what changed now is known at the next drawing.
        if self.look_again(window, cx) {
            window.request_animation_frame();
        }
        let found = self.found.iter().enumerate();
        let items: Vec<_> = found
            .filter_map(|(index, entry)| self.item(index, *entry))
            .collect();
        let can_run = self
            .row(self.selected.get())
            .is_some_and(|entry| entry.now.is_available);
        let selected = Rc::clone(&self.selected);
        let list = self.list.clone();
        let (typed, confirmed) = (cx.weak_entity(), cx.weak_entity());
        let command = Command::new(&self.list)
            .large()
            .bordered(false)
            .rounded(cx.theme().radius_lg)
            .filterable(false)
            .placeholder(Text::new("palette.placeholder"))
            .aria_label(Text::new("palette.placeholder"))
            .max_h(height(window, cx))
            .items(items)
            .on_query(move |query, _, cx| {
                update(&typed, cx, |this, cx| this.search(query, cx));
            })
            .on_select(move |index, _, _| selected.set(index.row))
            .on_confirm(move |index, window, cx| {
                update(&confirmed, cx, |this, cx| this.run(index, window, cx));
            })
            .empty(|_, _, cx| {
                v_flex()
                    .items_center()
                    .gap_1()
                    .p_6()
                    .text_normal()
                    .child(LiveRegion::new("nothing", Text::new("palette.nothing")))
                    .child(
                        Label::new(Text::new("palette.nothing_hint"))
                            .id("hint")
                            .text_center()
                            .text_color(cx.theme().muted_foreground),
                    )
            })
            .footer(move |state, _, cx| {
                let escape = if state.query(cx).is_empty() {
                    Text::new("palette.escape")
                } else {
                    Text::new("palette.escape_clears")
                };
                h_flex()
                    .flex_row_dir(cx)
                    .flex_wrap()
                    .gap_x_4()
                    .px_4()
                    .py_2()
                    .border_t_1()
                    .border_color(cx.theme().border)
                    .text_small()
                    .text_color(cx.theme().muted_foreground)
                    .children(can_run.then(|| {
                        let words = SharedString::from(Text::new("palette.enter"));
                        div().id("enter").test_support().child(words)
                    }))
                    .child(SharedString::from(escape))
            });
        // The dialog of GPUI Kit has a name only when it shows a title.
        div()
            .id("palette")
            .test_support()
            .role(Role::Search)
            .aria_label(Text::new("palette.placeholder"))
            // A click that runs nothing takes the focus away from the field.
            .capture_any_mouse_down(move |_, window, cx| {
                let list = list.clone();
                window.defer(cx, move |window, cx| {
                    list.focus_handle(cx).focus(window, cx);
                });
            })
            .child(command)
    }
}

fn update(
    palette: &WeakEntity<Palette>,
    cx: &mut App,
    change: impl FnOnce(&mut Palette, &mut Context<Palette>),
) {
    // Fails when the palette closed, and then nobody waits for the answer.
    drop(palette.update(cx, change));
}

/// Leaves room for the field above the list and the line below it.
pub(crate) fn height(window: &Window, cx: &App) -> Pixels {
    let free = window.viewport_size().height - top(window, cx) - scaled(110., cx);
    free.min(scaled(440., cx)).max(scaled(40., cx))
}

/// Returns the room above such a window.
pub(crate) fn top(window: &Window, cx: &App) -> Pixels {
    scaled(80., cx).min(window.viewport_size().height * 0.05)
}

/// Opens the palette over the window. `home` counts when nothing has the focus, and `why_not`
/// knows what the window shows.
pub(crate) fn open(
    home: &FocusHandle,
    why_not: impl Fn(&dyn Action, &App) -> Option<Text> + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    let (home, why_not) = (home.clone(), Rc::new(why_not));
    menus::close_open(window, cx, move |window, cx| {
        show(&home, why_not, window, cx);
    });
}

fn show(home: &FocusHandle, why_not: Rc<WhyNot>, window: &mut Window, cx: &mut App) {
    let before = window.focused(cx).unwrap_or_else(|| home.clone());
    let list = cx.new(|cx| CommandState::new(window, cx));
    let palette = cx.new(|cx| {
        let mut palette = Palette {
            list: list.clone(),
            entries: entries(&before, &*why_not, window, cx),
            found: Vec::new(),
            selected: Rc::default(),
            before: before.clone(),
            home: home.clone(),
            why_not,
        };
        palette.search("", cx);
        palette
    });
    let is_new = Cell::new(true);
    let give_back = {
        let palette = palette.clone();
        Rc::new(move |window: &mut Window, cx: &mut App| {
            let before = palette.read(cx).part(window);
            before.focus(window, cx);
        })
    };
    window.open_dialog(cx, move |dialog, window, cx| {
        if is_new.replace(false) {
            list.focus_handle(cx).focus(window, cx);
        }
        let palette = palette.clone();
        dialog
            .close_button(false)
            .on_close({
                let give_back = Rc::clone(&give_back);
                move |_, window, cx| give_back(window, cx)
            })
            .p_0()
            .width(scaled(720., cx))
            .margin_top(top(window, cx))
            .content(move |content, _, _| content.child(palette.clone()))
    });
}
