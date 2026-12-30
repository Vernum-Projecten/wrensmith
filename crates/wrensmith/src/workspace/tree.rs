// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Questions about where the panels are.

use gpui_kit::component::dock::{DockState, NodeId, PaneNode, PaneRef, PanelId, PanelState};
use gpui_kit::{Along, App, Axis, Entity, Pixels, Size, Window};

use super::Workspace;
use super::slot::Slot;
use super::slots::id;
use crate::layouts::shape;
use crate::panels::Side;

/// Panels that share one place, of which one is on the screen.
pub(super) struct Group {
    /// The panels that are not hidden, in the order of their tabs.
    pub(super) panels: Vec<Entity<Slot>>,
    pub(super) front: Entity<Slot>,
}

/// What can be done with a panel now.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) struct Abilities {
    pub(super) side: Option<Side>,
    /// There are other tabs beside it.
    pub(super) has_neighbours: bool,
    /// Whether an edge can move sideways, and whether one can move up and down.
    pub(super) can_change: (bool, bool),
    /// Its group fills the window.
    pub(super) is_filling: bool,
}

/// A split around a panel, along one axis.
pub(super) struct Split {
    pub(super) node: NodeId,
    /// The part that holds the panel.
    pub(super) own: usize,
    /// The part beside it that gives or takes the room.
    pub(super) other: usize,
}

/// The sizes of the parts of a split.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Sizes {
    pub(super) node: NodeId,
    /// As GPUI Kit remembers them. Together they fill the split, with the hidden parts too.
    pub(super) wanted: Vec<Pixels>,
    /// As they are on the screen, or nothing for a hidden part.
    pub(super) seen: Vec<Option<Pixels>>,
}

/// GPUI Kit gives the room of the hidden parts to the last one that is there.
fn seen(wanted: &[Pixels], is_drawn: &[bool], whole: Pixels) -> Vec<Option<Pixels>> {
    let parts = wanted.iter().zip(is_drawn);
    let mut seen: Vec<_> = parts
        .map(|(size, is_drawn)| is_drawn.then_some(*size))
        .collect();
    let free = whole - seen.iter().flatten().copied().sum();
    if let Some(last) = seen.iter_mut().flatten().last() {
        *last += free;
    }
    seen
}

impl Workspace {
    /// Returns the side where a panel is, also when it is hidden.
    pub(super) fn side_of(&self, name: &str, cx: &App) -> Option<Side> {
        let id = id(&self.slots.get(name)?);
        Side::ALL
            .into_iter()
            .find(|side| self.node_in(*side, id, cx).is_some())
    }

    fn node_in(&self, side: Side, panel: PanelId, cx: &App) -> Option<NodeId> {
        let tree = self.area.read(cx).layout(side.placement())?;
        tree.find_panel_node(panel)
    }

    pub(super) fn node_of(&self, name: &str, cx: &App) -> Option<NodeId> {
        let side = self.side_of(name, cx)?;
        self.node_in(side, id(&self.slots.get(name)?), cx)
    }

    pub(super) fn is_shown(&self, panel: PanelId, cx: &App) -> bool {
        let slot = self.slots.find(panel);
        slot.is_some_and(|slot| slot.read(cx).is_shown())
    }

    /// Whether the person sees anything of theirs on this side when it is open.
    pub(super) fn has_panels(&self, side: Side, cx: &App) -> bool {
        let tree = self.area.read(cx).layout(side.placement());
        tree.is_some_and(|tree| tree.panels().any(|panel| self.is_shown(panel, cx)))
    }

    /// Whether this side has room and is open.
    pub(super) fn is_open(&self, side: Side, cx: &App) -> bool {
        side == Side::Middle || self.area.read(cx).is_dock_open(side.placement())
    }

    pub(super) fn is_filling(&self, cx: &App) -> bool {
        self.area.read(cx).is_zoomed()
    }

    fn group(&self, node: &PaneNode, cx: &App) -> Option<Group> {
        let PaneRef::Tabs { panels, active_ix } = node.kind() else {
            return None;
        };
        let shown = |panel: &PanelId| {
            let slot = self.slots.find(*panel)?;
            slot.read(cx).is_shown().then_some(slot)
        };
        let front = panels.get(active_ix).and_then(shown);
        let panels: Vec<_> = panels.iter().filter_map(shown).collect();
        Some(Group {
            front: front.or_else(|| panels.first().cloned())?,
            panels,
        })
    }

    /// Returns the groups of tabs on the screen, in the order in which a person goes through
    /// them.
    pub(super) fn groups(&self, cx: &App) -> Vec<Group> {
        let area = self.area.read(cx);
        let filling = area.zoomed_group();
        let mut groups = Vec::new();
        for side in Side::ALL {
            // A closed side is behind the panel that fills the window, and so is every other.
            if filling.is_none() && !self.is_open(side, cx) {
                continue;
            }
            if let Some(tree) = area.layout(side.placement()) {
                tree.root().walk(&mut |node| {
                    if filling.is_none_or(|filling| filling == node.id()) {
                        groups.extend(self.group(node, cx));
                    }
                });
            }
        }
        groups
    }

    /// Returns the group that a panel is in, when it is not hidden.
    pub(super) fn group_of(&self, name: &str, cx: &App) -> Option<Group> {
        let slot = self.slots.get(name)?;
        let node = self.node_of(name, cx)?;
        let tree = self
            .area
            .read(cx)
            .layout(self.side_of(name, cx)?.placement())?;
        let group = self.group(tree.find_node(node)?, cx)?;
        group.panels.contains(&slot).then_some(group)
    }

    /// Whether a person sees this panel now, and no other tab is in front of it.
    pub(super) fn is_on_screen(&self, name: &str, cx: &App) -> bool {
        let slot = self.slots.get(name);
        self.groups(cx)
            .iter()
            .any(|group| Some(&group.front) == slot.as_ref())
    }

    /// Finds the innermost split along `axis` in which the panel has another part beside it.
    pub(super) fn split_around(&self, name: &str, axis: Axis, cx: &App) -> Option<Split> {
        let panel = id(&self.slots.get(name)?);
        let side = self.side_of(name, cx)?;
        let mut node = self.area.read(cx).layout(side.placement())?.root();
        let mut found = None;
        while let PaneRef::Split {
            axis: along,
            children,
            ..
        } = node.kind()
        {
            let own = children.iter().position(|child| holds(child, panel))?;
            let is_drawn = |index: &usize| {
                let child = children.get(*index);
                child.is_some_and(|child| self.is_drawn(child, cx))
            };
            let after = (own + 1..children.len()).find(is_drawn);
            let other = after.or_else(|| (0..own).rev().find(is_drawn));
            if along == axis
                && let Some(other) = other
            {
                found = Some(Split {
                    node: node.id(),
                    own,
                    other,
                });
            }
            node = children.get(own)?;
        }
        found
    }

    fn is_drawn(&self, node: &PaneNode, cx: &App) -> bool {
        let mut is_drawn = false;
        node.walk(&mut |node| {
            if let PaneRef::Tabs { panels, .. } = node.kind() {
                is_drawn |= panels.iter().any(|panel| self.is_shown(*panel, cx));
            }
        });
        is_drawn
    }

    /// Returns every split of a side with the sizes of its parts in this window.
    ///
    /// A layout from a file has shares, and GPUI Kit takes them for pixels.
    pub(super) fn splits(&self, side: Side, cx: &App) -> Vec<Sizes> {
        let area = self.area.read(cx);
        let state = area.dump(cx);
        let state = match side {
            Side::Middle => Some(&state.center),
            Side::Left | Side::Right | Side::Bottom => {
                shape::dock(&state, side).map(DockState::panel)
            }
        };
        let mut found = Vec::new();
        if let (Some(tree), Some(state), Some(size)) =
            (area.layout(side.placement()), state, self.extent(side))
        {
            self.measure(tree.root(), state, size, &mut found, cx);
        }
        found
    }

    /// `state` is the layout of the same moment, which has the same form as the tree.
    fn measure(
        &self,
        node: &PaneNode,
        state: &PanelState,
        size: Size<Pixels>,
        found: &mut Vec<Sizes>,
        cx: &App,
    ) {
        let (PaneRef::Split { axis, children, .. }, Some(sizes)) =
            (node.kind(), state.info.sizes())
        else {
            return;
        };
        let all: Pixels = sizes.iter().copied().sum();
        if all <= Pixels::ZERO {
            return;
        }
        let whole = size.along(axis);
        let wanted: Vec<_> = sizes.iter().map(|size| *size * (whole / all)).collect();
        let is_drawn = children.iter().map(|child| self.is_drawn(child, cx));
        let seen = seen(&wanted, &is_drawn.collect::<Vec<_>>(), whole);
        let parts = children.iter().zip(&state.children);
        for ((child, state), (wanted, seen)) in parts.zip(wanted.iter().zip(&seen)) {
            let size = size.apply_along(axis, |_| seen.unwrap_or(*wanted));
            self.measure(child, state, size, found, cx);
        }
        found.push(Sizes {
            node: node.id(),
            wanted,
            seen,
        });
    }

    pub(super) fn abilities(&self, name: &str, cx: &App) -> Abilities {
        let side = self.side_of(name, cx);
        let group = self.group_of(name, cx);
        // A panel that fills the window has no edge to move.
        let can = |axis, sides: &[Side]| {
            let has_edge = side.is_some_and(|side| sides.contains(&side));
            !self.is_filling(cx) && (has_edge || self.split_around(name, axis, cx).is_some())
        };
        Abilities {
            side,
            has_neighbours: group.is_some_and(|group| group.panels.len() > 1),
            can_change: (
                can(Axis::Horizontal, &[Side::Left, Side::Right]),
                can(Axis::Vertical, &[Side::Bottom]),
            ),
            is_filling: self.is_filling(cx),
        }
    }
}

/// Returns the group that has the focus.
pub(super) fn focused(groups: &[Group], window: &Window, cx: &App) -> Option<usize> {
    groups
        .iter()
        .position(|group| group.front.read(cx).has_focus(window, cx))
}

fn holds(node: &PaneNode, panel: PanelId) -> bool {
    let mut holds = false;
    node.walk(&mut |node| {
        if let PaneRef::Tabs { panels, .. } = node.kind() {
            holds |= panels.contains(&panel);
        }
    });
    holds
}
