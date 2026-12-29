// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the larger screens are made of: docks, a sidebar, settings, lists and toolbars.

use gpui_kit::component::accordion::Accordion;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::dock::{
    BasePanel, DockArea, DockLayout, DockPlacement, DockSkin, Panel, PanelEvent, panel_handle,
};
use gpui_kit::component::list::{List, ListDelegate, ListItem, ListState};
use gpui_kit::component::setting::{
    SettingField, SettingGroup, SettingItem, SettingPage, Settings,
};
use gpui_kit::component::sidebar::{Sidebar, SidebarGroup, SidebarMenu, SidebarMenuItem};
use gpui_kit::component::toolbar::{Toolbar, ToolbarGroup};
use gpui_kit::component::{ActiveTheme, IconName, IndexPath, h_flex};
use gpui_kit::{
    App, AppContext, Context, Div, Entity, EventEmitter, FocusHandle, Focusable, IntoElement,
    ParentElement, Render, SharedString, Styled, Window, div, rems,
};
use wrensmith::theme::{TextSizes, scaled};

use super::{card, text};

/// A panel in the dock.
struct Page {
    title: &'static str,
    words: &'static str,
    focus: FocusHandle,
}

impl Page {
    fn new(title: &'static str, words: &'static str, cx: &mut App) -> Entity<Self> {
        cx.new(|cx| Self {
            title,
            words,
            focus: cx.focus_handle(),
        })
    }
}

impl EventEmitter<PanelEvent> for Page {}

impl Focusable for Page {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl BasePanel for Page {
    fn panel_name(&self) -> &'static str {
        self.title
    }
}

impl Panel for Page {
    fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        SharedString::from(self.title)
    }
}

impl Render for Page {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        text(self.words).p_2()
    }
}

/// The lines of a list with two groups.
struct Checkpoints(Option<IndexPath>);

const CHECKPOINTS: [(&str, &[&str]); 2] = [
    ("Today", &["Faster creatures", "Before the storm"]),
    ("Yesterday", &["First island"]),
];

impl ListDelegate for Checkpoints {
    type Item = ListItem;

    fn sections_count(&self, _: &App) -> usize {
        CHECKPOINTS.len()
    }

    fn items_count(&self, section: usize, _: &App) -> usize {
        CHECKPOINTS.get(section).map_or(0, |(_, items)| items.len())
    }

    fn render_section_header(
        &mut self,
        section: usize,
        _: &mut Window,
        cx: &mut Context<ListState<Self>>,
    ) -> Option<impl IntoElement> {
        let (name, _) = CHECKPOINTS.get(section)?;
        let name = text(*name).px_2().text_small();
        Some(name.text_color(cx.theme().muted_foreground))
    }

    fn render_item(
        &mut self,
        index: IndexPath,
        _: &mut Window,
        _: &mut Context<ListState<Self>>,
    ) -> Option<Self::Item> {
        let (_, items) = CHECKPOINTS.get(index.section)?;
        let name = items.get(index.row)?;
        let item = ListItem::new(index).selected(self.0 == Some(index));
        Some(item.text_normal().child(*name))
    }

    fn set_selected_index(
        &mut self,
        index: Option<IndexPath>,
        _: &mut Window,
        _: &mut Context<ListState<Self>>,
    ) {
        self.0 = index;
    }
}

/// The states of these components.
pub(super) struct Panels {
    dock: Entity<DockArea>,
    list: Entity<ListState<Checkpoints>>,
}

impl Panels {
    pub(super) fn new(window: &mut Window, cx: &mut App) -> Self {
        let (dock, _) = DockSkin::dock_area("dock", None, window, cx);
        let scene = Page::new("Scene", "The 3D view", cx);
        let code = Page::new("Rules", "The code", cx);
        let inspector = Page::new("Inspector", "Kestrel 41", cx);
        let centre = DockLayout::tabs()
            .panel_view(panel_handle(scene), cx)
            .panel_view(panel_handle(code), cx);
        let side = DockLayout::tabs().panel_view(panel_handle(inspector), cx);
        dock.update(cx, |dock, cx| {
            dock.set_center(centre, window, cx);
            dock.set_dock(DockPlacement::Right, side, window, cx);
        });
        let list = cx.new(|cx| {
            let mut list = ListState::new(Checkpoints(None), window, cx).searchable(true);
            list.set_selected_index(Some(IndexPath::default()), window, cx);
            list
        });
        let panels = Self { dock, list };
        panels.follow_size(window, cx);
        panels
    }

    pub(super) fn follow_size(&self, window: &mut Window, cx: &mut App) {
        let width = scaled(130., cx);
        self.dock.update(cx, |dock, cx| {
            dock.set_dock_size(DockPlacement::Right, width, window, cx);
        });
    }

    pub(super) fn dock(&self, cx: &App) -> Div {
        card("Dock", cx).child(div().h(rems(10.)).w_full().child(self.dock.clone()))
    }

    pub(super) fn list(&self, cx: &App) -> Div {
        let list = List::new(&self.list).search_placeholder("Search checkpoints");
        card("List", cx).child(div().h(rems(13.)).w_full().child(list))
    }
}

pub(super) fn toolbar(cx: &App) -> Div {
    let button = |id: &'static str, icon| Button::new(id).ghost().icon(icon);
    card("Toolbar and groups", cx)
        .child(
            Toolbar::new("toolbar")
                .child(
                    ToolbarGroup::new("play")
                        .label("Game")
                        .child(button("play", IconName::Play).accessibility_label("Play"))
                        .child(button("pause", IconName::Pause).accessibility_label("Pause")),
                )
                .child(Button::new("world").ghost().label("World")),
        )
        .child(
            Accordion::new("groups")
                .item(|item| {
                    item.title("Transform")
                        .open(true)
                        .child("Position, rotation and scale")
                })
                .item(|item| item.title("Visibility").child("Shown"))
                .item(|item| item.title("Locked").disabled(true).child("Nothing")),
        )
}

pub(super) fn sidebar(cx: &App) -> Div {
    let sidebar = Sidebar::new("sidebar").w_full().collapsible(false).child(
        SidebarGroup::new("Project").child(
            SidebarMenu::new()
                .child(
                    SidebarMenuItem::new("Projects")
                        .icon(IconName::Folder)
                        .active(true),
                )
                .child(SidebarMenuItem::new("Add-ons").icon(IconName::Plus))
                .child(SidebarMenuItem::new("Lessons").disable(true)),
        ),
    );
    card("Sidebar", cx).child(h_flex().h(rems(13.)).child(sidebar))
}

pub(super) fn settings(cx: &App) -> Div {
    let group = SettingGroup::new()
        .title("Look")
        .item(
            SettingItem::new("Strong contrast", SettingField::switch(|_| true, |_, _| {}))
                .description("Every edge is a clear line."),
        )
        .item(SettingItem::new(
            "Theme",
            SettingField::dropdown(
                vec![("dark".into(), "Dark".into())],
                |_| "dark".into(),
                |_, _| {},
            ),
        ));
    let settings = Settings::new("settings")
        .sidebar_width(scaled(120., cx))
        .page(SettingPage::new("General").group(group))
        .page(SettingPage::new("Keyboard"));
    card("Settings", cx)
        .w(rems(55.))
        .child(div().h(rems(16.)).w_full().child(settings))
}
