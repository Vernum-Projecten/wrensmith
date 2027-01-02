// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The panels of one main window: where they are, and how a person changes that.
//!
//! The dock of GPUI Kit holds them. This part gives it the panels of the app, keeps room for
//! the middle, and saves the layout. A command changes what the person wants, and
//! [`Workspace::arrange`] then brings the window in line with it.

mod arrange;
mod carry;
mod commands;
mod heads;
mod parts;
mod skin;
mod slot;
mod slots;
pub(crate) mod start;
#[cfg(test)]
mod tests;
mod tree;

use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::component::Theme;
use gpui_kit::component::dock::{DockArea, DockEvent, DockSkin, NodeId, PanelId, PanelStyle};
use gpui_kit::{
    App, AppContext, Context, Entity, FocusHandle, Pixels, SharedString, Subscription, Task, Window,
};
use wrensmith_project::layout::{Layout, LayoutOwner};

use crate::layouts::fit::{Fitted, Room, Sides, Wanted};
use crate::layouts::shape::{self, Arrangement};
use crate::layouts::{self, Known};
use crate::panels::{BottomPlace, Content, PanelKind, Side};
use crate::preferences::Preferences;
use crate::{bars, theme};
use parts::Splits;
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
    /// Stands in the middle when no panel does.
    start: Content,
    /// What the person wants of the sides, also when there is no room for it.
    sides: Sides,
    /// What the bottom stands below.
    bottom_place: BottomPlace,
    /// What the window has now. A difference comes from the mouse.
    applied: Option<Fitted>,
    /// What the panels share.
    room: Option<Room>,
    splits: Splits,
    /// How large each split was when the window was drawn.
    drawn: HashMap<NodeId, Pixels>,
    /// The tabs in which each panel was. A difference comes from the mouse.
    homes: Vec<(PanelId, NodeId)>,
    /// One group of panels fills the window.
    is_filled: bool,
    /// The panel at the bottom or the right where the person worked last, or nothing for the place.
    works_in: Option<SharedString>,
    /// The first place in the bar at the left.
    bar: FocusHandle,
    /// The icons of the panels in both bars, by the names of the panels.
    icons: HashMap<SharedString, FocusHandle>,
    /// Whether the window has room for the bars at the sides. A button at the top has all of it when not.
    has_bars: bool,
    /// How wide the bars at the sides were.
    bars: Pixels,
    /// A person carries a panel through the window.
    drags: bool,
    /// What the file has.
    saved: Option<Layout>,
    /// Waits until nothing changes.
    quiet: Option<Task<()>>,
    _tabs: Option<Subscription>,
    _subscriptions: [Subscription; 6],
}

impl Workspace {
    /// Returns where the panels are in the window.
    pub(crate) fn bounds(&self, cx: &App) -> gpui_kit::Bounds<Pixels> {
        self.area.read(cx).bounds()
    }

    pub(crate) const fn has_bars(&self) -> bool {
        self.has_bars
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
        let (known_name, state) = known.unwrap_or_default();
        // A layout can be deleted while another project is open.
        let name = known_name
            .clone()
            .filter(|name| !layouts::is_deleted(name, cx));
        let is_forgotten = name != known_name;
        let slots = Slots::new(kinds, cx.weak_entity());
        let mut look = None;
        let mut tabs = None;
        let area = cx.new(|cx| {
            let kit = DockSkin::new(cx);
            look = Some(Rc::clone(&kit));
            let skin = Skin {
                kit,
                slots: slots.clone(),
            };
            DockArea::new("panels", Some(shape::VERSION), window, cx).with_renderer(Rc::new(skin))
        });
        if let Some(kit) = look {
            // The menu, the palette and the bars open and close a side, and the
            // keyboard reaches them. It does not reach the buttons of GPUI Kit for this.
            kit.set_panel_style(PanelStyle::TabBar, cx);
            kit.set_toggle_button_visible(false, cx);
            kit.set_tab_variant(theme::tab_variant(cx), cx);
            tabs = Some(cx.observe_global::<Theme>(move |_, cx| {
                kit.set_tab_variant(theme::tab_variant(cx), cx);
            }));
        }
        let mut this = Self {
            owner,
            name: name.map(SharedString::from),
            sides: wanted(&Arrangement::default()),
            bottom_place: BottomPlace::default(),
            applied: None,
            room: None,
            splits: Splits::new(),
            drawn: HashMap::new(),
            homes: Vec::new(),
            is_filled: false,
            works_in: None,
            bar: cx.focus_handle(),
            icons: HashMap::new(),
            has_bars: true,
            bars: bars::sides::width(cx),
            drags: false,
            saved: None,
            quiet: None,
            _tabs: tabs,
            _subscriptions: [
                cx.subscribe_in(&area, window, |_, _, event: &DockEvent, window, cx| {
                    if matches!(event, DockEvent::LayoutChanged) {
                        cx.defer_in(window, Self::settle);
                    }
                }),
                // GPUI Kit has an action and a button of its own that let a group fill the window.
                cx.observe_in(&area, window, |this, area, window, cx| {
                    if area.read(cx).is_zoomed() != this.is_filled {
                        this.arrange(window, cx);
                    }
                }),
                cx.observe_window_bounds(window, Self::settle),
                cx.observe_global_in::<Theme>(window, Self::settle),
                cx.observe_global_in::<Preferences>(window, |this, window, cx| {
                    let bars = bars::sides::width(cx);
                    if this.bars != bars {
                        this.bars = bars;
                        this.settle(window, cx);
                    }
                }),
                cx.observe_window_activation(window, |this, window, cx| this.mark(window, cx)),
            ],
            area,
            slots,
            start,
        };
        // We draw the empty middle ourselves.
        this.area
            .update(cx, |area, cx| area.set_center_emptiable(true, window, cx));
        this.load(state, window, cx);
        // The file still has the name that is gone.
        this.saved = this.layout(cx).filter(|_| !is_forgotten);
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
    fn load(&mut self, mut state: Arrangement, window: &mut Window, cx: &mut Context<Self>) {
        let open = self.slots.documents(cx);
        state.panels = shape::complete(state.panels, self.slots.kinds(), &open);
        self.sides = wanted(&state);
        self.bottom_place = state.bottom_place;
        self.applied = None;
        let loaded = self
            .area
            .update(cx, |area, cx| area.load(state.panels, window, cx));
        if let Err(error) = loaded {
            tracing::error!(%error, "a layout was not used");
        }
        self.read_splits(cx);
        self.arrange(window, cx);
    }

    /// Returns the layout as the files keep it: with the sizes that the person wants.
    fn state(&self, cx: &App) -> Arrangement {
        let mut state = self.area.read(cx).dump(cx);
        self.write_splits(&mut state, cx);
        for side in Side::ALL {
            if let Some(wanted) = self.sides.get(side) {
                shape::set_dock(&mut state, side, wanted.size, wanted.is_open);
            }
        }
        Arrangement {
            panels: shape::to_keep(state),
            left_first: self.sides.first == Side::Left,
            bottom_first: self.sides.bottom_first,
            bottom_place: self.bottom_place,
        }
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

    /// Gives the layout to the files when it is new. They try again when they cannot write it.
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
fn wanted(state: &Arrangement) -> Sides {
    let of = |side| {
        shape::dock(&state.panels, side).map_or_else(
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
        first: if state.left_first {
            Side::Left
        } else {
            Side::Right
        },
        bottom_first: state.bottom_first,
    }
}
