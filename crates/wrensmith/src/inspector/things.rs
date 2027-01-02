// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The field of a value that is another thing of the scene: a list of all of them, and a click in the 3D view.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::base::actions::Cancel;
use gpui_kit::base::{LogicalStyledExt, TestSupportExt};
use gpui_kit::component::button::Button;
use gpui_kit::component::input::Escape;
use gpui_kit::component::searchable_list::SearchableListItem;
use gpui_kit::component::select::{Select, SelectEvent, SelectState};
use gpui_kit::component::{Selectable, Sizable, h_flex};
use gpui_kit::{
    AnyElement, App, AppContext, Context, Focusable, InteractiveElement, IntoElement, KeyContext,
    KeyDownEvent, ParentElement, SharedString, Styled, Task, Window, div, rems,
};
use wrensmith_link::message::{
    PathInProject, Picked, ReadTree, SceneEdit, ThingInTree, ThingNumber,
};

use super::chooser::Chooser;
use super::content::Field;
use super::editing::Key;
use super::fields::Editor;
use super::searched::{List, Searched};
use super::{Inspector, Shows};
use crate::engine::Engine;
use crate::kinds::Kind;
use crate::language::Text;
use crate::pieces::{Flat, WithIcon, WithTip, beside_words};
use crate::scene_tree;
use crate::theme::TextSizes;

/// The width of the list, which is wider than its field.
const LIST: f32 = 20.;

/// How far a thing stands behind the one that it is in.
const STEP: f32 = 0.75;

/// So many steps leave room for the name itself.
const STEPS: u8 = 4;

/// The things of the scene, for the fields that name one.
#[derive(Default)]
pub(super) struct Things {
    scene: Option<PathInProject>,
    all: Vec<ThingInTree>,
    /// Goes up when `all` changes.
    look: u64,
    reading: Option<Task<()>>,
}

/// The field that the next click in the view is for.
pub(super) struct PointsFor {
    key: Key,
    _answer: Task<()>,
}

/// What the lines of a list are made of. With many things they take long, so they are made anew only when this differs.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct ThingLines {
    pub(super) now: Option<ThingNumber>,
    is_optional: bool,
    look: u64,
}

/// A line of the list.
#[derive(Clone)]
pub(super) struct ThingChoice {
    /// Nothing is a choice too, for a value that can be missing.
    thing: Option<ThingNumber>,
    title: SharedString,
    kind: Option<Kind>,
    depth: u8,
}

impl ThingChoice {
    fn of(row: &ThingInTree) -> Self {
        let (title, kind) = scene_tree::title_of(row);
        Self {
            thing: Some(row.info.thing),
            title,
            kind: Some(kind),
            depth: u8::try_from(row.depth).map_or(STEPS, |depth| depth.min(STEPS)),
        }
    }

    fn nothing() -> Self {
        Self {
            thing: None,
            title: Text::new("inspector.things.nothing").into(),
            kind: None,
            depth: 0,
        }
    }

    fn line(&self, cx: &App) -> impl IntoElement + use<> {
        let icon = self.kind.map(|kind| beside_words(kind.icon(cx)));
        h_flex()
            .flex_row_dir(cx)
            .flex_1()
            .min_w_0()
            .gap_2()
            .children(icon)
            .child(div().min_w_0().truncate().child(self.title.clone()))
    }
}

impl SearchableListItem for ThingChoice {
    type Value = Option<ThingNumber>;

    fn title(&self) -> SharedString {
        self.title.clone()
    }

    fn render(&self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let inside = rems(f32::from(self.depth) * STEP);
        h_flex()
            .flex_row_dir(cx)
            .flex_1()
            .min_w_0()
            .ps(inside, cx)
            .child(self.line(cx))
    }

    fn value(&self) -> &Option<ThingNumber> {
        &self.thing
    }
}

impl Inspector {
    /// Asks for the things of the scene when a value of this one can be another thing.
    pub(super) fn look_at_the_things(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Shows::Thing(shown) = &self.shows else {
            return;
        };
        let rows = shown.content.parts.iter();
        let mut rows = rows.flat_map(|part| part.rows.iter().chain(&part.more));
        if !rows.any(|row| matches!(row.field, Field::Thing { .. })) {
            self.things.reading = None;
            return;
        }
        let scene = shown.scene.clone();
        let question = ReadTree {
            scene: scene.clone(),
        };
        let scenes = self.project.read(cx).engine().read(cx).scenes().read(cx);
        let Some(tree) = scenes.ask(question) else {
            return;
        };
        self.things.reading = Some(cx.spawn_in(window, async move |this, cx| {
            let Ok(all) = tree.answer().await else {
                return;
            };
            // Fails when the panel is gone.
            drop(this.update_in(cx, |this, window, cx| {
                let things = &mut this.things;
                if things.scene.as_ref() == Some(&scene) && things.all == all {
                    return;
                }
                things.look = things.look.wrapping_add(1);
                (things.scene, things.all) = (Some(scene), all);
                this.fill(false, window, cx);
                cx.notify();
            }));
        }));
    }

    /// Says what the list of a value shows now.
    pub(super) fn thing_lines_of(&self, field: &Field) -> Option<ThingLines> {
        let Field::Thing { now, is_optional } = field else {
            return None;
        };
        Some(ThingLines {
            now: *now,
            is_optional: *is_optional,
            look: self.things.look,
        })
    }

    pub(super) fn thing_choices(&self, lines: ThingLines) -> Vec<ThingChoice> {
        let empty = lines.is_optional.then(ThingChoice::nothing);
        // The numbers of another scene are for other things.
        let is_here = match &self.shows {
            Shows::Thing(shown) => self.things.scene.as_ref() == Some(&shown.scene),
            _ => false,
        };
        let all = self.things.all.iter().filter(|_| is_here);
        empty.into_iter().chain(all.map(ThingChoice::of)).collect()
    }

    pub(super) fn thing_editor(
        key: Key,
        lines: ThingLines,
        all: Vec<ThingChoice>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Editor {
        let search = Rc::default();
        let items = Searched::new(all, &search, window, cx);
        let select = cx.new(|cx| {
            let mut select = SelectState::new(items, None, window, cx).searchable(true);
            select.set_selected_value(&lines.now, window, cx);
            select
        });
        // GPUI Kit does not tell that the list closes. It gives the keyboard back then.
        let closed = select.focus_handle(cx);
        let (is_closed, was_open) = (closed.clone(), Cell::new(false));
        let of_list = key.clone();
        let turns = cx.observe_in(&select, window, move |this, select, window, cx| {
            let is_open = select.focus_handle(cx) != is_closed;
            if was_open.replace(is_open) != is_open {
                this.put_back(&of_list, window, cx);
            }
        });
        let hears = cx.subscribe_in(
            &select,
            window,
            move |this, _, event: &SelectEvent<Searched<ThingChoice>>, window, cx| {
                let SelectEvent::Confirm(Some(thing)) = event else {
                    return;
                };
                this.point_to(&key, *thing, window, cx);
            },
        );
        Editor::Thing {
            list: List {
                select,
                closed,
                search,
            },
            lines,
            _hears: [turns, hears],
        }
    }

    /// Lets the value be another thing.
    fn point_to(
        &mut self,
        key: &Key,
        to: Option<ThingNumber>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(Field::Thing { now, is_optional }) = self.row(key).map(|row| &row.field) else {
            return;
        };
        let (now, is_optional) = (*now, *is_optional);
        if now == to {
            return;
        }
        let Some(to) = to else {
            return self.set(key, "None".to_owned(), window, cx);
        };
        let edit = |thing| SceneEdit::PointTo {
            things: vec![thing],
            part: key.part.as_str().into(),
            field: key.way.as_str().into(),
            to,
            is_optional,
        };
        self.change(key, edit, window, cx);
        // Until the scene has it, the field shows what the scene has.
        let (own, key) = (cx.weak_entity(), key.clone());
        window.defer(cx, move |window, cx| {
            // Fails when the panel is gone.
            drop(own.update(cx, |this, cx| this.put_back(&key, window, cx)));
        });
    }

    /// Lets the next click in the view answer this field, or not any more.
    fn point(
        &mut self,
        key: &Key,
        name: &SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let is_same = self.points_for.as_ref().is_some_and(|it| it.key == *key);
        self.stop_pointing(cx);
        // Only one of them can have the next click.
        for editor in self.editors.values() {
            if let Editor::Colour { picker, .. } = editor {
                picker.update(cx, Chooser::put_pipette_away);
            }
        }
        let Shows::Thing(shown) = &self.shows else {
            return;
        };
        if is_same {
            return;
        }
        let engine = self.project.read(cx).engine().clone();
        let answer = engine.update(cx, |engine, cx| {
            engine.begin_to_point(&shown.scene, name.clone(), cx)
        });
        let Some(answer) = answer else {
            return;
        };
        // Escape comes here or to the view then, and a tool that had the keyboard goes.
        let is_in_view = |context: &KeyContext| context.contains("SceneView");
        if !self.focus.contains_focused(window, cx)
            && !window.context_stack().iter().any(is_in_view)
        {
            self.focus.focus(window, cx);
        }
        let of_answer = key.clone();
        let answer = cx.spawn_in(window, async move |this, cx| {
            let picked = answer.await;
            // Fails when the panel is gone.
            drop(this.update_in(cx, |this, window, cx| {
                this.stop_pointing(cx);
                if let Ok(Picked::Thing(thing)) = picked {
                    this.point_to(&of_answer, Some(thing), window, cx);
                }
            }));
        });
        self.points_for = Some(PointsFor {
            key: key.clone(),
            _answer: answer,
        });
        cx.notify();
    }

    /// The next click in the view selects again. Returns whether it was for a field.
    pub(super) fn stop_pointing(&mut self, cx: &mut Context<Self>) -> bool {
        if self.points_for.take().is_none() {
            return false;
        }
        let engine = self.project.read(cx).engine().clone();
        engine.update(cx, Engine::end_pointing);
        cx.notify();
        true
    }

    /// Stops when the field for the click is not here any more.
    pub(super) fn stop_pointing_without_a_field(&mut self, cx: &mut Context<Self>) {
        let has_no_field = |it: &PointsFor| !self.editors.contains_key(&it.key);
        if self.points_for.as_ref().is_some_and(has_no_field) {
            self.stop_pointing(cx);
        }
    }

    pub(super) fn thing_field(
        &self,
        key: &Key,
        name: &SharedString,
        list: &List<ThingChoice>,
        lines: ThingLines,
        cx: &Context<Self>,
    ) -> AnyElement {
        // A search hides the line of the value too.
        let all = self.things.all.iter();
        let now = all.clone().find(|row| Some(row.info.thing) == lines.now);
        let placeholder = match (now, lines.now) {
            (Some(row), _) => scene_tree::title_of(row).0,
            // The things come in a moment.
            (None, Some(_)) => SharedString::default(),
            (None, None) => Text::new("inspector.things.none").into(),
        };
        let select = Select::new(&list.select)
            .id("thing")
            .small()
            .bg_field(cx)
            .placeholder(placeholder)
            .search_placeholder(Text::new("inspector.things.search"))
            .menu_width(rems(LIST))
            .accessibility_label(name.clone());
        let can_point = match &self.shows {
            Shows::Thing(shown) => {
                let engine = self.project.read(cx).engine().read(cx);
                engine.can_point(&shown.scene)
            }
            _ => false,
        };
        let points = self.points_for.as_ref().is_some_and(|it| it.key == *key);
        let (of_click, field) = (key.clone(), name.clone());
        let click = cx.listener(move |this, _, window, cx| {
            this.point(&of_click, &field, window, cx);
        });
        let point = Button::new("point")
            .flat(cx)
            .only_icon_in_row(IconName::Crosshair)
            .selected(points)
            .accessibility_label(Text::new("inspector.things.point_for").with(&[("name", name)]))
            .on_click(click);
        let point = if can_point {
            point.with_tip(Text::new("inspector.things.point"))
        } else {
            point.off_because(Some(Text::new("inspector.things.no_view")))
        };
        h_flex()
            .id("thing-field")
            .test_support()
            .flex_row_dir(cx)
            .w_full()
            .gap_1()
            .child(div().flex_1().min_w_0().child(select))
            .child(point)
            .into_any_element()
    }

    /// Lets Escape end the wait for a click before it does anything else in the panel.
    pub(super) fn hears_escape<E: InteractiveElement>(panel: E, cx: &Context<Self>) -> E {
        panel
            .capture_action(cx.listener(|this, _: &Escape, _, cx| {
                if this.stop_pointing(cx) {
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, _: &Cancel, _, cx| {
                if this.stop_pointing(cx) {
                    cx.stop_propagation();
                }
            }))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" && this.stop_pointing(cx) {
                    cx.stop_propagation();
                }
            }))
    }
}
