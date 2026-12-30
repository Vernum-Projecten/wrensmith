// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The parts of a split, and how much of it each one gets.
//!
//! The window remembers a share for every part, also for one that nobody sees. The parts on the
//! screen divide the place by their shares. So the sizes follow from the layout and the window
//! alone, and it does not matter in which order a person came there.
//!
//! GPUI Kit draws the parts, and a person drags the edges between them. What it has is compared
//! with what it got from us, and a difference is a new wish of the person.

use std::collections::HashMap;

use gpui_kit::component::dock::{
    DockAreaState, InsertTarget, NodeId, PaneNode, PaneRef, PanelId, PanelInfo, PanelState,
};
use gpui_kit::{Along, App, Axis, Context, Pixels, Size, Window};

use super::Workspace;
use super::slots::id;
use super::tree::holds;
use crate::layouts::shape::{self, pixels};
use crate::panels::Side;

/// A part never gets smaller than this, because GPUI Kit does not allow it.
pub(super) const LEAST: f32 = 100.;

/// Sizes closer than this are the same. GPUI Kit rounds what it measures.
const SAME: f32 = 1.;

/// The hidden parts of a split never keep more of it than this together.
const MOST_HIDDEN: f32 = 0.9;

/// One split, in the order of its parts.
#[derive(Clone, Debug, Default)]
pub(super) struct Parts {
    nodes: Vec<NodeId>,
    /// Together they are 1.
    shares: Vec<f32>,
    /// What GPUI Kit has from us.
    given: Vec<Pixels>,
    /// The size of each part on the screen, or nothing for a part that is not there.
    seen: Vec<Option<Pixels>>,
}

impl Parts {
    /// Returns the sizes for GPUI Kit when room moves between two parts, or nothing when there
    /// is none to move.
    pub(super) fn divide(&self, own: usize, other: usize, step: Pixels) -> Option<Vec<Pixels>> {
        let least = pixels(LEAST);
        let (now, beside) = ((*self.seen.get(own)?)?, (*self.seen.get(other)?)?);
        let step = if step > Pixels::ZERO {
            step.min((beside - least).max(Pixels::ZERO))
        } else {
            step.max((least - now).min(Pixels::ZERO))
        };
        let mut sizes = self.given.clone();
        *sizes.get_mut(own)? = now + step;
        *sizes.get_mut(other)? = beside - step;
        (step != Pixels::ZERO).then_some(sizes)
    }
}

/// Every split of a window.
pub(super) type Splits = HashMap<NodeId, Parts>;

/// Divides `whole` by the shares. No part gets less than it needs while there is room for that.
fn divide(shares: &[f32], needs: &[Pixels], whole: Pixels) -> Vec<Pixels> {
    let needed: Pixels = needs.iter().copied().sum();
    if needed > whole {
        return needs.iter().map(|need| *need * (whole / needed)).collect();
    }
    let mut sizes = vec![None; shares.len()];
    loop {
        let fixed: Pixels = sizes.iter().flatten().copied().sum();
        let open = || sizes.iter().zip(shares).filter(|(size, _)| size.is_none());
        let all: f32 = open().map(|(_, share)| share).sum();
        let count = open().count();
        let free = f32::from((whole - fixed).max(Pixels::ZERO));
        let part = |share: f32| {
            pixels(if all > 0. {
                free * share / all
            } else {
                free / f32::from(u16::try_from(count).unwrap_or(u16::MAX))
            })
        };
        let short = (0..sizes.len()).filter(|index| {
            let (size, share, need) = (sizes.get(*index), shares.get(*index), needs.get(*index));
            matches!((size, share, need), (Some(None), Some(share), Some(need))
                if part(*share) < *need)
        });
        let short: Vec<_> = short.collect();
        if short.is_empty() || short.len() == count {
            let sizes = sizes.iter().zip(shares);
            return sizes
                .map(|(size, share)| size.unwrap_or_else(|| part(*share)))
                .collect();
        }
        for index in short {
            if let (Some(size), Some(need)) = (sizes.get_mut(index), needs.get(index)) {
                *size = Some(*need);
            }
        }
    }
}

/// Returns the shares of the parts from their sizes. `hidden` has the share that a hidden part
/// had, and nothing for one on the screen.
fn shares(sizes: &[Option<Pixels>], hidden: &[Option<f32>]) -> Vec<f32> {
    let asleep: f32 = hidden.iter().flatten().sum();
    let less = if asleep > MOST_HIDDEN {
        MOST_HIDDEN / asleep
    } else {
        1.
    };
    let shown = || sizes.iter().zip(hidden).filter(|(_, it)| it.is_none());
    let known: Vec<_> = shown().filter_map(|(size, _)| *size).collect();
    let count = |of: usize| f32::from(u16::try_from(of.max(1)).unwrap_or(u16::MAX));
    let usual = f32::from(known.iter().copied().sum::<Pixels>()) / count(known.len());
    let usual = if usual > 0. { usual } else { 1. };
    let size = |size: &Option<Pixels>| size.map_or(usual, f32::from).max(0.);
    let all: f32 = shown().map(|(it, _)| size(it)).sum();
    let awake = if shown().next().is_none() {
        0.
    } else {
        1. - asleep * less
    };
    let parts = sizes.iter().zip(hidden);
    parts
        .map(|(it, hidden)| match hidden {
            Some(share) => share * less,
            None => size(it) / all.max(f32::MIN_POSITIVE) * awake,
        })
        .collect()
}

impl Workspace {
    fn root(&self, side: Side, cx: &App) -> Option<PaneNode> {
        let tree = self.area.read(cx).layout(side.placement());
        tree.map(|tree| tree.root().clone())
    }

    /// Whether the person wants to see something in a part.
    fn is_wanted(&self, node: &PaneNode, cx: &App) -> bool {
        let panels = panels(node);
        panels.into_iter().any(|panel| self.is_shown(panel, cx))
    }

    /// Returns the least size of a part in which everything that the person wants fits.
    fn need(&self, node: &PaneNode, axis: Axis, cx: &App) -> Pixels {
        let PaneRef::Split {
            axis: along,
            children,
            ..
        } = node.kind()
        else {
            return pixels(LEAST);
        };
        let wanted = children.iter().filter(|child| self.is_wanted(child, cx));
        let needs = wanted.map(|child| self.need(child, axis, cx));
        if along == axis {
            needs.sum::<Pixels>().max(pixels(LEAST))
        } else {
            needs.fold(pixels(LEAST), Pixels::max)
        }
    }

    /// Forgets every split, and takes the shares of a layout that was just loaded.
    pub(super) fn read_splits(&mut self, cx: &App) {
        self.splits.clear();
        self.drawn.clear();
        for side in Side::ALL {
            let Some(root) = self.root(side, cx) else {
                continue;
            };
            root.walk(&mut |node| {
                if let PaneRef::Split {
                    children, sizes, ..
                } = node.kind()
                {
                    let parts = Parts {
                        nodes: children.iter().map(PaneNode::id).collect(),
                        shares: shares(sizes, &vec![None; sizes.len()]),
                        given: known(sizes),
                        ..Parts::default()
                    };
                    self.splits.insert(node.id(), parts);
                }
            });
        }
    }

    /// Takes over what the person did with the parts: an edge that moved, or a panel that they
    /// dropped.
    fn learn_splits(&mut self, cx: &App) {
        let before = &self.splits;
        let hidden_share = |own: Option<&Parts>, node: NodeId, count: usize| {
            let of = |parts: &Parts| {
                let index = parts.nodes.iter().position(|other| *other == node)?;
                parts.shares.get(index).copied()
            };
            let equal = 1. / f32::from(u16::try_from(count.max(1)).unwrap_or(u16::MAX));
            own.and_then(of)
                .or_else(|| before.values().find_map(of))
                .unwrap_or(equal)
        };
        let mut now = Splits::new();
        for root in Side::ALL.into_iter().filter_map(|side| self.root(side, cx)) {
            root.walk(&mut |node| {
                let PaneRef::Split {
                    children, sizes, ..
                } = node.kind()
                else {
                    return;
                };
                let nodes: Vec<_> = children.iter().map(PaneNode::id).collect();
                let own = before.get(&node.id());
                if let Some(own) = own.filter(|own| own.nodes == nodes) {
                    let is_same = own.given.iter().zip(sizes).zip(&own.seen).all(|it| {
                        let ((given, size), seen) = it;
                        seen.is_none()
                            || size.is_some_and(|size| (size - *given).abs() < pixels(SAME))
                    });
                    if is_same {
                        now.insert(node.id(), own.clone());
                        return;
                    }
                }
                let hidden: Vec<_> = children
                    .iter()
                    .map(|child| {
                        let is_hidden = !self.is_drawn(child, cx);
                        is_hidden.then(|| hidden_share(own, child.id(), nodes.len()))
                    })
                    .collect();
                let parts = Parts {
                    shares: shares(sizes, &hidden),
                    nodes,
                    given: known(sizes),
                    ..Parts::default()
                };
                now.insert(node.id(), parts);
            });
        }
        self.splits = now;
    }

    /// Gives every part its size in this window. A part for which there is no room is not
    /// there until the window is larger.
    pub(super) fn fit_splits(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.learn_splits(cx);
        for side in Side::ALL {
            if let (Some(root), Some(size)) = (self.root(side, cx), self.extent(side)) {
                self.fit_part(&root, size, window, cx);
            }
        }
    }

    fn fit_part(
        &mut self,
        node: &PaneNode,
        size: Size<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let PaneRef::Split { axis, children, .. } = node.kind() else {
            self.set_fits(node, true, cx);
            return;
        };
        let whole = size.along(axis);
        let mut free = whole;
        let mut places = Vec::new();
        for child in children {
            let is_wanted = self.is_wanted(child, cx);
            let need = self.need(child, axis, cx);
            let is_first = places.iter().all(Option::is_none);
            // Half a pixel is what rounding can take away.
            let has_room = is_first || need <= free + pixels(0.5);
            places.push((is_wanted && has_room).then(|| {
                free -= need;
                need.min(whole)
            }));
            if is_wanted && !has_room {
                self.set_fits(child, false, cx);
            }
        }
        let Some(parts) = self.splits.get(&node.id()) else {
            return;
        };
        let there = || parts.shares.iter().zip(&places);
        let of_there: Vec<_> = there()
            .filter_map(|(share, need)| need.map(|need| (*share, need)))
            .collect();
        let (shares, needs): (Vec<_>, Vec<_>) = of_there.into_iter().unzip();
        let mut sizes = divide(&shares, &needs, whole).into_iter();
        let seen: Vec<_> = places
            .iter()
            .map(|place| place.and_then(|_| sizes.next()))
            .collect();
        let drawn = self.drawn.get(&node.id()).copied();
        let given = to_give(&seen, whole, drawn);
        for (child, seen) in children.iter().zip(&seen) {
            if let Some(seen) = seen {
                self.fit_part(child, size.apply_along(axis, |_| *seen), window, cx);
            }
        }
        if let Some(parts) = self.splits.get_mut(&node.id()) {
            parts.given.clone_from(&given);
            parts.seen = seen;
        }
        self.area.update(cx, |area, cx| {
            area.set_split_sizes(node.id(), given, window, cx);
        });
    }

    fn set_fits(&self, node: &PaneNode, fits: bool, cx: &mut Context<Self>) {
        let slots = panels(node);
        for slot in slots.into_iter().filter_map(|panel| self.slots.find(panel)) {
            slot.update(cx, |slot, cx| slot.set_fits(fits, cx));
        }
    }

    /// Notes how large every split is on the screen, just before the window is drawn.
    pub(super) fn note_drawn(&mut self, cx: &App) {
        if self.splits.is_empty() || self.is_filled {
            return;
        }
        let area = self.area.read(cx);
        let mut applied = self.applied;
        // A person who drags the edge of a side changes it before we hear of that.
        if let Some(applied) = &mut applied {
            for side in [Side::Left, Side::Right, Side::Bottom] {
                let is_open = area.is_dock_open(side.placement());
                let size = area.dock_size(side.placement()).filter(|_| is_open);
                applied.set(side, size);
            }
        }
        let mut drawn = Vec::new();
        for side in Side::ALL {
            if let (Some(root), Some(size)) = (self.root(side, cx), self.extent_with(side, applied))
            {
                self.note_part(&root, size, &mut drawn);
            }
        }
        self.drawn.extend(drawn);
    }

    fn note_part(&self, node: &PaneNode, size: Size<Pixels>, drawn: &mut Vec<(NodeId, Pixels)>) {
        let PaneRef::Split { axis, children, .. } = node.kind() else {
            return;
        };
        let whole = size.along(axis);
        drawn.push((node.id(), whole));
        let Some(parts) = self.splits.get(&node.id()) else {
            return;
        };
        let all: Pixels = parts.seen.iter().flatten().copied().sum();
        for (child, seen) in children.iter().zip(&parts.seen) {
            if let Some(seen) = seen.filter(|_| all > Pixels::ZERO) {
                let part = whole * (seen / all);
                self.note_part(child, size.apply_along(axis, |_| part), drawn);
            }
        }
    }

    /// Writes the shares in a layout, which has the same form as the splits of this window.
    pub(super) fn write_splits(&self, state: &mut DockAreaState, cx: &App) {
        if let Some(root) = self.root(Side::Middle, cx) {
            self.write_part(&root, &mut state.center);
        }
        for side in [Side::Left, Side::Right, Side::Bottom] {
            if let Some(root) = self.root(side, cx) {
                shape::change_dock(state, side, |panel| self.write_part(&root, panel));
            }
        }
    }

    fn write_part(&self, node: &PaneNode, state: &mut PanelState) {
        let PaneRef::Split { children, .. } = node.kind() else {
            return;
        };
        if let (PanelInfo::Stack { sizes, .. }, Some(parts)) =
            (&mut state.info, self.splits.get(&node.id()))
        {
            *sizes = parts.shares.iter().map(|share| pixels(*share)).collect();
        }
        for (child, state) in children.iter().zip(&mut state.children) {
            self.write_part(child, state);
        }
    }

    /// Makes room for a panel that just came to a place. The side gets larger as far as the
    /// middle allows. When that is not enough, the panel joins the tabs beside it.
    pub(super) fn make_room(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(slot), Some(side)) = (self.slots.get(name), self.side_of(name, cx)) else {
            return;
        };
        let Some(root) = self.root(side, cx) else {
            return;
        };
        let axis = if matches!(side, Side::Bottom) {
            Axis::Vertical
        } else {
            Axis::Horizontal
        };
        let before = self.sides;
        let need = self.need(&root, axis, cx) / super::arrange::scale(cx);
        if let Some(wanted) = self.sides.get_mut(side) {
            wanted.size = wanted.size.max(need);
        }
        let Some(whole) = self.would_be(side, window, cx) else {
            return;
        };
        let fits = |axis: Axis| self.need(&root, axis, cx) <= whole.along(axis) + pixels(0.5);
        if fits(Axis::Horizontal) && fits(Axis::Vertical) {
            return;
        }
        let Some(target) = self.neighbour(&root, id(&slot), cx) else {
            return;
        };
        self.sides = before;
        self.area.update(cx, |area, cx| {
            let target = InsertTarget::Tabs {
                node: target,
                ix: None,
                activate: true,
            };
            area.move_panel(id(&slot), target, window, cx);
        });
    }

    /// Returns the tabs beside a panel. After a drop that is where the person dropped it, because
    /// GPUI Kit takes the room of the new part from there.
    fn neighbour(&self, root: &PaneNode, panel: PanelId, cx: &App) -> Option<NodeId> {
        let mut node = root;
        let mut found = None;
        while let PaneRef::Split {
            children, sizes, ..
        } = node.kind()
        {
            let own = children.iter().position(|child| holds(child, panel))?;
            let is_drawn = |index: &usize| {
                let child = children.get(*index);
                child.is_some_and(|child| self.is_drawn(child, cx))
            };
            let before = (0..own).rev().find(is_drawn);
            let after = (own + 1..children.len()).find(is_drawn);
            let size = |index: Option<usize>| index.and_then(|at| sizes.get(at).copied().flatten());
            let own_size = sizes.get(own).copied().flatten();
            let is_half = |index| {
                let (size, own) = (size(index), own_size);
                matches!((size, own), (Some(size), Some(own)) if (size - own).abs() < pixels(SAME))
            };
            let beside = if is_half(after) && !is_half(before) {
                after
            } else {
                before.or(after)
            };
            found = beside.and_then(|at| children.get(at)).or(found);
            node = children.get(own)?;
        }
        let mut tabs = None;
        found?.walk(&mut |node| {
            if matches!(node.kind(), PaneRef::Tabs { .. }) && self.is_drawn(node, cx) {
                tabs = tabs.or(Some(node.id()));
            }
        });
        tabs
    }
}

/// Returns the sizes that GPUI Kit needs to draw the parts like this.
///
/// NOTE: gpui-base 1.2.0, `scale_sizes_to`: it scales new sizes to the place that it drew last,
/// also when a part is hidden, and that is wrong when the place changed. A hidden part is not
/// drawn, so its number can take the difference.
fn to_give(seen: &[Option<Pixels>], whole: Pixels, drawn: Option<Pixels>) -> Vec<Pixels> {
    let mut rest = drawn.unwrap_or(whole) - whole;
    let sizes = seen.iter().map(|seen| match seen {
        Some(seen) => *seen,
        None => std::mem::take(&mut rest),
    });
    sizes.collect()
}

fn panels(node: &PaneNode) -> Vec<PanelId> {
    let mut all = Vec::new();
    node.walk(&mut |node| {
        if let PaneRef::Tabs { panels, .. } = node.kind() {
            all.extend_from_slice(panels);
        }
    });
    all
}

fn known(sizes: &[Option<Pixels>]) -> Vec<Pixels> {
    sizes.iter().map(|size| size.unwrap_or_default()).collect()
}

#[cfg(test)]
mod tests {
    use gpui_kit::Pixels;

    use super::{Parts, divide, pixels, shares, to_give};

    fn sizes(of: &[f32]) -> Vec<Pixels> {
        of.iter().copied().map(pixels).collect()
    }

    #[test]
    fn a_place_is_divided_by_the_shares_until_a_part_is_too_small() {
        let least = sizes(&[100., 100., 100.]);
        let by = |shares: &[f32], whole| divide(shares, &least, pixels(whole));
        assert_eq!(by(&[0.5, 0.25, 0.25], 800.), sizes(&[400., 200., 200.]));
        assert_eq!(by(&[0.7, 0.2, 0.1], 400.), sizes(&[200., 100., 100.]));
        assert_eq!(by(&[0., 0., 0.], 600.), sizes(&[200., 200., 200.]));
        assert_eq!(by(&[0.5, 0.25, 0.25], 150.), sizes(&[50., 50., 50.]));
        assert_eq!(divide(&[], &[], pixels(100.)), []);
    }

    #[test]
    fn a_hidden_part_keeps_its_share() {
        let sizes = [Some(pixels(300.)), Some(pixels(7.)), Some(pixels(100.))];
        let close = |one: Vec<f32>, other: [f32; 3]| {
            let mut pairs = one.iter().zip(other);
            assert!(
                pairs.all(|(one, other)| (one - other).abs() < 0.001),
                "{one:?}"
            );
        };
        close(shares(&sizes, &[None, Some(0.2), None]), [0.6, 0.2, 0.2]);
        close(
            shares(&sizes, &[Some(1.), Some(0.8), None]),
            [0.5, 0.4, 0.1],
        );
        close(shares(&[None, None, None], &[None; 3]), [1. / 3.; 3]);
    }

    #[test]
    fn an_edge_moves_until_the_part_beside_it_is_small() {
        let parts = |of: &[f32]| Parts {
            given: sizes(of),
            seen: sizes(of).into_iter().map(Some).collect(),
            ..Parts::default()
        };
        let start = parts(&[200., 120., 300.]);
        let grown = start.divide(0, 1, pixels(32.));
        assert_eq!(grown, Some(sizes(&[220., 100., 300.])));
        let smaller = start.divide(0, 1, pixels(-32.));
        assert_eq!(smaller, Some(sizes(&[168., 152., 300.])));
        assert_eq!(parts(&[200., 100.]).divide(0, 1, pixels(32.)), None);
        assert_eq!(start.divide(0, 7, pixels(32.)), None);
    }

    #[test]
    fn the_number_of_a_hidden_part_takes_the_difference() {
        let seen = [Some(pixels(300.)), None, Some(pixels(200.)), None];
        let given = to_give(&seen, pixels(500.), Some(pixels(620.)));
        assert_eq!(given, sizes(&[300., 120., 200., 0.]));
        let given = to_give(&seen, pixels(500.), Some(pixels(400.)));
        assert_eq!(given.into_iter().sum::<Pixels>(), pixels(400.));
    }
}
