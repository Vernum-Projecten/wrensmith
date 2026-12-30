// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The panels of one main window: where they are, and how a person changes that.
//!
//! The dock of GPUI Kit holds them. This part gives it the panels of the app, keeps room for
//! the middle, and saves the layout. A command changes what the person wants, and
//! [`Workspace::arrange`] then brings the window in line with it.

mod arrange;
mod commands;
mod skin;
mod slot;
mod slots;
pub(crate) mod start;
#[cfg(test)]
mod tests;
mod tree;

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::component::Theme;
use gpui_kit::component::dock::{DockArea, DockAreaState, DockEvent, DockSkin, PanelStyle};
use gpui_kit::{
    App, AppContext, Context, Entity, IntoElement, Pixels, Render, SharedString, Subscription,
    Task, Window,
};
use wrensmith_project::layout::{Layout, LayoutOwner};

use crate::layouts::fit::{Fitted, Sides, Wanted};
use crate::layouts::{self, Known, shape};
use crate::panels::{Content, PanelKind, Side};
use skin::Skin;
use slots::Slots;

pub(crate) use commands::handle;

/// How long the panels stay as they are before the layout is saved.
const QUIET: Duration = Duration::from_millis(500);

/// The panels of one window.
pub(crate) struct Workspace {
    owner: LayoutOwner,
    /// The layout that the person chose, or nothing for the one of the app.
    name: Option<SharedString>,
    area: Entity<DockArea>,
    slots: Slots,
    /// The height of the tabs of the closed bottom.
    strip: Rc<Cell<Pixels>>,
    /// What the person wants of the sides, also when there is no room for it.
    sides: Sides,
    /// What the window has now. A difference comes from the mouse.
    applied: Option<Fitted>,
    /// What the file has.
    saved: Option<Layout>,
    /// Waits until nothing changes.
    quiet: Option<Task<()>>,
    _subscriptions: [Subscription; 4],
}

impl Workspace {
    /// Returns where the panels are in the window.
    #[cfg(test)]
    pub(crate) fn bounds(&self, cx: &App) -> gpui_kit::Bounds<Pixels> {
        self.area.read(cx).bounds()
    }

    /// Builds the panels where they were the last time.
    pub(crate) fn new(
        kinds: Vec<PanelKind>,
        owner: LayoutOwner,
        known: Known,
        start: Content,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (name, state) = known.unwrap_or_else(|| (None, DockAreaState::default()));
        let slots = Slots::new(kinds, start, cx.weak_entity());
        let strip = Rc::new(Cell::new(Pixels::ZERO));
        let mut look = None;
        let area = cx.new(|cx| {
            let kit = DockSkin::new(cx);
            look = Some(Rc::clone(&kit));
            let skin = Skin {
                kit,
                slots: slots.clone(),
                strip: Rc::clone(&strip),
            };
            DockArea::new("panels", Some(shape::VERSION), window, cx).with_renderer(Rc::new(skin))
        });
        if let Some(kit) = look {
            // The menu, the palette and the layout button open and close a side, and the
            // keyboard reaches them. It does not reach the buttons of GPUI Kit for this.
            kit.set_panel_style(PanelStyle::TabBar, cx);
            kit.set_toggle_button_visible(false, cx);
        }
        let mut this = Self {
            owner,
            name: name.map(SharedString::from),
            sides: wanted(&DockAreaState::default()),
            applied: None,
            saved: None,
            quiet: None,
            _subscriptions: [
                cx.subscribe_in(&area, window, |_, _, event: &DockEvent, window, cx| {
                    if matches!(event, DockEvent::LayoutChanged) {
                        cx.defer_in(window, Self::settle);
                    }
                }),
                cx.observe_window_bounds(window, Self::settle),
                cx.observe_global_in::<Theme>(window, Self::settle),
                cx.observe_window_activation(window, |this, window, cx| this.mark(window, cx)),
            ],
            area,
            slots,
            strip,
        };
        this.load(state, window, cx);
        this.saved = this.layout(cx);
        let follows = cx.weak_entity();
        layouts::follow(follows, cx);
        cx.on_release(Self::save_now).detach();
        this
    }

    /// Returns the name of the layout, or nothing for the one of the app.
    pub(crate) fn name(&self) -> Option<&SharedString> {
        self.name.as_ref()
    }

    /// Puts every panel where the layout says.
    fn load(&mut self, state: DockAreaState, window: &mut Window, cx: &mut Context<Self>) {
        let state = shape::complete(state, self.slots.kinds());
        self.sides = wanted(&state);
        self.applied = None;
        let loaded = self
            .area
            .update(cx, |area, cx| area.load(state, window, cx));
        if let Err(error) = loaded {
            tracing::error!(%error, "a layout was not used");
        }
        self.arrange(window, cx);
    }

    /// Returns the layout as the files keep it: with the sizes that the person wants.
    fn state(&self, cx: &App) -> DockAreaState {
        let mut state = self.area.read(cx).dump(cx);
        for side in Side::ALL {
            if let Some(wanted) = self.sides.get(side) {
                shape::set_dock(&mut state, side, wanted.size, wanted.is_open);
            }
        }
        shape::to_keep(state)
    }

    fn layout(&self, cx: &App) -> Option<Layout> {
        Some(Layout {
            name: self.name.as_ref().map(ToString::to_string),
            panels: layouts::write(&self.state(cx))?,
        })
    }

    /// Saves the layout when the person stops changing it.
    fn save_soon(&mut self, cx: &mut Context<Self>) {
        self.quiet = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(QUIET).await;
            // Fails when the window closed, and that saved the layout already.
            drop(this.update(cx, |this, cx| this.save_now(cx)));
        }));
    }

    /// Saves the layout when it is new.
    pub(crate) fn save_now(&mut self, cx: &mut App) {
        let layout = self.layout(cx);
        if layout == self.saved {
            return;
        }
        if let Some(layout) = &layout {
            layouts::save(self.owner.clone(), layout.clone(), cx);
        }
        self.saved = layout;
    }
}

/// Reads from a layout what the person wants of the sides.
fn wanted(state: &DockAreaState) -> Sides {
    let of = |side| {
        shape::dock(state, side).map_or_else(
            || Wanted {
                size: shape::usual_size(side),
                is_open: true,
            },
            |dock| Wanted {
                size: dock.size(),
                is_open: dock.open(),
            },
        )
    };
    Sides {
        left: of(Side::Left),
        right: of(Side::Right),
        bottom: of(Side::Bottom),
        first: Side::Right,
        bottom_first: false,
    }
}

impl Render for Workspace {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.area.clone()
    }
}
