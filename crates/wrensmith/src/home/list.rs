// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The page with the projects that were opened before.

use std::path::PathBuf;

use gpui_kit::assets::IconName;
use gpui_kit::base::{LogicalStyledExt, TestSupportExt};
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::empty::{Empty, EmptyContent, EmptyDescription, EmptyHeader, EmptyTitle};
use gpui_kit::component::label::Label;
use gpui_kit::component::list::{List, ListDelegate, ListItem, ListState};
use gpui_kit::component::live_region::LiveRegion;
use gpui_kit::component::menu::DropdownMenu;
use gpui_kit::component::native_menu::NativeMenu;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{
    ActiveTheme, Icon, IndexPath, Sizable, StyledExt, ThemeStyled, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    Action, AnyElement, App, AppContext, Context, Entity, FocusHandle, Focusable,
    InteractiveElement, IntoElement, MouseButton, ParentElement, Pixels, Point, Render,
    SharedString, StatefulInteractiveElement, Styled, Subscription, Task, Window, div, rems,
};
use jiff::Timestamp;
use wrensmith_project::recent::ProjectPlace;

use super::NewProject;
use crate::computer::{self, Computer, ShowComputer};
use crate::language::Text;
use crate::opening::{self, OpenProject};
use crate::pieces::{WithTip, button, button_with_icon, card, mark, muted, text, tip};
use crate::projects::{
    self, Entry, ForgetRecent, OpenRecent, Projects, Recent, ShowRecentFolder, Unread, is_missing,
    words,
};
use crate::theme::TextSizes;
use crate::window::reading;
use crate::{messages, moments};

pub(super) struct ProjectList {
    projects: Entity<Projects>,
    computer: Entity<Computer>,
    /// Has the focus while there is no list.
    focus: FocusHandle,
    list: Entity<ListState<Rows>>,
    _changes: [Subscription; 3],
}

/// One project as the list shows it.
#[derive(Clone)]
struct Row {
    folder: PathBuf,
    name: SharedString,
    place: SharedString,
    /// When it was opened, how far its build is, or why it cannot be opened.
    state: SharedString,
    /// The whole day and time when it was opened, when the row says that.
    opened: Option<SharedString>,
    is_missing: bool,
    is_open: bool,
}

/// The rows that the search leaves.
struct Rows {
    projects: Entity<Projects>,
    all: Vec<Row>,
    shown: Vec<usize>,
    query: String,
    selected: Option<IndexPath>,
}

impl ProjectList {
    pub(super) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let projects = projects::the(cx);
        let computer = computer::the(cx);
        let rows = Rows {
            projects: projects.clone(),
            all: Vec::new(),
            shown: Vec::new(),
            query: String::new(),
            selected: None,
        };
        let list = cx.new(|cx| {
            let mut list = ListState::new(rows, window, cx).searchable(true);
            list.delegate_mut().take(cx);
            // Enter then opens the project of the last time.
            list.set_selected_index(Some(IndexPath::default()), window, cx);
            list
        });
        Self {
            _changes: [
                cx.observe_in(&projects, window, |this, _, window, cx| {
                    this.refresh(cx);
                    if this.focus.is_focused(window) {
                        this.focus(window, cx);
                    }
                }),
                cx.observe(&computer, |_, _, cx| cx.notify()),
                cx.observe(&moments::the(cx), |this, _, cx| this.refresh(cx)),
            ],
            projects,
            computer,
            focus: cx.focus_handle(),
            list,
        }
    }

    pub(super) fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        if self.has_list(cx) {
            self.list.update(cx, |list, cx| list.focus(window, cx));
        } else {
            // What is not in the window cannot run a command.
            self.focus.focus(window, cx);
        }
    }

    fn has_list(&self, cx: &App) -> bool {
        let recent = self.projects.read(cx).recent();
        matches!(recent, Recent::Known(entries) if !entries.is_empty())
    }

    fn refresh(&self, cx: &mut Context<Self>) {
        self.list.update(cx, |list, cx| {
            list.delegate_mut().take(cx);
            cx.notify();
        });
        cx.notify();
    }

    /// Says that closing a window stopped a build, and that nothing is lost.
    fn stopped_build(&self, cx: &App) -> Option<AnyElement> {
        let name = self.projects.read(cx).stopped_build()?;
        let words = Text::new("home.build_stopped").with(&[("name", name)]);
        let projects = self.projects.clone();
        let close =
            button("close-stopped", Text::new("message.close")).on_click(move |_, _, cx| {
                projects.update(cx, Projects::forget_stopped_build);
            });
        Some(
            card(cx)
                .id("stopped-build")
                .test_support()
                .p_4()
                .child(
                    h_flex()
                        .flex_row_dir(cx)
                        .flex_wrap()
                        .gap_3()
                        .child(mark(IconName::Info).text_color(cx.theme().muted_foreground))
                        .child(
                            div()
                                .flex_1()
                                .min_w(rems(14.))
                                .child(LiveRegion::new("stopped-words", words).w_full()),
                        )
                        .child(close),
                )
                .into_any_element(),
        )
    }

    /// Says that a build cannot work yet, before the person chose anything.
    fn warning(&self, cx: &App) -> Option<AnyElement> {
        let missing = self.computer.read(cx).missing();
        if missing.is_empty() {
            return None;
        }
        let words = if computer::is_only_not_seen(&missing) {
            Text::new("home.computer_does_not_see")
        } else {
            Text::new("home.computer_misses")
        };
        let words = text("words", words);
        let show = button("show-computer", Text::new("build.show_computer"))
            .on_click(|_, window, cx| window.dispatch_action(Box::new(ShowComputer), cx));
        Some(
            card(cx)
                .id("computer-warning")
                .test_support()
                .p_4()
                .child(
                    h_flex()
                        .flex_row_dir(cx)
                        .flex_wrap()
                        .gap_3()
                        .child(mark(IconName::TriangleAlert).text_color(cx.theme().warning))
                        .child(div().flex_1().min_w(rems(14.)).child(words))
                        .child(show),
                )
                .into_any_element(),
        )
    }
}

fn header(has_buttons: bool, cx: &App) -> impl IntoElement {
    let buttons = has_buttons.then(|| {
        h_flex()
            .flex_row_dir(cx)
            .flex_wrap()
            .gap_2()
            .child(open_project(cx))
            .child(new_project(cx).primary())
    });
    h_flex()
        .flex_row_dir(cx)
        .flex_wrap()
        .w_full()
        .flex_shrink_0()
        .justify_between()
        .gap_3()
        .child(
            Label::new(Text::new("home.projects"))
                .id("title")
                .text_xl()
                .font_semibold(),
        )
        .children(buttons)
}

fn open_project(cx: &App) -> Button {
    let name = Text::new("menu.file.open_project");
    button_with_icon("open-project", IconName::FolderOpen, name, cx)
        .on_click(|_, window, cx| window.dispatch_action(Box::new(OpenProject), cx))
}

fn new_project(cx: &App) -> Button {
    let name = Text::new("menu.file.new_project");
    button_with_icon("new-project", IconName::Plus, name, cx)
        .on_click(|_, window, cx| window.dispatch_action(Box::new(NewProject), cx))
}

/// Fills the page when there is no list, with what the person can do.
fn nothing(title: Text, words: Text, buttons: Vec<Button>, cx: &App) -> AnyElement {
    let words = Label::new(words)
        .id("nothing-text")
        .text_color(cx.theme().muted_foreground);
    Empty::new()
        .flex_shrink_0()
        .header(
            EmptyHeader::new()
                .title(EmptyTitle::new().child(Label::new(title).id("nothing-title")))
                .description(EmptyDescription::new().child(words)),
        )
        .content(
            EmptyContent::new()
                .flex_row()
                .flex_wrap()
                .justify_center()
                .gap_2()
                .max_w(rems(40.))
                .children(buttons),
        )
        .into_any_element()
}

fn unread(why: &Unread, cx: &App) -> AnyElement {
    let (title, words, file) = match why {
        Unread::Broken(file) => (
            Text::new("projects.unread.broken.title"),
            Text::new("projects.unread.broken.text"),
            Some(file),
        ),
        Unread::Newer => (
            Text::new("projects.unread.newer.title"),
            Text::new("projects.unread.newer.text"),
            None,
        ),
        Unread::NoAccess(file) => (
            Text::new("projects.unread.no_access.title"),
            Text::new("projects.unread.no_access.text"),
            Some(file),
        ),
    };
    let mut buttons = vec![
        new_project(cx).primary(),
        open_project(cx),
        button("read-again", Text::new("projects.read_again")).on_click(|_, _, cx| {
            projects::the(cx).update(cx, super::super::projects::Projects::read);
        }),
    ];
    if let Some(file) = file.filter(|file| file.is_absolute()).cloned() {
        buttons.push(
            button("show-file", Text::new("projects.show_file"))
                .on_click(move |_, _, cx| messages::show_file(file.clone(), cx)),
        );
    }
    nothing(title, words, buttons, cx)
}

impl Render for ProjectList {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let recent = self.projects.read(cx).recent();
        let has_list = self.has_list(cx);
        let body = match recent {
            Recent::Known(_) if has_list => {
                let list = List::new(&self.list)
                    .search_placeholder(Text::new("projects.search"))
                    .size_full();
                let has_focus = self.list.focus_handle(cx).is_focused(window);
                div()
                    .flex_1()
                    // With large text the page scrolls before the list gets too small to use.
                    .min_h(rems(12.))
                    .rounded(cx.theme().radius_lg)
                    // The search field has no edge of its own, and the arrow keys choose a row from there.
                    .when(has_focus, |this| this.focus_ring_style(window, cx))
                    .child(
                        card(cx)
                            .id("projects")
                            .test_support()
                            .h_full()
                            .overflow_hidden()
                            .child(list),
                    )
                    .into_any_element()
            }
            Recent::Known(_) => nothing(
                Text::new("projects.none.title"),
                Text::new("projects.none.text"),
                vec![new_project(cx).primary(), open_project(cx)],
                cx,
            ),
            Recent::Loading => h_flex()
                .id("loading")
                .test_support()
                .flex_row_dir(cx)
                .gap_3()
                .p_4()
                .child(Spinner::new().small())
                .child(muted("loading-text", Text::new("projects.loading"), cx))
                .into_any_element(),
            Recent::NoHome => nothing(
                Text::new("projects.no_home.title"),
                Text::new("projects.no_home.text"),
                Vec::new(),
                cx,
            ),
            Recent::Unread(why) => unread(why, cx),
        };
        let page = v_flex()
            .id("project-list")
            .test_support()
            .track_focus(&self.focus)
            .p_6()
            .gap_4()
            .child(header(has_list, cx))
            .children(self.stopped_build(cx))
            .children(self.warning(cx))
            .child(body);
        reading::page(page, window, cx)
    }
}

impl Rows {
    /// Makes the rows of what is known now, and keeps the search.
    fn take(&mut self, cx: &App) {
        let projects = self.projects.read(cx);
        self.all = match projects.recent() {
            Recent::Known(entries) => entries
                .iter()
                .map(|entry| row(entry, projects, cx))
                .collect(),
            _ => Vec::new(),
        };
        self.filter();
    }

    fn filter(&mut self) {
        let query = self.query.to_lowercase();
        let fits = |row: &Row| {
            row.name.to_lowercase().contains(&query) || row.place.to_lowercase().contains(&query)
        };
        let all = self.all.iter().enumerate();
        self.shown = all
            .filter(|(_, row)| fits(row))
            .map(|(place, _)| place)
            .collect();
    }

    fn at(&self, index: IndexPath) -> Option<&Row> {
        self.all.get(*self.shown.get(index.row)?)
    }
}

fn row(entry: &Entry, projects: &Projects, cx: &App) -> Row {
    let folder = entry.project.folder.raw();
    let open = projects.open_in(folder);
    let mut opened = None;
    let state = match (open, entry.place) {
        (Some(open), _) => open.read(cx).status(),
        (None, Some(ProjectPlace::Gone)) => Text::new("projects.state.gone").into(),
        (None, Some(ProjectPlace::DiskMissing)) => Text::new("projects.state.disk_missing").into(),
        (None, Some(ProjectPlace::NoProject)) => Text::new("projects.state.no_project").into(),
        (None, Some(ProjectPlace::Unknown)) => Text::new("projects.state.unknown").into(),
        (None, Some(ProjectPlace::Present) | None) => entry.project.opened.map_or_default(|then| {
            let when = moments::when(then, Timestamp::now(), cx);
            opened = Some(when.full.into());
            words::opened(when.words)
        }),
    };
    Row {
        folder: folder.clone(),
        name: entry.project.name.to_string().into(),
        place: words::folder(folder, projects.home()),
        state,
        opened,
        is_missing: open.is_none() && is_missing(entry.place),
        is_open: open.is_some(),
    }
}

impl ListDelegate for Rows {
    type Item = ListItem;

    fn perform_search(
        &mut self,
        query: &str,
        window: &mut Window,
        cx: &mut Context<ListState<Self>>,
    ) -> Task<()> {
        query.trim().clone_into(&mut self.query);
        self.filter();
        // The list is busy with this call.
        let list = cx.entity();
        window.defer(cx, move |window, cx| {
            list.update(cx, |list, cx| {
                let first = (!list.delegate().shown.is_empty()).then(IndexPath::default);
                list.set_selected_index(first, window, cx);
                cx.notify();
            });
        });
        Task::ready(())
    }

    fn items_count(&self, _: usize, _: &App) -> usize {
        self.shown.len()
    }

    fn variable_item_height(&self, _: &App) -> bool {
        true
    }

    fn item_accessibility_label(&self, index: IndexPath, _: &App) -> Option<SharedString> {
        let row = self.at(index)?;
        let mut label = format!("{}, {}, {}", row.name, row.place, row.state);
        if let Some(opened) = &row.opened {
            label.push_str(", ");
            label.push_str(opened);
        }
        Some(label.into())
    }

    fn render_item(
        &mut self,
        index: IndexPath,
        _: &mut Window,
        cx: &mut Context<ListState<Self>>,
    ) -> Option<Self::Item> {
        let row = self.at(index)?.clone();
        let is_selected = self.selected == Some(index);
        let icon = if row.is_missing {
            IconName::FolderX
        } else {
            IconName::Folder
        };
        let state_colour = if row.is_missing {
            cx.theme().warning
        } else if row.is_open {
            cx.theme().foreground
        } else {
            cx.theme().muted_foreground
        };
        let folder = row.folder.to_str();
        let folder = folder.map(|folder| SharedString::from(folder.to_owned()));
        let menu = folder
            .clone()
            .map(|folder| more(folder, &row.name, is_selected));
        let state = (!row.state.is_empty()).then(|| {
            let state = text("state", row.state)
                .text_small()
                .text_color(state_colour);
            let opened = row.opened;
            div()
                .id("when")
                .child(state)
                .when_some(opened, |this, opened| {
                    this.tooltip(move |window, cx| tip(opened.clone()).build(window, cx))
                })
        });
        Some(
            ListItem::new(SharedString::from(
                row.folder.to_string_lossy().into_owned(),
            ))
            .px_4()
            .py_3()
            .edge_of_choice(is_selected, cx)
            .when_some(folder, |this, folder| {
                this.on_mouse_down(MouseButton::Right, move |event, window, cx| {
                    open_menu(&folder, event.position, window, cx);
                })
            })
            .child(
                h_flex()
                    .flex_row_dir(cx)
                    .w_full()
                    .gap_3()
                    .child(mark(icon).text_color(cx.theme().muted_foreground))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(text("name", row.name).font_semibold())
                            .child(muted("place", row.place, cx).text_small())
                            .when_some(state, ParentElement::child),
                    )
                    .children(menu),
            ),
        )
    }

    fn render_empty(
        &mut self,
        _: &mut Window,
        cx: &mut Context<ListState<Self>>,
    ) -> impl IntoElement {
        let words = Text::new("projects.not_found").with(&[("words", &self.query)]);
        div().p_4().child(muted("not-found", words, cx))
    }

    fn set_selected_index(
        &mut self,
        index: Option<IndexPath>,
        _: &mut Window,
        _: &mut Context<ListState<Self>>,
    ) {
        self.selected = index;
    }

    fn confirm(&mut self, _: bool, _: &mut Window, cx: &mut Context<ListState<Self>>) {
        if let Some(row) = self.selected.and_then(|index| self.at(index)) {
            let folder = row.folder.clone();
            cx.defer(move |cx| opening::open_again(folder, cx));
        }
    }
}

/// Returns what can be done with a project, for its button and for a right click.
fn choices(folder: &SharedString) -> [(Text, Box<dyn Action>); 3] {
    let folder = || folder.clone();
    [
        (
            Text::new("opening.open"),
            Box::new(OpenRecent { folder: folder() }),
        ),
        (
            Text::new("project.show_folder"),
            Box::new(ShowRecentFolder { folder: folder() }),
        ),
        (
            Text::new("projects.remove"),
            Box::new(ForgetRecent { folder: folder() }),
        ),
    ]
}

/// Opens the menu of a project at the pointer: that of the system on macOS and Windows.
fn open_menu(folder: &SharedString, at: Point<Pixels>, window: &mut Window, cx: &mut App) {
    // The menu gets the focus on Linux, so there the press on the row may not take it back.
    if cfg!(target_os = "linux") {
        window.prevent_default();
    }
    let [open, show, forget] = choices(folder);
    NativeMenu::new()
        .menu(open.0, open.1)
        .menu(show.0, show.1)
        .separator()
        .menu(forget.0, forget.1)
        .show(at, window, cx);
}

/// Makes the button with what else can be done with a project. The Tab key goes from the list
/// to the one of the chosen row.
fn more(folder: SharedString, name: &str, is_selected: bool) -> impl IntoElement + use<> {
    let label = Text::new("projects.more").with(&[("name", name)]);
    let button = Button::new("more")
        .ghost()
        .small()
        .icon(Icon::new(IconName::Ellipsis))
        .accessibility_label(label.clone())
        .with_tip(label)
        .tab_stop(is_selected)
        .dropdown_menu(move |menu, _, _| {
            let [open, show, forget] = choices(&folder);
            menu.menu(open.0, open.1)
                .menu(show.0, show.1)
                .separator()
                .menu(forget.0, forget.1)
        });
    div()
        // A click here is no click on the row, which would open the project.
        .id("more-area")
        .flex_shrink_0()
        .on_click(|_, _, cx| cx.stop_propagation())
        .child(button)
}
