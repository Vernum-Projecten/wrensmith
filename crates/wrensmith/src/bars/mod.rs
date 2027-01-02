// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The bars around the panels of the main window.
//!
//! Every part of a bar has a fixed [`Spot`], so that a later feature fills its own without
//! moving the others. A spot that nothing fills takes no room, and the bar at the bottom is
//! there only when it has something to say.

mod all_projects;
mod cog;
mod place;
mod search;
pub(crate) mod sides;
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::fmt;
use std::rc::Rc;

use gpui_kit::base::{LogicalStyledExt, TestSupportExt};
use gpui_kit::component::status_bar::StatusBar;
use gpui_kit::component::{ActiveTheme, Icon, IconName, Sizable, h_flex};
use gpui_kit::{
    AnyView, App, AppContext, Context, Entity, Global, InteractiveElement, IntoElement,
    ParentElement, Pixels, Render, RenderOnce, Role, SharedString, StatefulInteractiveElement,
    Styled, Window, div,
};

use crate::pieces::tip;
use crate::project_menu::ProjectMenu;
use crate::theme::{TextSizes, bottom_bar_height, title_bar_height, top_bar_height};
use crate::workspace::Workspace;

/// A fixed place in one of the bars, in the order of the designs.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Spot {
    /// At the top, at the start of the window of a project: the way back to all projects.
    Home,
    /// Behind it: the project of the window, with the menu of all projects.
    Projects,
    /// Behind it, in a window without room for the bars at the sides: the place where the person works.
    Place,
    /// Behind it: saving, undo and redo.
    Edit,
    /// At the top, in the middle: playing the game.
    Game,
    /// At the top, at the end: finding a command.
    Find,
    /// Behind it: what belongs to the whole project, such as checkpoints and building.
    Project,
    /// The last one at the top: the settings, the look and the layout of the panels.
    Cog,
    /// At the bottom, at the start: work in the background.
    Work,
    /// Behind it: what else there is to know about the project, such as a game that runs.
    State,
    /// Behind it: whether everything is saved.
    Saving,
    /// At the bottom, at the end: a new version of the app.
    Update,
    /// Behind it: the number of errors.
    Errors,
    /// Behind it: the number of warnings.
    Warnings,
    /// The branch of the project in Git.
    Branch,
    /// The last one at the bottom: the MCP server and its connections.
    Connections,
}

/// Words in the bar at the bottom, with a mark before them.
///
/// In a narrow window they end with dots. The tooltip and the name for screen readers always
/// have all of them.
#[derive(Clone, IntoElement)]
pub struct StatusWords {
    id: &'static str,
    icon: Option<IconName>,
    words: SharedString,
}

impl fmt::Debug for StatusWords {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StatusWords")
            .field("id", &self.id)
            .field("words", &self.words)
            .finish_non_exhaustive()
    }
}

impl StatusWords {
    /// Describes the words. `id` never changes, also when the words do.
    pub fn new(id: &'static str, words: impl Into<SharedString>) -> Self {
        Self {
            id,
            icon: None,
            words: words.into(),
        }
    }

    /// Puts a mark before the words, which never gets smaller.
    #[must_use]
    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }
}

impl RenderOnce for StatusWords {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let words = self.words.clone();
        h_flex()
            .id(self.id)
            .test_support()
            .role(Role::Label)
            .aria_label(self.words.clone())
            .flex_row_dir(cx)
            .min_w_0()
            .px_2()
            .gap_1()
            .tooltip(move |window, cx| tip(words.clone()).build(window, cx))
            .children(
                self.icon
                    .map(|icon| Icon::new(icon).small().flex_shrink_0()),
            )
            .child(div().min_w_0().truncate().child(self.words))
    }
}

type Build = Rc<dyn Fn(&mut Window, &mut App) -> AnyView>;

#[derive(Default)]
struct Items(BTreeMap<Spot, Build>);

impl Global for Items {}

/// Fills a spot in every main window that opens from now on.
///
/// Call it when the app starts, after [`start`](crate::start). Each window builds its own
/// view, which draws nothing while it has nothing to say. A second view for the same spot
/// takes the place of the first.
pub fn add<V: Render>(
    spot: Spot,
    build: impl Fn(&mut Window, &mut Context<V>) -> V + 'static,
    cx: &mut App,
) {
    let build =
        move |window: &mut Window, cx: &mut App| AnyView::from(cx.new(|cx| build(window, cx)));
    let items = &mut cx.default_global::<Items>().0;
    items.insert(spot, Rc::new(build));
}

fn has_bottom(cx: &App) -> bool {
    let items = cx.try_global::<Items>();
    items.is_some_and(|items| items.0.keys().any(|spot| *spot >= Spot::Work))
}

/// Returns the height that the bars of a main window take together.
pub(crate) fn height(cx: &App) -> Pixels {
    let menus = if crate::window::has_menu_row(cx) {
        title_bar_height(cx)
    } else {
        Pixels::ZERO
    };
    let bottom = if has_bottom(cx) {
        bottom_bar_height(cx)
    } else {
        Pixels::ZERO
    };
    menus + top_bar_height(cx) + bottom
}

/// What stands in the bars of one window.
#[derive(Debug)]
pub(crate) struct Bars {
    items: BTreeMap<Spot, AnyView>,
}

impl Bars {
    pub(crate) fn new(
        workspace: Option<&Entity<Workspace>>,
        has_project: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        let builds: Vec<_> = cx
            .try_global::<Items>()
            .into_iter()
            .flat_map(|items| &items.0)
            .map(|(spot, build)| (*spot, Rc::clone(build)))
            .collect();
        let builds = builds.into_iter();
        let mut items: BTreeMap<_, _> = builds
            .map(|(spot, build)| (spot, build(window, cx)))
            .collect();
        if has_project {
            items.insert(Spot::Home, cx.new(|_| all_projects::AllProjects).into());
            let projects = cx.new(|cx| ProjectMenu::new(window, cx));
            items.insert(Spot::Projects, projects.into());
        }
        items.insert(Spot::Find, cx.new(|_| search::Search).into());
        if let Some(workspace) = workspace {
            let cog = cx.new(|_| cog::Cog::new(workspace.clone()));
            items.insert(Spot::Cog, cog.into());
            let place = cx.new(|cx| place::PlaceButton::new(workspace.clone(), window, cx));
            items.insert(Spot::Place, place.into());
        }
        Self { items }
    }

    fn row(&self, spots: &[Spot], cx: &App) -> impl IntoElement + use<> {
        let items = spots
            .iter()
            .filter_map(|spot| self.items.get(spot).cloned());
        h_flex().flex_row_dir(cx).min_w_0().gap_2().children(items)
    }

    /// Draws the contents of the bar at the top. The middle stays in the middle while there
    /// is room.
    pub(crate) fn top(&self, cx: &App) -> impl IntoElement + use<> {
        h_flex()
            .id("top-bar")
            .role(Role::Toolbar)
            .flex_row_dir(cx)
            .size_full()
            .gap_2()
            .text_normal()
            .child(
                // Without a least width of zero, so it pushes the middle aside and never lies under it.
                div()
                    .flex_1()
                    .child(self.row(&[Spot::Home, Spot::Projects, Spot::Place, Spot::Edit], cx)),
            )
            .child(self.row(&[Spot::Game], cx))
            .child(
                h_flex()
                    .flex_row_dir(cx)
                    .flex_1()
                    .justify_flex_end()
                    .child(self.row(&[Spot::Find, Spot::Project, Spot::Cog], cx)),
            )
    }

    /// Draws the bar at the bottom, or nothing while no feature has something for it. In a
    /// narrow window the end stays whole, because it says what is wrong.
    pub(crate) fn bottom(&self, cx: &App) -> Option<impl IntoElement + use<>> {
        const END: [Spot; 5] = [
            Spot::Update,
            Spot::Errors,
            Spot::Warnings,
            Spot::Branch,
            Spot::Connections,
        ];
        self.items.keys().any(|spot| *spot >= Spot::Work).then(|| {
            // The two ends of the bar of GPUI Kit both get smaller, so these stand in its middle.
            let start = self.row(&[Spot::Work, Spot::State, Spot::Saving], cx);
            StatusBar::new()
                .flex_shrink_0()
                .h(bottom_bar_height(cx))
                .text_small()
                .bg(cx.theme().status_bar)
                .child(div().flex_1().min_w_0().overflow_hidden().child(start))
                .child(div().flex_shrink_0().child(self.row(&END, cx)))
        })
    }
}
