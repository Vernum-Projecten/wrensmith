// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The kinds of panels that the main window can show.
//!
//! The feature that fills a panel adds it with [`add`] when the app starts, so there is never
//! a tab without something behind it. The panel then has its place in every layout, its item
//! in the View menu and its line in the command palette. The first one also brings the
//! commands that move panels and the layouts, which would do nothing without it.

mod commands;
pub(crate) mod documents;
#[cfg(test)]
pub(crate) mod tests;

use std::rc::Rc;

use gpui_kit::component::dock::DockPlacement;
use gpui_kit::{
    Action, AnyView, App, AppContext, Context, Entity, FocusHandle, Focusable, Global, Render,
    Window,
};

use crate::language::Text;
use crate::layouts;
use crate::menus::{self, MenuName};
use crate::project::Project;
use crate::projects;
use documents::SetSeen;

pub(crate) use commands::why_not;
pub(crate) use commands::{
    CloseTab, FillWindow, FocusNext, FocusPrevious, Hide, MoveDown, MoveLeft, MoveRight,
    MoveToMiddle, Narrower, NextTab, PreviousTab, Shorter, Taller, Toggle, ToggleBottom,
    ToggleLeftSide, ToggleRightSide, Wider,
};

/// The group of the View menu that holds the panels.
const PANELS: u16 = 20;
/// The group of the View menu that holds the three sides.
const SIDES: u16 = 30;

/// A part of the main window that holds panels.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Side {
    /// Where the line starts, which is the right for Arabic and Hebrew.
    Left,
    /// Between the others, for what a person works on.
    Middle,
    /// Below the middle.
    Bottom,
    /// Where the line ends.
    Right,
}

impl Side {
    /// The order in which a person goes through them.
    pub(crate) const ALL: [Self; 4] = [Self::Left, Self::Middle, Self::Bottom, Self::Right];

    /// Returns the action that opens and closes it. The middle is always open.
    pub(crate) fn toggle(self) -> Option<Box<dyn Action>> {
        match self {
            Self::Left => Some(Box::new(ToggleLeftSide)),
            Self::Middle => None,
            Self::Bottom => Some(Box::new(ToggleBottom)),
            Self::Right => Some(Box::new(ToggleRightSide)),
        }
    }

    pub(crate) fn placement(self) -> DockPlacement {
        match self {
            Self::Left => DockPlacement::Left,
            Self::Middle => DockPlacement::Center,
            Self::Bottom => DockPlacement::Bottom,
            Self::Right => DockPlacement::Right,
        }
    }
}

/// What a panel shows, and where the keyboard goes in it.
#[derive(Clone, Debug)]
pub(crate) struct Content {
    pub(crate) view: AnyView,
    pub(crate) focus: FocusHandle,
}

impl Content {
    pub(crate) fn new<V: Render + Focusable>(view: Entity<V>, cx: &App) -> Self {
        Self {
            focus: view.focus_handle(cx),
            view: view.into(),
        }
    }
}

type Build = Rc<dyn Fn(&mut Window, &mut App) -> Option<Content>>;

/// One kind of panel. Each window has it at most once.
#[derive(Clone)]
pub struct PanelKind {
    name: &'static str,
    title: Text,
    side: Side,
    order: u16,
    is_shown_first: bool,
    /// Hears whether the panel is the one that a person sees, each time when that changes.
    hears: Option<SetSeen>,
    build: Build,
}

impl std::fmt::Debug for PanelKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PanelKind")
            .field("name", &self.name)
            .field("side", &self.side)
            .field("order", &self.order)
            .finish_non_exhaustive()
    }
}

impl PanelKind {
    /// Describes a panel.
    ///
    /// `name` stands in the files of people, so it never changes. `side` is where the panel
    /// is until someone moves it, and `order` is its place among the panels there, with room
    /// for later ones. Each window builds its own view, which tracks its own focus.
    pub fn new<V: Render + Focusable>(
        name: &'static str,
        title: Text,
        side: Side,
        order: u16,
        build: impl Fn(&mut Window, &mut Context<V>) -> V + 'static,
    ) -> Self {
        Self {
            name,
            title,
            side,
            order,
            is_shown_first: true,
            hears: None,
            build: Rc::new(move |window, cx| {
                let view = cx.new(|cx| build(window, cx));
                Some(Content::new(view, cx))
            }),
        }
    }

    /// Describes a panel about the project of its window.
    pub(crate) fn of_project<V: Render + Focusable>(
        name: &'static str,
        title: Text,
        side: Side,
        order: u16,
        build: impl Fn(Entity<Project>, &mut Window, &mut Context<V>) -> V + 'static,
    ) -> Self {
        Self {
            name,
            title,
            side,
            order,
            is_shown_first: true,
            hears: None,
            build: Rc::new(move |window, cx| {
                let project = projects::of_window(window, cx)?;
                let view = cx.new(|cx| build(project, window, cx));
                Some(Content::new(view, cx))
            }),
        }
    }

    /// Tells somebody whether a person sees the panel, each time when that changes.
    #[must_use]
    pub(crate) fn heard_by(self, hears: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        Self {
            hears: Some(Rc::new(hears)),
            ..self
        }
    }

    pub(crate) fn hears(&self) -> Option<SetSeen> {
        self.hears.clone()
    }

    /// Leaves the panel out until a person turns it on in the View menu.
    #[must_use]
    pub fn hidden_at_first(self) -> Self {
        Self {
            is_shown_first: false,
            ..self
        }
    }

    pub(crate) fn name(&self) -> &'static str {
        self.name
    }

    pub(crate) fn title(&self) -> Text {
        self.title
    }

    pub(crate) fn side(&self) -> Side {
        self.side
    }

    pub(crate) fn is_shown_first(&self) -> bool {
        self.is_shown_first
    }

    pub(crate) fn build(&self, window: &mut Window, cx: &mut App) -> Option<Content> {
        (self.build)(window, cx)
    }
}

#[derive(Default)]
struct Kinds(Vec<PanelKind>);

impl Global for Kinds {}

/// Adds a panel to every main window that opens from now on.
///
/// Call it when the app starts, after [`start`](crate::start). A second panel with the same
/// name is left out.
pub fn add(kind: PanelKind, cx: &mut App) {
    let kinds = &mut cx.default_global::<Kinds>().0;
    if kinds.iter().any(|known| known.name == kind.name) {
        tracing::error!(panel = kind.name, "there are two panels with this name");
        return;
    }
    let is_first = kinds.is_empty();
    kinds.push(kind);
    kinds.sort_by_key(|kind| (kind.side, kind.order));
    let kinds = kinds.clone();
    menus::add(cx, |menus| {
        if is_first {
            commands::add_items(menus);
            layouts::add_items(menus);
        }
        menus.clear(MenuName::View, PANELS);
        commands::add_panels(menus, &kinds);
    });
    if is_first {
        layouts::list(cx);
    }
}

/// Returns every kind of panel in the order of their places.
pub(crate) fn kinds(cx: &App) -> Vec<PanelKind> {
    let kinds = cx.try_global::<Kinds>();
    kinds.map_or_default(|kinds| kinds.0.clone())
}
