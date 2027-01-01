// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! One row of the tree, and carrying it to another place.

use gpui_kit::assets::IconName;
use gpui_kit::base::actions::{Confirm, SelectDown, SelectUp};
use gpui_kit::base::{LogicalStyledExt, TestSupportExt};
use gpui_kit::component::input::{Escape, Input, InputState};
use gpui_kit::component::list::ListItem;
use gpui_kit::component::tree::TreeEntry;
use gpui_kit::component::{ActiveTheme, Icon, Sizable, h_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    AnyElement, App, AppContext, ClickEvent, Context, DragMoveEvent, Entity, InteractiveElement,
    IntoElement, MouseButton, ParentElement, Pixels, Point, Render, SharedString,
    StatefulInteractiveElement, Styled, Window, div, rems,
};
use wrensmith_link::message::{ThingNumber, ThingPlace};

use super::SceneTree;
use super::commands::into;
use super::rows::{self, Look, Rows, SCENE};
use crate::theme::TextSizes;

/// The thing that a person took. What is chosen with it goes along.
struct Carried(ThingNumber);

/// The name beside the pointer, which lies this far from the corner of the row.
struct Name(SharedString, Point<Pixels>);

impl Render for Name {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let name = div()
            .px_2()
            .py_1()
            .font_family(cx.theme().font_family.clone())
            .text_normal()
            .bg(cx.theme().popover)
            .text_color(cx.theme().popover_foreground)
            .border_1()
            .border_color(cx.theme().border)
            .rounded(cx.theme().radius)
            .child(self.0.clone());
        // It hides neither the pointer nor the place where the thing goes.
        div()
            .pl(self.1.x)
            .pt(self.1.y)
            .child(div().p_4().child(name))
    }
}

/// A place between the rows or in one of them.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Drop {
    /// The row below the pointer. Nothing for the scene itself.
    row: Option<ThingNumber>,
    side: Side,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Side {
    Before,
    Into,
    After,
}

impl Drop {
    /// Returns the place for a pointer at this height of a row, from 0 to 1. Nothing goes into itself.
    fn at(
        rows: &Rows,
        row: Option<ThingNumber>,
        height: f32,
        carried: &[ThingNumber],
    ) -> Option<Self> {
        let Some(thing) = row else {
            let side = Side::Into;
            return Some(Self { row, side });
        };
        let mut way = std::iter::once(thing).chain(rows.around(thing));
        if way.any(|thing| carried.contains(&thing)) {
            return None;
        }
        let side = match height {
            ..0.25 => Side::Before,
            0.75.. => Side::After,
            _ => Side::Into,
        };
        Some(Self { row, side })
    }

    /// Below an open row are the things in it.
    fn place(self, is_open: bool) -> ThingPlace {
        match (self.row, self.side) {
            (Some(row), Side::Before) => ThingPlace::Before(row),
            (Some(row), Side::After) if !is_open => ThingPlace::After(row),
            (row, Side::After) => ThingPlace::FirstIn(into(row)),
            (row, _) => ThingPlace::LastIn(into(row)),
        }
    }
}

/// Draws one row. The `Tree` of GPUI Kit adds its role, and says whether it is chosen and open.
pub(super) fn row(
    tree: &Entity<SceneTree>,
    entry: &TreeEntry,
    is_chosen: bool,
    cx: &App,
) -> ListItem {
    let id = entry.item().id.clone();
    let thing = rows::thing(&id);
    let this = tree.read(cx);
    let theme = cx.theme();
    let (icon, colour) = match thing.map(|thing| this.rows.look(thing)) {
        None => (IconName::Clapperboard, theme.blue),
        Some(look) => (
            look.icon(),
            match look {
                Look::Light => theme.yellow,
                Look::Sound => theme.green,
                Look::Camera | Look::Picture => theme.cyan,
                Look::Thing => theme.blue,
            },
        ),
    };
    let renaming = this.renaming.as_ref();
    let field = renaming.filter(|it| Some(it.thing) == thing);
    let is_free = field.is_none();
    let has_name = thing.is_none_or(|thing| this.rows.own_name(thing).is_some());
    let words = match field {
        Some(field) => field_for(tree, &field.input),
        None => div()
            .flex_1()
            .min_w_0()
            .truncate()
            .when(!has_name, |it| it.text_color(theme.muted_foreground))
            .child(entry.item().label.clone())
            .into_any_element(),
    };
    let count = (id == SCENE).then(|| {
        div()
            .text_small()
            .text_color(theme.muted_foreground)
            .child(this.rows.count().to_string())
    });
    let drop = this.drop.filter(|_| cx.has_active_drag());
    let side = drop.filter(|drop| drop.row == thing).map(|drop| drop.side);
    let line = div().absolute().left_0().right_0().h(rems(0.125));
    let line = match side {
        Some(Side::Before) => Some(line.top_0()),
        Some(Side::After) => Some(line.bottom_0()),
        Some(Side::Into) | None => None,
    };
    let depth = u16::try_from(entry.depth()).unwrap_or(u16::MAX);
    let content = h_flex()
        .id("row")
        .relative()
        .flex_row_dir(cx)
        .w_full()
        .min_w_0()
        .h(rems(1.8125))
        .px_2()
        .gap_1p5()
        .text_normal()
        .child(div().flex_shrink_0().w(rems(f32::from(depth))))
        .child(arrow(tree, entry, cx))
        .child(Icon::new(icon).small().flex_shrink_0().text_color(colour))
        .child(words)
        .children(count)
        .when(side == Some(Side::Into), |it| it.bg(theme.drop_target))
        .children(line.map(|line| line.bg(theme.drag_border)))
        .when(is_free, |it| {
            carries(it, tree, thing, entry.is_folder() && entry.is_expanded())
        });
    let (tree, right) = (tree.clone(), tree.clone());
    ListItem::new(id)
        .p_0()
        .on_click(move |event, window, cx| {
            tree.update(cx, |tree, cx| tree.click(thing, event, window, cx));
        })
        .on_mouse_down(MouseButton::Right, move |_, _, cx| {
            // The menu is about what is chosen.
            if !is_chosen && let Some(thing) = thing {
                right.update(cx, |tree, cx| {
                    if tree.can_choose(thing) {
                        tree.choose(vec![thing], cx);
                    }
                });
            }
        })
        .child(content)
}

/// Makes the field for a new name. The keys of the rows do nothing in it.
fn field_for(tree: &Entity<SceneTree>, input: &Entity<InputState>) -> AnyElement {
    let tree = tree.clone();
    div()
        .id("rename")
        .test_support()
        .flex_1()
        .min_w_0()
        .on_click(|_, _, cx| cx.stop_propagation())
        .on_action(move |_: &Escape, window, cx| {
            tree.update(cx, |tree, cx| tree.stop_renaming(window, cx));
        })
        .on_action(|_: &SelectUp, _, _| {})
        .on_action(|_: &SelectDown, _, _| {})
        .on_action(|_: &Confirm, _, _| {})
        .child(Input::new(input).xsmall())
        .into_any_element()
}

/// Makes the arrow of a row that has others in it, or its room.
fn arrow(tree: &Entity<SceneTree>, entry: &TreeEntry, cx: &App) -> AnyElement {
    let room = div().flex_shrink_0().size(rems(0.875));
    // A search opens every row, so there is nothing to close.
    if !entry.is_folder() || tree.read(cx).found.is_some() {
        return room.into_any_element();
    }
    let icon = if entry.is_expanded() {
        IconName::ChevronDown
    } else {
        IconName::ChevronRight
    };
    let (tree, id) = (tree.clone(), entry.item().id.clone());
    room.id("arrow")
        .test_support()
        .child(Icon::new(icon).xsmall())
        .on_click(move |_, _, cx| {
            cx.stop_propagation();
            tree.update(cx, |tree, cx| {
                let open = tree.open_rows();
                if !open.remove(&id) {
                    open.insert(id.clone());
                }
                tree.fill(cx);
            });
        })
        .into_any_element()
}

/// Lets a person carry a row, and drop others on it.
fn carries<E: StatefulInteractiveElement + FluentBuilder>(
    content: E,
    tree: &Entity<SceneTree>,
    thing: Option<ThingNumber>,
    is_open: bool,
) -> E {
    let (begins, moves, drops) = (tree.clone(), tree.clone(), tree.clone());
    content
        .when_some(thing, |content, thing| {
            content.on_drag(Carried(thing), move |_, offset, _, cx| {
                cx.stop_propagation();
                let tree = begins.read(cx);
                let name = tree.rows.name(thing);
                let name = match tree.carried(thing).len() {
                    1 => name,
                    count => format!("{name} +{}", count.saturating_sub(1)).into(),
                };
                cx.new(|_| Name(name, offset))
            })
        })
        .on_drag_move(move |event: &DragMoveEvent<Carried>, _, cx| {
            let (bounds, at) = (event.bounds, event.event.position);
            let is_here = bounds.contains(&at);
            if !is_here && moves.read(cx).drop.is_none_or(|drop| drop.row != thing) {
                return;
            }
            let height = (at.y - bounds.origin.y) / bounds.size.height;
            let carried = event.drag(cx).0;
            moves.update(cx, |tree, cx| {
                let carried = tree.carried(carried);
                let drop = is_here.then(|| Drop::at(&tree.rows, thing, height, &carried));
                let drop = drop.flatten();
                if tree.drop != drop {
                    tree.drop = drop;
                    cx.notify();
                }
            });
        })
        .on_drop(move |carried: &Carried, _, cx| {
            drops.update(cx, |tree, cx| {
                if let Some(drop) = tree.drop.take() {
                    tree.place(tree.carried(carried.0), drop.place(is_open), cx);
                }
                cx.notify();
            });
        })
}

impl SceneTree {
    /// Returns what goes along with a thing. One that is not chosen goes alone.
    fn carried(&self, thing: ThingNumber) -> Vec<ThingNumber> {
        if self.chosen.contains(&thing) {
            self.rows.outer(&self.chosen)
        } else {
            vec![thing]
        }
    }

    /// Chooses the row, and opens nothing: only the arrow does that. With Shift, Command or Control the `Tree` of GPUI
    /// Kit does the rest.
    fn click(
        &mut self,
        thing: Option<ThingNumber>,
        event: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let keys = event.modifiers();
        if keys.shift || keys.secondary(cx) {
            return;
        }
        cx.stop_propagation();
        if !thing.map_or(self.found.is_none(), |thing| self.can_choose(thing)) {
            return;
        }
        self.is_scene_chosen = thing.is_none();
        self.choose(thing.into_iter().collect(), cx);
        if event.click_count() == 2 && thing.is_some() {
            self.begin_to_rename(window, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use wrensmith_link::message::{ThingInTree, ThingInfo, ThingNumber, ThingPlace};

    use super::{Drop, Rows, into};

    #[test]
    fn the_height_in_a_row_says_where_things_go() {
        let row = |number, depth| ThingInTree {
            depth,
            info: ThingInfo {
                thing: ThingNumber(number),
                name: None,
                parts: Vec::new(),
                lists: Vec::new(),
            },
        };
        let rows = Rows::new(vec![row(1, 0), row(2, 1), row(3, 0)]);
        let [house, door, sun] = [1, 2, 3].map(ThingNumber);
        let place = |on, height, is_open| {
            let drop = Drop::at(&rows, on, height, &[sun]);
            drop.map(|drop| drop.place(is_open))
        };
        let inside = || into(Some(house));
        let on_house = |height, is_open| place(Some(house), height, is_open);
        assert_eq!(on_house(0.1, true), Some(ThingPlace::Before(house)));
        assert_eq!(on_house(0.5, false), Some(ThingPlace::LastIn(inside())));
        assert_eq!(on_house(0.9, false), Some(ThingPlace::After(house)));
        assert_eq!(on_house(0.9, true), Some(ThingPlace::FirstIn(inside())));
        assert_eq!(place(None, 0.1, true), Some(ThingPlace::LastIn(into(None))));
        assert_eq!(place(Some(sun), 0.5, false), None);
        assert_eq!(Drop::at(&rows, Some(door), 0.5, &[house]), None);
    }
}
