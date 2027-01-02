// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Questions about where the panels are.

use gpui_kit::component::dock::{NodeId, PaneNode, PaneRef, PanelId};
use gpui_kit::{App, Axis, Entity, FocusHandle, SharedString, Window};

use super::Workspace;
use super::slot::Slot;
use super::slots::id;
use crate::panels::{PanelKind, Side};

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
    /// It has a title in place of a tab, because a bar has an icon for it. Files beside it need their tabs.
    pub(super) has_title: bool,
}

/// A split around a panel, along one axis.
pub(super) struct Split {
    pub(super) node: NodeId,
    /// The part that holds the panel.
    pub(super) own: usize,
    /// The part beside it that gives or takes the room.
    pub(super) other: usize,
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

    /// Returns the panel at the bottom or the right in which the person works, or nothing when they work in the
    /// place. A menu, a bar or a question changes nothing about that.
    pub(crate) fn works_in(&mut self, window: &Window, cx: &App) -> Option<SharedString> {
        let slots = self.slots.all();
        let mut slots = slots.iter().map(|slot| slot.read(cx));
        if let Some(slot) = slots.find(|slot| slot.has_focus(window, cx)) {
            let name = slot.name();
            let side = self.side_of(&name, cx);
            // A file belongs to the place, also when a person moved its tab to another side.
            let is_panel = matches!(side, Some(Side::Bottom | Side::Right)) && !slot.is_document();
            self.works_in = is_panel.then_some(name);
        } else if self.start.focus.contains_focused(window, cx) {
            self.works_in = None;
        }
        let name = self.works_in.as_ref();
        if name.is_some_and(|name| !self.is_on_screen(name, cx)) {
            self.works_in = None;
        }
        self.works_in.clone()
    }

    /// Returns the kinds of panels at a side, and whether the person sees each of them.
    pub(crate) fn panels_at(&self, side: Side, cx: &App) -> Vec<(PanelKind, bool)> {
        let kinds = self.slots.kinds().iter();
        let there = kinds.filter(|kind| self.side_of(kind.name(), cx) == Some(side));
        there
            .map(|kind| (kind.clone(), self.is_on_screen(kind.name(), cx)))
            .collect()
    }

    /// Returns the focus of the first place in the bar at the left.
    pub(crate) fn bar(&self) -> &FocusHandle {
        &self.bar
    }

    /// Returns the focus of the icon of a panel in a bar.
    pub(crate) fn icon(&mut self, panel: &SharedString, cx: &App) -> FocusHandle {
        let icon = self.icons.entry(panel.clone());
        icon.or_insert_with(|| cx.focus_handle()).clone()
    }

    /// Whether a side has the tab of a file.
    pub(super) fn has_document(&self, side: Side, cx: &App) -> bool {
        let tree = self.area.read(cx).layout(side.placement());
        tree.is_some_and(|tree| {
            let mut slots = tree.panels().filter_map(|panel| self.slots.find(panel));
            slots.any(|slot| slot.read(cx).is_document())
        })
    }

    /// Whether the person wants to see a panel. There can be no room for it.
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
            slot.read(cx).is_there().then_some(slot)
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

    pub(super) fn is_drawn(&self, node: &PaneNode, cx: &App) -> bool {
        let mut is_drawn = false;
        node.walk(&mut |node| {
            if let PaneRef::Tabs { panels, .. } = node.kind() {
                is_drawn |= panels.iter().any(|panel| {
                    let slot = self.slots.find(*panel);
                    slot.is_some_and(|slot| slot.read(cx).is_there())
                });
            }
        });
        is_drawn
    }

    pub(super) fn abilities(&self, name: &str, cx: &App) -> Abilities {
        let side = self.side_of(name, cx);
        let group = self.group_of(name, cx);
        // A panel that fills the window has no edge to move.
        let can = |axis, sides: &[Side]| {
            let has_edge = side.is_some_and(|side| sides.contains(&side));
            !self.is_filling(cx) && (has_edge || self.split_around(name, axis, cx).is_some())
        };
        let files = group.iter().flat_map(|group| &group.panels);
        let has_file = files.into_iter().any(|slot| slot.read(cx).is_document());
        Abilities {
            side,
            has_title: matches!(side, Some(Side::Bottom | Side::Right)) && !has_file,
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

pub(super) fn holds(node: &PaneNode, panel: PanelId) -> bool {
    let mut holds = false;
    node.walk(&mut |node| {
        if let PaneRef::Tabs { panels, .. } = node.kind() {
            holds |= panels.contains(&panel);
        }
    });
    holds
}
