// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use gpui_kit::assets::IconName;
use gpui_kit::base::{LogicalStyledExt, TestSupportExt};
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::sidebar::{Sidebar, SidebarMenu, SidebarMenuItem};
use gpui_kit::component::{ActiveTheme, Selectable, WindowExt, h_flex, v_flex};
use gpui_kit::{
    Action, App, AppContext, Context, Entity, FocusHandle, Focusable, InteractiveElement,
    IntoElement, Overflow, ParentElement, Render, Role, SharedString, StatefulInteractiveElement,
    Styled, Subscription, Window, div, rems,
};

use super::list::ProjectList;
use super::new_project::NewProjectPage;
use super::{Page, ShowProjects, opened};
use crate::computer::{self, ShowComputer};
use crate::language::Text;
use crate::panels::Content;
use crate::pieces::WithTip;

/// Below this width the bar at the side has only its icons.
const NARROW: f32 = 60.;

/// The start screen inside its window.
pub(crate) struct Home {
    page: Page,
    shown: Shown,
    focus: FocusHandle,
    /// A question stands over the page, and has the keyboard until it is answered.
    waits_for_keyboard: bool,
    _looks_again: Subscription,
}

/// The page that is there now. A page that was left starts new the next time.
enum Shown {
    Projects(Entity<ProjectList>),
    New(Entity<NewProjectPage>),
    Computer(Entity<computer::Page>),
}

impl Shown {
    fn make(page: Page, window: &mut Window, cx: &mut Context<Home>) -> Self {
        match page {
            Page::Projects => Self::Projects(cx.new(|cx| ProjectList::new(window, cx))),
            Page::New => Self::New(cx.new(|cx| NewProjectPage::new(window, cx))),
            Page::Computer => Self::Computer(computer::Page::build(cx)),
        }
    }
}

impl Home {
    pub(crate) fn build(window: &mut Window, cx: &mut App) -> Content {
        let view = cx.new(|cx| {
            let page = opened(cx.weak_entity(), window, cx);
            // The answer is there before a person needs it.
            computer::the(cx).update(cx, |computer, cx| {
                if !computer.is_checked() {
                    computer.check(cx);
                }
            });
            Self {
                page,
                shown: Shown::make(page, window, cx),
                focus: cx.focus_handle(),
                waits_for_keyboard: false,
                _looks_again: computer::look_again_with(window, cx),
            }
        });
        view.update(cx, |view, cx| view.focus_page(window, cx));
        Content::new(view, cx)
    }

    pub(super) fn show(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        if self.page != page {
            self.page = page;
            self.shown = Shown::make(page, window, cx);
            cx.notify();
        }
        self.waits_for_keyboard = window.has_active_dialog(cx);
        if !self.waits_for_keyboard {
            self.focus_page(window, cx);
        }
    }

    fn focus_page(&self, window: &mut Window, cx: &mut Context<Self>) {
        match &self.shown {
            Shown::Projects(list) => list.update(cx, |list, cx| list.focus(window, cx)),
            Shown::New(page) => page.update(cx, |page, cx| page.focus(window, cx)),
            Shown::Computer(_) => self.focus.focus(window, cx),
        }
    }
}

/// One page in the bar at the side.
struct Item {
    id: &'static str,
    name: Text,
    icon: IconName,
    is_active: bool,
    go: fn() -> Box<dyn Action>,
}

impl Home {
    fn items(&self) -> [Item; 2] {
        [
            Item {
                id: "home-projects",
                name: Text::new("home.projects"),
                icon: IconName::Folder,
                is_active: self.page != Page::Computer,
                go: || Box::new(ShowProjects),
            },
            Item {
                id: "home-setup",
                name: Text::new("home.setup"),
                icon: IconName::Wrench,
                is_active: self.page == Page::Computer,
                go: || Box::new(ShowComputer),
            },
        ]
    }

    fn bar(&self) -> impl IntoElement + use<> {
        let items = self.items().map(|item| {
            let go = item.go;
            let mut row = SidebarMenuItem::new(SharedString::from(item.name));
            // GPUI Kit 1.2.0 cuts the ring of the focus off here.
            row.style().overflow.x = Some(Overflow::Visible);
            row.id(item.id)
                .icon(item.icon)
                .active(item.is_active)
                .on_click(move |_, window, cx| window.dispatch_action(go(), cx))
        });
        Sidebar::new("home-bar")
            .collapsible(false)
            .w(rems(14.5))
            // The list around it cuts as well, so the ring gets room.
            .child(SidebarMenu::new().px_1().children(items))
    }

    /// The Sidebar of GPUI Kit 1.2.0 has one width in pixels for its icons, and cuts large ones.
    fn narrow_bar(&self, cx: &App) -> impl IntoElement + use<> {
        let items = self.items().map(|item| {
            let go = item.go;
            Button::new(item.id)
                .ghost()
                .icon(item.icon)
                .selected(item.is_active)
                .accessibility_label(item.name)
                .with_tip(item.name)
                .on_click(move |_, window, cx| window.dispatch_action(go(), cx))
        });
        v_flex()
            .id("home-bar")
            .role(Role::Navigation)
            .h_full()
            .p_2()
            .gap_2()
            .bg(cx.theme().sidebar)
            .border_r_1()
            .border_color(cx.theme().sidebar_border)
            .children(items)
    }
}

impl Focusable for Home {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Home {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.waits_for_keyboard && !window.has_active_dialog(cx) {
            self.waits_for_keyboard = false;
            cx.defer_in(window, |this, window, cx| {
                // Another question can have come since then.
                if window.has_active_dialog(cx) {
                    this.waits_for_keyboard = true;
                } else {
                    this.focus_page(window, cx);
                }
            });
        }
        let is_narrow = window.viewport_size().width < window.rem_size() * NARROW;
        let bar = if is_narrow {
            self.narrow_bar(cx).into_any_element()
        } else {
            self.bar().into_any_element()
        };
        let page = match &self.shown {
            Shown::Projects(page) => page.clone().into_any_element(),
            Shown::New(page) => page.clone().into_any_element(),
            Shown::Computer(page) => page.clone().into_any_element(),
        };
        h_flex()
            .id("home")
            .test_support()
            .track_focus(&self.focus)
            .flex_row_dir(cx)
            .size_full()
            .items_start()
            .bg(cx.theme().tab_bar)
            .child(div().h_full().flex_shrink_0().child(bar))
            .child(v_flex().flex_1().min_w_0().h_full().child(page))
    }
}
