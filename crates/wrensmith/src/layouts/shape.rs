// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The form of a layout: which panels are where.
//!
//! A layout from a file can come from another version of the app, or from the hands of a
//! person. [`complete`] makes it fit the panels of this app and keeps everything else.

use std::collections::BTreeSet;

use gpui_kit::component::dock::{DockAreaState, DockState, PanelInfo, PanelState};
use gpui_kit::{Axis, Pixels, SharedString};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::panels::{BottomPlace, PanelKind, Side, documents};

/// The version of the layouts in the words of GPUI Kit.
pub(crate) const VERSION: usize = 1;

/// The names that GPUI Kit gives to the parts that hold panels.
const TABS: &str = "TabPanel";
const SPLIT: &str = "StackPanel";

/// Whether the panel is shown, in what a layout keeps about it.
const SHOWN: &str = "shown";

/// What a file keeps: the panels, and what wins when there is no room for everything.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
pub(crate) struct Arrangement {
    #[serde(flatten)]
    pub(crate) panels: DockAreaState,
    /// The left side opened after the right one, so it stays in a narrow window.
    pub(crate) left_first: bool,
    /// A person opened the bottom although there was little room.
    pub(crate) bottom_first: bool,
    /// What the bottom stands below.
    #[serde(default)]
    pub(crate) bottom_place: BottomPlace,
}

/// The size of a side in pixels at a text size of 100%.
pub(crate) fn usual_size(side: Side) -> Pixels {
    pixels(match side {
        Side::Left => 280.,
        // Three numbers such as -156.01 fit beside their name in the inspector.
        Side::Right => 340.,
        Side::Bottom | Side::Middle => 220.,
    })
}

#[expect(
    clippy::disallowed_methods,
    reason = "a layout keeps pixels, which the app scales when it uses them"
)]
pub(crate) fn pixels(value: f32) -> Pixels {
    gpui_kit::px(value)
}

/// Returns what a layout keeps about one panel.
pub(crate) fn panel(name: &str, is_shown: bool) -> PanelState {
    PanelState {
        info: PanelInfo::panel(json!({ SHOWN: is_shown })),
        ..PanelState::new(name)
    }
}

/// Whether a layout shows this panel.
pub(crate) fn is_shown(panel: &PanelState) -> bool {
    match &panel.info {
        PanelInfo::Panel(info) => info.get(SHOWN).and_then(serde_json::Value::as_bool),
        _ => None,
    }
    // Hiding what someone cannot find again is worse than showing too much.
    .unwrap_or(true)
}

/// Makes a layout whole: every panel of the app is in it once, and nothing stands in it that
/// a window cannot show. A panel that this app does not have keeps its place.
///
/// The files that are open stay. An empty layout becomes the one that comes with the app.
pub(crate) fn complete(
    state: DockAreaState,
    kinds: &[PanelKind],
    open: &[SharedString],
) -> DockAreaState {
    let mut seen = BTreeSet::new();
    let mut center = tidy(&state.center, &mut seen);
    let mut docks = [
        (Side::Left, state.left_dock),
        (Side::Right, state.right_dock),
        (Side::Bottom, state.bottom_dock),
    ]
    .map(|(side, dock)| {
        let (size, is_open) = dock.as_ref().map_or_else(
            || (usual_size(side), true),
            |dock| (usable(dock.size(), side), dock.open()),
        );
        let root = dock.and_then(|dock| tidy(dock.panel(), &mut seen));
        (side, root, size, is_open)
    });
    for kind in kinds {
        if !seen.insert(kind.name().to_owned()) {
            continue;
        }
        let new = panel(kind.name(), kind.is_shown_first());
        let home = docks.iter_mut().find(|(side, ..)| *side == kind.side());
        add(home.map_or(&mut center, |(_, root, ..)| root), new);
    }
    for file in open {
        if seen.insert(file.to_string()) {
            add(&mut center, panel(file, true));
        }
    }
    let [left_dock, right_dock, bottom_dock] = docks.map(|(side, root, size, is_open)| {
        Some(DockState::new(root?, side.placement(), size, is_open))
    });
    DockAreaState {
        version: Some(VERSION),
        center: center.unwrap_or_else(|| tabs(Vec::new(), 0)),
        left_dock,
        right_dock,
        bottom_dock,
    }
}

/// Returns what a file keeps of the layout in a window.
///
/// A split keeps the shares of its parts and not their pixels, so a window of another size does not make another layout.
pub(crate) fn to_keep(mut state: DockAreaState) -> DockAreaState {
    let mut seen = BTreeSet::new();
    let center = tidy(&state.center, &mut seen);
    state.center = center.unwrap_or_else(|| tabs(Vec::new(), 0));
    shares(&mut state.center);
    for side in [Side::Left, Side::Right, Side::Bottom] {
        if let Some(dock) = dock(&state, side) {
            let mut panel = dock.panel().clone();
            shares(&mut panel);
            let dock = DockState::new(panel, dock.placement(), dock.size(), dock.open());
            *slot(&mut state, side) = Some(dock);
        }
    }
    state
}

/// Returns a layout without the files that are open in it.
pub(crate) fn without_documents(mut state: DockAreaState) -> DockAreaState {
    let mut files = BTreeSet::new();
    let mut find = |part: &PanelState| names(part, &mut files);
    find(&state.center);
    for side in [Side::Left, Side::Right, Side::Bottom] {
        if let Some(dock) = dock(&state, side) {
            find(dock.panel());
        }
    }
    files.retain(|name| documents::is_one(name));
    // A name that was seen before is left out.
    let center = tidy(&state.center, &mut files);
    state.center = center.unwrap_or_else(|| tabs(Vec::new(), 0));
    for side in [Side::Left, Side::Right, Side::Bottom] {
        let left = dock(&state, side).map(|dock| {
            let panel = tidy(dock.panel(), &mut files)?;
            Some(DockState::new(
                panel,
                dock.placement(),
                dock.size(),
                dock.open(),
            ))
        });
        *slot(&mut state, side) = left.flatten();
    }
    state
}

fn names(state: &PanelState, all: &mut BTreeSet<String>) {
    all.insert(state.panel_name.clone());
    for child in &state.children {
        names(child, all);
    }
}

fn shares(state: &mut PanelState) {
    const WHOLE: f32 = 1000.;
    if let PanelInfo::Stack { sizes, .. } = &mut state.info {
        let all: f32 = sizes.iter().map(|size| f32::from(*size)).sum();
        for size in sizes {
            // A hundredth is far less than a pixel in any window.
            let share = f32::from(*size) / all.max(f32::MIN_POSITIVE) * WHOLE;
            *size = pixels((share * 100.).round() / 100.);
        }
    }
    state.children.iter_mut().for_each(shares);
}

fn tabs(children: Vec<PanelState>, active: usize) -> PanelState {
    PanelState {
        panel_name: TABS.to_owned(),
        children,
        info: PanelInfo::tabs(active),
    }
}

fn split(children: Vec<PanelState>, sizes: Vec<Pixels>, axis: Axis) -> PanelState {
    PanelState {
        panel_name: SPLIT.to_owned(),
        children,
        info: PanelInfo::stack(sizes, axis),
    }
}

/// Returns this part without what a window cannot show, or nothing when nothing is left.
fn tidy(state: &PanelState, seen: &mut BTreeSet<String>) -> Option<PanelState> {
    match &state.info {
        PanelInfo::Tabs { active_index } => {
            let mut active = 0;
            let mut children = Vec::new();
            for (index, child) in state.children.iter().enumerate() {
                // A name that comes twice would be two tabs with one panel.
                let is_panel = matches!(child.info, PanelInfo::Panel(_));
                if is_panel && !child.panel_name.is_empty() && seen.insert(child.panel_name.clone())
                {
                    if index == *active_index {
                        active = children.len();
                    }
                    children.push(child.clone());
                }
            }
            (!children.is_empty()).then(|| tabs(children, active))
        }
        PanelInfo::Stack { sizes, .. } => {
            let axis = state.info.axis()?;
            let mut kept = Vec::new();
            let mut children = Vec::new();
            for (index, child) in state.children.iter().enumerate() {
                if let Some(child) = tidy(child, seen) {
                    children.push(child);
                    let size = sizes.get(index).copied().unwrap_or_default();
                    let is_usable = f32::from(size).is_finite() && size > Pixels::ZERO;
                    kept.push(if is_usable { size } else { Pixels::ZERO });
                }
            }
            if children.len() < 2 {
                return children.pop();
            }
            Some(split(children, kept, axis))
        }
        PanelInfo::Panel(_) => None,
    }
}

fn usable(wanted: Pixels, side: Side) -> Pixels {
    const MOST: f32 = 10_000.;
    if (1. ..=MOST).contains(&f32::from(wanted)) {
        wanted
    } else {
        usual_size(side)
    }
}

/// Adds a panel behind the last tab of the first part with tabs.
fn add(root: &mut Option<PanelState>, new: PanelState) {
    let Some(root) = root else {
        *root = Some(tabs(vec![new], 0));
        return;
    };
    let mut part = root;
    while !matches!(part.info, PanelInfo::Tabs { .. }) {
        let Some(first) = part.children.first_mut() else {
            return;
        };
        part = first;
    }
    part.add_child(new);
}

fn slot(state: &mut DockAreaState, side: Side) -> &mut Option<DockState> {
    match side {
        Side::Left => &mut state.left_dock,
        Side::Right => &mut state.right_dock,
        Side::Bottom | Side::Middle => &mut state.bottom_dock,
    }
}

/// Returns the state of one side.
pub(crate) fn dock(state: &DockAreaState, side: Side) -> Option<&DockState> {
    match side {
        Side::Left => state.left_dock.as_ref(),
        Side::Right => state.right_dock.as_ref(),
        Side::Bottom => state.bottom_dock.as_ref(),
        Side::Middle => None,
    }
}

/// Gives one side another size, and says whether it is open.
pub(crate) fn set_dock(state: &mut DockAreaState, side: Side, wanted: Pixels, is_open: bool) {
    let Some(dock) = dock(state, side) else {
        return;
    };
    let dock = DockState::new(dock.panel().clone(), dock.placement(), wanted, is_open);
    *slot(state, side) = Some(dock);
}

/// Changes the panels of one side.
pub(crate) fn change_dock(
    state: &mut DockAreaState,
    side: Side,
    change: impl FnOnce(&mut PanelState),
) {
    let Some(dock) = dock(state, side) else {
        return;
    };
    let mut panel = dock.panel().clone();
    change(&mut panel);
    let dock = DockState::new(panel, dock.placement(), dock.size(), dock.open());
    *slot(state, side) = Some(dock);
}
