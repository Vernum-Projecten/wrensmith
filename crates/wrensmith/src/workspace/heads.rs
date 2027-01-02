// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What stands over a panel: tabs, or a title with a minus at the bottom and the right.
//!
//! NOTE: gpui-component 1.2.0, `TabGroupSkin::render_toolbar`: the tabs of GPUI Kit always get a button with three dots
//! when a tab can close, and no setting takes it away. So these are its `TabBar` and `Tab` with our own buttons.

use gpui_kit::base::{LayoutDirection, LogicalStyledExt, TestSupportExt};
use gpui_kit::component::button::Button;
use gpui_kit::component::dock::{DragPanel, PanelHandle, PanelId, TabGroupContext};
use gpui_kit::component::tab::{Tab, TabBar, TabVariant};
use gpui_kit::component::{ActiveTheme, IconName, Selectable, h_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    AnyElement, App, AppContext, ClickEvent, Context, Entity, FontWeight, InteractiveElement,
    IntoElement, MouseButton, MouseDownEvent, ParentElement, Pixels, Rems, Render, Role,
    ScrollHandle, SharedString, StatefulInteractiveElement, Styled, Window, div, rems,
};

use super::Slots;
use super::slot::Slot;
use crate::pieces::{Flat, WithIcon, beside_words};
use crate::theme::{self, TextSizes};

/// The room before the first tab when a line says which one is open.
const EDGE: Rems = Rems(0.5);

/// Draws what stands over the panel in front.
pub(super) fn head(
    group: &TabGroupContext,
    slot: &Entity<Slot>,
    slots: &Slots,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let inside = if slot.read(cx).has_title() {
        title(group, slot, window, cx)
    } else {
        let tabs = tabs(group, slots, window, cx);
        if theme::tab_variant(cx) == TabVariant::Underline {
            away_from_the_edge(tabs, cx)
        } else {
            tabs
        }
    };
    let (menu, place) = (slot.clone(), slot.downgrade());
    // The keys open the menu below the start of it.
    let inside = div()
        .flex()
        .flex_col()
        .on_children_prepainted(move |bounds, _, cx| {
            if let Some(bounds) = bounds.first() {
                // Fails when the panel is gone.
                drop(place.update(cx, |slot, _| slot.set_menu_at(bounds.bottom_left())));
            }
        })
        .child(inside);
    let slot = slot.read(cx);
    // The focus can be on a tab, and then a command means the panel in front.
    slot.handle(div().id("tabs"))
        .track_focus(slot.tabs())
        .relative()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .on_mouse_down(MouseButton::Right, move |event, window, cx| {
            Slot::open_menu(&menu, event.position, window, cx);
        })
        .child(inside)
        .into_any_element()
}

/// Gives tabs with a line the room at the start that the others have inside of them.
fn away_from_the_edge(tabs: AnyElement, cx: &App) -> AnyElement {
    let line = div()
        .absolute()
        .bottom_0()
        .inset_s(Pixels::ZERO, cx)
        .w(EDGE)
        .border_b_1()
        .border_color(cx.theme().border);
    div()
        .relative()
        .w_full()
        .ps(EDGE, cx)
        .child(tabs)
        .child(line)
        .into_any_element()
}

/// What a row of tabs remembers.
#[derive(Default)]
struct Row {
    scroll: ScrollHandle,
    front: Option<PanelId>,
    /// The room that the tabs had.
    width: Pixels,
}

fn tabs(group: &TabGroupContext, slots: &Slots, window: &mut Window, cx: &mut App) -> AnyElement {
    let front = group.active_panel().map(|panel| panel.panel_id(cx));
    let panels = group.panels().iter().enumerate();
    let shown: Vec<_> = panels
        .filter(|(_, panel)| panel.visible(cx))
        .map(|(index, panel)| (index, panel.panel_id(cx)))
        .collect();
    let row = window.use_keyed_state("row", cx, |_, _| Row::default());
    let scroll = row.read(cx).scroll.clone();
    let width = scroll.bounds().size.width;
    // While a person drags a tab, the place to drop makes the row narrower for a moment. It has its old width again
    // after that, so nothing scrolls then either.
    let has_other_width = row.read(cx).width != width && !cx.has_active_drag();
    if row.read(cx).front != front || has_other_width {
        // Without a notice, because this drawing shows it already.
        row.update(cx, |row, _| {
            row.front = front;
            row.width = width;
        });
        if let Some(at) = shown.iter().position(|(_, id)| Some(*id) == front) {
            // In a language from right to left the tabs stand in the other order behind the empty place.
            let is_rtl = LayoutDirection::global(cx).is_rtl();
            scroll.scroll_to_item(if is_rtl { shown.len() - at } else { at });
        }
    }
    // The answer is that of the last drawing. The next one asks again, because the window can have another size now.
    let has_hidden = scroll.max_offset().x > Pixels::ZERO;
    let (after, view) = (scroll.clone(), window.current_view());
    window.on_next_frame(move |_, cx| {
        let is_same = after.bounds().size.width == width;
        if (after.max_offset().x > Pixels::ZERO) != has_hidden || !is_same {
            cx.notify(view);
        }
    });
    let all: Vec<_> = shown
        .iter()
        .filter_map(|(index, id)| {
            let slot = slots.find(*id)?;
            Some(tab(group, *index, &slot, Some(*id) == front, cx))
        })
        .collect();
    let shown = group.active_panel().and_then(PanelHandle::of);
    let buttons = shown.and_then(|panel| panel.title_suffix(window, cx));
    TabBar::new("tab-bar")
        .with_variant(theme::tab_variant(cx))
        .track_scroll(&scroll)
        .menu(has_hidden)
        .children(all)
        .last_empty_space(
            div()
                .id("after-the-tabs")
                .self_stretch()
                .flex_grow_1()
                .min_w_2()
                .when(group.is_droppable(), |it| takes(it, group)),
        )
        .suffix(
            h_flex()
                .id("tab-buttons")
                .test_support()
                .self_stretch()
                .px_2()
                .border_b_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().tab_bar)
                .children(buttons),
        )
        .into_any_element()
}

fn tab(
    group: &TabGroupContext,
    index: usize,
    slot: &Entity<Slot>,
    is_front: bool,
    cx: &App,
) -> Tab {
    let name = slot.read(cx).title_in_tabs().unwrap_or_default();
    let drag = group.drag_panel(index, cx).filter(|_| !group.is_zoomed());
    let close = move |slot: &Entity<Slot>, window: &mut Window, cx: &mut App| {
        cx.stop_propagation();
        Slot::close(slot, window, cx);
    };
    let (select, of_menu, onto) = (group.clone(), group.clone(), group.clone());
    let menu = slot.clone();
    let part = |id| div().id(id).test_support().flex_shrink_0();
    let icon = slot.read(cx).icon(cx);
    let icon = icon.map(|icon| part("tab-icon").child(beside_words(icon)));
    let words = h_flex()
        .flex_row_dir(cx)
        .gap(theme::scaled(6., cx))
        .children(icon)
        .child(part("tab-name").child(name.clone()));
    Tab::new()
        .aria_label(name.clone())
        .child(words)
        // `Tab` sets its own height after ours, but not these.
        .min_h(theme::tab_bar_height(cx))
        .max_h(theme::tab_bar_height(cx))
        .selected(is_front)
        .on_click(move |_, window, cx| select.select_tab(index, window, cx))
        .on_mouse_down(
            MouseButton::Right,
            move |event: &MouseDownEvent, window, cx| {
                cx.stop_propagation();
                of_menu.select_tab(index, window, cx);
                Slot::open_menu(&menu, event.position, window, cx);
            },
        )
        .when_some(slot.read(cx).words_to_close(), |it, words| {
            let (by_button, by_middle) = (slot.clone(), slot.clone());
            it.on_aux_click(move |event: &ClickEvent, window, cx| {
                if event.is_middle_click() {
                    close(&by_middle, window, cx);
                }
            })
            .suffix(
                Button::new(("close-tab", index))
                    .only_icon_in_row(IconName::Close)
                    // The tab has less room than a row.
                    .size(rems(1.25))
                    .accessibility_label(words)
                    .flat(cx)
                    .me(rems(0.5), cx)
                    .tab_stop(false)
                    .on_click(move |_, window, cx| close(&by_button, window, cx)),
            )
        })
        .when_some(drag, |it, drag| {
            it.on_drag(drag, move |drag: &DragPanel, offset, _, cx| {
                cx.stop_propagation();
                drag.set_drag_offset(offset);
                cx.new(|_| Dragged(name.clone()))
            })
        })
        .when(group.is_droppable(), |it| {
            it.drag_over::<DragPanel>(|it, _, _, cx| it.bg(cx.theme().drop_target))
                .on_drop(move |drag: &DragPanel, window, cx| {
                    onto.drop_panel(drag.clone(), Some(index), true, window, cx);
                })
        })
}

/// Lets a person drop a panel here, which puts it last.
fn takes<E: InteractiveElement>(element: E, group: &TabGroupContext) -> E {
    let onto = group.clone();
    element
        .drag_over::<DragPanel>(|it, _, _, cx| it.bg(cx.theme().drop_target))
        .on_drop(move |drag: &DragPanel, window, cx| {
            let is_own = drag.source() == onto.node();
            let last = onto.panels().len().checked_sub(1).filter(|_| is_own);
            onto.drop_panel(drag.clone(), last, true, window, cx);
        })
}

/// Draws the name of the panel in front, with a minus that hides it. The bars at the sides have an icon for each
/// panel, so a row of tabs would say it twice.
fn title(
    group: &TabGroupContext,
    slot: &Entity<Slot>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let name = slot.read(cx).title_in_tabs().unwrap_or_default();
    let shown = group.active_panel().and_then(PanelHandle::of);
    let buttons = shown.and_then(|panel| panel.title_suffix(window, cx));
    let front = group.active_panel().map(|panel| panel.panel_id(cx));
    let mut panels = group.panels().iter();
    let index = panels.position(|panel| Some(panel.panel_id(cx)) == front);
    let drag = index.and_then(|index| group.drag_panel(index, cx));
    let drag = drag.filter(|_| !group.is_zoomed());
    let words = div()
        .id("panel-title")
        .test_support()
        .role(Role::Heading)
        .aria_label(name.clone())
        .flex()
        .items_center()
        .flex_1()
        .min_w_0()
        .h_full()
        .ps(rems(0.75), cx)
        .font_weight(FontWeight::SEMIBOLD)
        .child(div().truncate().child(name.clone()))
        .on_mouse_down(MouseButton::Left, {
            let slot = slot.clone();
            move |_, window, cx| Slot::go_to(&slot, window, cx)
        })
        .when_some(drag, |it, drag| {
            it.on_drag(drag, move |drag: &DragPanel, offset, _, cx| {
                cx.stop_propagation();
                drag.set_drag_offset(offset);
                cx.new(|_| Dragged(name.clone()))
            })
        });
    h_flex()
        .id("panel-head")
        .flex_row_dir(cx)
        .w_full()
        .h(theme::tab_bar_height(cx))
        .flex_shrink_0()
        .text_normal()
        .bg(cx.theme().tab_bar)
        .border_b_1()
        .border_color(cx.theme().border)
        .child(words)
        .child(h_flex().flex_shrink_0().px_2().children(buttons))
        .when(group.is_droppable(), |it| takes(it, group))
        .into_any_element()
}

/// What the pointer carries. GPUI Kit has such a view and does not let others make it.
struct Dragged(SharedString);

impl Render for Dragged {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("carried")
            .test_support()
            .py_1()
            .px_3()
            .font_family(cx.theme().font_family.clone())
            .text_normal()
            .border_1()
            .border_color(cx.theme().border)
            .rounded(cx.theme().radius)
            .bg(cx.theme().tab_active)
            .text_color(cx.theme().tab_active_foreground)
            .child(self.0.clone())
    }
}
