// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the menu has in it: a search field, the ways to another project, and the projects.

use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::base::actions::{Confirm, SelectDown, SelectUp};
use gpui_kit::base::{LogicalStyledExt, TestSupportExt};
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::kbd::Kbd;
use gpui_kit::component::list::{List, ListDelegate, ListState};
use gpui_kit::component::live_region::LiveRegion;
use gpui_kit::component::{ActiveTheme, Icon, Sizable, h_flex, v_flex};
use gpui_kit::{
    Action, App, AppContext, Context, DismissEvent, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement, IntoElement, ParentElement, Pixels, Render, SharedString,
    StatefulInteractiveElement, Styled, Subscription, Window, div, rems,
};

use super::rows::{Row, Rows};
use crate::home::{NewProject, ShowProjects};
use crate::language::Text;
use crate::menus::{self, WINDOW_CONTEXT};
use crate::opening::{self, OpenProject};
use crate::pieces::{muted, text, when_focus_goes};
use crate::projects::{self, Projects, Recent};
use crate::theme::{TextSizes, top_bar_height};

/// The width of the menu, and what stays free beside and below it, in root sizes.
const WIDTH: f32 = 24.;
const FREE: f32 = 1.;
/// What stands above and below the projects, in root sizes.
const AROUND: f32 = 11.;
/// A note below the projects, with its text on three lines.
const NOTE: f32 = 6.;
/// The least and the most room for the projects, in root sizes.
const LEAST: f32 = 5.25;
const MOST: f32 = 28.;

/// Returns the width of the menu. In a narrow window it is as wide as there is room for.
pub(super) fn width(window: &Window) -> Pixels {
    let rem = window.rem_size();
    rems(WIDTH)
        .to_pixels(rem)
        .min(window.viewport_size().width - rems(2. * FREE).to_pixels(rem))
}

pub(super) struct Chooser {
    projects: Entity<Projects>,
    search: Entity<InputState>,
    list: Entity<ListState<Rows>>,
    focus: FocusHandle,
    /// Only then it follows the projects.
    pub(super) is_open: bool,
    _changes: [Subscription; 3],
}

impl EventEmitter<DismissEvent> for Chooser {}

impl Focusable for Chooser {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.search.focus_handle(cx)
    }
}

impl Chooser {
    pub(super) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let projects = projects::the(cx);
        let search =
            cx.new(|cx| InputState::new(window, cx).placeholder(Text::new("projects.search")));
        let this = cx.weak_entity();
        let choose = Rc::new(move |row: &Row, window: &mut Window, cx: &mut App| {
            let (this, row) = (this.clone(), row.clone());
            // The list is busy with this click.
            window.defer(cx, move |_, cx| {
                // Fails when the window closes at this moment.
                drop(this.update(cx, |_, cx| {
                    cx.emit(DismissEvent);
                    open(&row, cx);
                }));
            });
        });
        let list = cx.new(|cx| ListState::new(Rows::new(choose), window, cx));
        let focus = cx.focus_handle();
        Self {
            _changes: [
                when_focus_goes(&focus, window, cx, |_, cx| cx.emit(DismissEvent)),
                cx.observe_in(&projects, window, |this, _, window, cx| {
                    if this.is_open {
                        this.take(window, cx);
                    }
                }),
                cx.subscribe_in(&search, window, |this, search, event, window, cx| {
                    if matches!(event, InputEvent::Change) {
                        let query = search.read(cx).value();
                        this.find(&query, window, cx);
                    }
                }),
            ],
            projects,
            search,
            list,
            focus,
            is_open: false,
        }
    }

    /// Begins anew, each time when the menu opens.
    pub(super) fn begin(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search
            .update(cx, |search, cx| search.set_value("", window, cx));
        self.take(window, cx);
        self.find("", window, cx);
        // A disk can be gone since the last look.
        self.projects.update(cx, Projects::read);
    }

    fn take(&self, window: &mut Window, cx: &mut Context<Self>) {
        let here = projects::of_window(window, cx);
        let here = here.map(|project| project.read(cx).root().folder().to_owned());
        let projects = self.projects.clone();
        self.list.update(cx, |list, cx| {
            let projects = projects.read(cx);
            let rows = list.delegate_mut();
            rows.take(projects, here.as_deref(), cx);
            let chosen = rows.again();
            list.set_selected_index(chosen, window, cx);
            cx.notify();
        });
        cx.notify();
    }

    fn find(&self, query: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.list.update(cx, |list, cx| {
            list.delegate_mut().search(query);
            let first = list.delegate().first();
            list.set_selected_index(first, window, cx);
            list.scroll_to_selected_item(window, cx);
            cx.notify();
        });
        cx.notify();
    }

    /// Chooses the next project or the one before it, while the focus stays in the search field.
    fn step(&self, is_forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.list.update(cx, |list, cx| {
            let next = list.delegate().next(is_forward);
            list.set_selected_index(next, window, cx);
            list.scroll_to_selected_item(window, cx);
            cx.notify();
        });
        cx.notify();
    }

    fn confirm(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.list.update(cx, |list, cx| {
            list.delegate_mut().confirm(false, window, cx);
        });
    }

    /// Makes a row that runs a command of the app and closes the menu.
    fn command(
        id: &'static str,
        name: Text,
        action: impl Action + Clone,
        window: &Window,
        cx: &Context<Self>,
    ) -> Button {
        let keys = Kbd::binding_for_action(&action, Some(WINDOW_CONTEXT), window);
        Button::new(id)
            .ghost()
            .accessibility_label(name)
            .w_full()
            .h_auto()
            .min_h(rems(1.75))
            .px_2()
            .child(
                h_flex()
                    .flex_row_dir(cx)
                    .w_full()
                    .justify_between()
                    .gap_3()
                    .text_normal()
                    .child(SharedString::from(name))
                    .children(keys.map(|keys| keys.appearance(false))),
            )
            .on_click(cx.listener(move |_, _, window, cx| {
                cx.emit(DismissEvent);
                let action = action.boxed_clone();
                // The menu gives the focus back first.
                menus::after_menu(window, cx, move |window, cx| {
                    window.dispatch_action(action, cx);
                });
            }))
    }
}

/// Opens a project, or brings its window to the front.
fn open(row: &Row, cx: &mut App) {
    if row.is_here {
        return;
    }
    let folder = row.folder.clone();
    let is_open = projects::the(cx).update(cx, |projects, cx| projects.bring_forward(&folder, cx));
    if !is_open {
        cx.defer(move |cx| opening::open_again(folder, cx));
    }
}

/// Says why the projects that were opened before are not here, as the start screen does.
fn note(recent: &Recent, cx: &App) -> Option<impl IntoElement + use<>> {
    let (title, words) = match recent {
        Recent::Unread(why) => why.words(),
        Recent::NoHome => (
            Text::new("projects.no_home.title"),
            Text::new("projects.no_home.text"),
        ),
        Recent::Known(_) | Recent::Loading => return None,
    };
    let sign = Icon::new(IconName::TriangleAlert)
        .small()
        .flex_shrink_0()
        .text_color(cx.theme().warning);
    let both = v_flex()
        .flex_1()
        .min_w_0()
        .child(text("note", title))
        .child(muted("note-text", words, cx).text_small());
    let note = h_flex()
        .flex_row_dir(cx)
        .flex_shrink_0()
        .items_start()
        .gap_2()
        .p_3()
        .border_t_1()
        .border_color(cx.theme().border);
    Some(note.child(sign).child(both))
}

impl Render for Chooser {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let rem = window.rem_size();
        let free = window.viewport_size().height - top_bar_height(cx);
        let note = note(self.projects.read(cx).recent(), cx);
        let below = if note.is_some() { NOTE } else { 0. };
        let room = free / rem - AROUND - below - 2. * FREE;
        let rows = self.list.read(cx).delegate();
        let height = rows.height().min(MOST).min(room).max(LEAST);
        let chosen = rows.chosen().map_or_default(Row::label);
        let line = cx.theme().border;
        v_flex()
            .id("projects-to-choose")
            .test_support()
            .track_focus(&self.focus)
            .max_h(free - rems(FREE).to_pixels(rem))
            .overflow_y_scroll()
            .text_normal()
            .child(
                div()
                    .flex_shrink_0()
                    .p_1()
                    // GPUI Kit gives these keys to a list, and here they work from the field above it.
                    .key_context("List")
                    .on_action(cx.listener(|this, _: &SelectDown, window, cx| {
                        this.step(true, window, cx);
                    }))
                    .on_action(cx.listener(|this, _: &SelectUp, window, cx| {
                        this.step(false, window, cx);
                    }))
                    .on_action(cx.listener(|this, _: &Confirm, window, cx| {
                        this.confirm(window, cx);
                    }))
                    .child(
                        Input::new(&self.search)
                            .bg_field(cx)
                            .aria_label(Text::new("projects.search"))
                            .prefix(
                                Icon::new(IconName::Search)
                                    .small()
                                    .text_color(cx.theme().muted_foreground),
                            ),
                    ),
            )
            .child(
                v_flex()
                    .flex_shrink_0()
                    .px_1()
                    .pb_1()
                    .child(Self::command(
                        "menu-new-project",
                        Text::new("menu.file.new_project"),
                        NewProject,
                        window,
                        cx,
                    ))
                    .child(Self::command(
                        "menu-open-project",
                        Text::new("menu.file.open_project"),
                        OpenProject,
                        window,
                        cx,
                    )),
            )
            .child(
                div()
                    .id("projects-in-menu")
                    .test_support()
                    .flex_shrink_0()
                    .border_t_1()
                    .border_color(line)
                    .h(rems(height))
                    .child(List::new(&self.list).size_full()),
            )
            .children(note)
            .child(
                div()
                    .flex_shrink_0()
                    .p_1()
                    .border_t_1()
                    .border_color(line)
                    .child(Self::command(
                        "menu-all-projects",
                        Text::new("project_menu.all"),
                        ShowProjects,
                        window,
                        cx,
                    )),
            )
            // The focus stays in the field, so a screen reader would not hear which project is chosen.
            .child(
                LiveRegion::new("chosen-project", chosen)
                    .absolute()
                    .size_0()
                    .overflow_hidden(),
            )
    }
}
