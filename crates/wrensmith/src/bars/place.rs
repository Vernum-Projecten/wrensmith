// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use gpui_kit::base::LogicalStyledExt;
use gpui_kit::component::button::Button;
use gpui_kit::component::menu::{DropdownMenu, PopupMenu, PopupMenuItem};
use gpui_kit::component::{Selectable, Side as Edge, Sizable, h_flex};
use gpui_kit::{
    Anchor, App, AppContext, Context, Empty, Entity, IntoElement, ParentElement, Render,
    SharedString, Styled, Subscription, Window, div,
};

use super::sides::{self, SideBar};
use crate::kinds::Kind;
use crate::language::Text;
use crate::panels::{Side, Toggle};
use crate::pieces::{Flat, WithTip, beside_words};
use crate::workspace::Workspace;

/// The button that stands in for the bars at the sides in a window that is too small for them. Its menu has what they
/// have, and the panels at the left, of which such a window has no room for both sides.
pub(super) struct PlaceButton {
    workspace: Entity<Workspace>,
    /// The bar with the places. It knows which of them has unsaved work.
    bar: Entity<SideBar>,
    _changes: [Subscription; 2],
}

impl PlaceButton {
    pub(super) fn new(
        workspace: Entity<Workspace>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let bar = cx.new(|cx| SideBar::new(workspace.clone(), Side::Left, window, cx));
        Self {
            _changes: [
                cx.observe(&workspace, |_, _, cx| cx.notify()),
                cx.observe(&bar, |_, _, cx| cx.notify()),
            ],
            workspace,
            bar,
        }
    }
}

impl Render for PlaceButton {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // The bars note where the person works each time they are drawn. Without them this does it, before the menu
        // takes the focus.
        self.workspace
            .update(cx, |workspace, cx| drop(workspace.works_in(window, cx)));
        let workspace = self.workspace.read(cx);
        if workspace.has_bars() {
            return Empty.into_any_element();
        }
        let focus = workspace.bar().clone();
        let is_unsaved = self.bar.read(cx).has_unsaved(cx);
        let name = SharedString::from(Text::new("places.scene"));
        let words = sides::words(&name, is_unsaved);
        let of_menu = (self.workspace.clone(), words.clone());
        let button = Button::new("place")
            .flat(cx)
            .small()
            .selected(true)
            .track_focus(&focus)
            .dropdown_caret(true)
            .accessibility_label(words.clone())
            .with_tip(words)
            .child(
                h_flex()
                    .flex_row_dir(cx)
                    .gap_2()
                    .child(
                        div()
                            .relative()
                            .child(beside_words(Kind::Scene))
                            .children(is_unsaved.then(|| sides::dot([-2., -5.], cx))),
                    )
                    .child(name),
            )
            .dropdown_menu(move |menu, window, cx| {
                let (workspace, place) = &of_menu;
                let menu = match window.focused(cx) {
                    Some(before) => menu.action_context(before),
                    None => menu,
                };
                fill(menu, workspace, place.clone(), cx)
            })
            .anchor(Anchor::TopLeft);
        div().flex_shrink_0().child(button).into_any_element()
    }
}

fn fill(
    menu: PopupMenu,
    workspace: &Entity<Workspace>,
    place: SharedString,
    cx: &App,
) -> PopupMenu {
    let go = workspace.clone();
    let place = PopupMenuItem::new(place)
        .icon(beside_words(Kind::Scene))
        .checked(true)
        .on_click(move |_, window, cx| {
            go.update(cx, |it, cx| it.work_in_place(window, cx));
        });
    let menu = menu.check_side(Edge::Right).item(place).separator();
    let all = [Side::Left, Side::Bottom, Side::Right].into_iter();
    let panels = all.flat_map(|side| workspace.read(cx).panels_at(side, cx));
    panels.fold(menu, |menu, (kind, is_open)| {
        let toggle = Toggle {
            panel: kind.name().into(),
        };
        let item = PopupMenuItem::new(kind.title())
            .icon(beside_words(kind.its_icon()))
            .checked(is_open);
        menu.item(item.action(Box::new(toggle)))
    })
}
