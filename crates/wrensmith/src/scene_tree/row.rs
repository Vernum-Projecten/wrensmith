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
    IntoElement, MouseButton, ParentElement, Pixels, Point, Render, Role, SharedString,
    StatefulInteractiveElement, Styled, Window, div, rems,
};
use wrensmith_link::message::{ThingNumber, ThingPlace};

use super::SceneTree;
use super::commands::into;
use super::rows::{self, Look, Rows, SCENE};
use crate::engine::Apart;
use crate::language::Text;
use crate::pieces::tip;
use crate::theme::TextSizes;

/// The name of a row for the parts in it that show below the pointer.
const ROW: &str = "row";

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
        None => (IconName::Mountain, theme.blue),
        Some(look) => (
            look.icon(),
            match look {
                Look::Light | Look::Folder => theme.yellow,
                Look::Sound => theme.green,
                Look::Camera | Look::Picture | Look::Sky => theme.cyan,
                Look::Thing => theme.blue,
            },
        ),
    };
    let renaming = this.renaming.as_ref();
    let field = renaming.filter(|it| Some(it.thing) == thing);
    let is_free = field.is_none();
    let has_name = thing.is_none_or(|thing| this.rows.own_name(thing).is_some());
    let is_apart = |how| thing.is_some_and(|thing| this.is_apart(thing, how, cx));
    let is_hidden = is_apart(Apart::Hidden);
    let words = match field {
        Some(field) => field_for(tree, &field.input),
        None => div()
            .flex_1()
            .min_w_0()
            .truncate()
            .when(!has_name || is_hidden, |it| {
                it.text_color(theme.muted_foreground)
            })
            .child(thing.map_or_else(|| entry.item().label.clone(), |thing| this.rows.name(thing)))
            .into_any_element(),
    };
    let first = thing.filter(|thing| is_free && this.is_first(*thing));
    let first = first.map(|_| flag(cx));
    let marks = thing.filter(|_| is_free).map(|thing| {
        [
            mark(tree, thing, Apart::Locked, is_chosen, cx),
            mark(tree, thing, Apart::Hidden, is_chosen, cx),
        ]
    });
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
        .group(ROW)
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
        .children(first)
        .children(marks.into_iter().flatten())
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
            if let Some(thing) = thing {
                right.update(cx, |tree, cx| {
                    if is_chosen {
                        // It is clear again what is chosen, also behind a click in a view that gave no answer.
                        tree.tell(tree.chosen.clone(), cx);
                    } else if tree.can_choose(thing) {
                        tree.choose(vec![thing], cx);
                    }
                });
            }
        })
        .child(content)
}

/// Marks the camera that the game starts with. It is no button.
fn flag(cx: &App) -> impl IntoElement + use<> {
    div()
        .id("first-camera")
        .test_support()
        .flex_shrink_0()
        .text_color(cx.theme().muted_foreground)
        .child(Icon::new(IconName::Flag).small())
        .tooltip(|window, cx| tip(Text::new("scene_tree.first_camera")).build(window, cx))
}

/// Makes the eye or the lock of a row. It shows below the pointer, on a chosen row, and always when it is on. It is
/// about the thing itself, so that a person sees which one hides what is in it.
fn mark(
    tree: &Entity<SceneTree>,
    thing: ThingNumber,
    how: Apart,
    is_chosen: bool,
    cx: &App,
) -> impl IntoElement + use<> {
    let is_on = tree.read(cx).is_itself(thing, how, cx);
    let name = tree.read(cx).rows.name(thing);
    let named = |label: Text| label.with(&[("name", &name)]);
    let (id, icon, says, label) = match (how, is_on) {
        (Apart::Hidden, false) => (
            "hide",
            IconName::Eye,
            Text::new("scene_tree.hide"),
            named(Text::new("scene_tree.hide_it")),
        ),
        (Apart::Hidden, true) => (
            "hide",
            IconName::EyeOff,
            Text::new("scene_tree.hidden"),
            named(Text::new("scene_tree.hidden_it")),
        ),
        (Apart::Locked, false) => (
            "lock",
            IconName::LockOpen,
            Text::new("scene_tree.lock"),
            named(Text::new("scene_tree.lock_it")),
        ),
        (Apart::Locked, true) => (
            "lock",
            IconName::Lock,
            Text::new("scene_tree.locked"),
            named(Text::new("scene_tree.locked_it")),
        ),
    };
    let tree = tree.clone();
    div()
        .id(id)
        .test_support()
        .role(Role::Button)
        .aria_label(label)
        .flex_shrink_0()
        .text_color(cx.theme().muted_foreground)
        .hover(|it| it.text_color(cx.theme().foreground))
        .when(!is_on && !is_chosen, |it| {
            it.invisible().group_hover(ROW, gpui_kit::Styled::visible)
        })
        .child(Icon::new(icon).small())
        .tooltip(move |window, cx| tip(says).build(window, cx))
        .on_click(move |_, _, cx| {
            cx.stop_propagation();
            tree.update(cx, |tree, cx| tree.turn(thing, how, cx));
        })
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
    /// Whether a thing is hidden or locked, also because of what it is in.
    pub(super) fn is_apart(&self, thing: ThingNumber, how: Apart, cx: &App) -> bool {
        let engine = self.engine.read(cx);
        let is_apart = |scene| {
            let mut way = std::iter::once(thing).chain(self.rows.around(thing));
            way.any(|thing| engine.is_apart(scene, thing, how))
        };
        self.scene.as_ref().is_some_and(is_apart)
    }

    fn is_itself(&self, thing: ThingNumber, how: Apart, cx: &App) -> bool {
        let scene = self.scene.as_ref();
        scene.is_some_and(|scene| self.engine.read(cx).is_apart(scene, thing, how))
    }

    fn turn(&self, thing: ThingNumber, how: Apart, cx: &mut Context<Self>) {
        if let Some(scene) = &self.scene {
            self.engine.update(cx, |engine, cx| {
                engine.turn_one_apart(scene, thing, how, cx);
            });
        }
    }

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
