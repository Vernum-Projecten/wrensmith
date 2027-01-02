// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The tools for the handles in the 3D view: their commands, their keys and the bar over the picture.
//!
//! - `aim`: a camera or a light to where the view looks from
//! - `axes`: whose axes the handles follow
//! - `camera`: its way to what is selected
//! - `ground`: the way down for what is selected
//! - `line_up`: what is selected, beside each other
//! - `looks`: with light or without, and what shows beside the scene
//! - `mark`: where the axes of the world point
//! - `sides`: the side from which the view shows a scene, and its camera with the keys
//! - `snapping`: whether they go in steps, and how large
//! - `speed`: how fast the camera flies
//! - `steps`: the same with the keys, one step at a time
//! - `through`: looking through a camera of the scene

mod aim;
mod axes;
mod camera;
mod ground;
mod line_up;
mod looks;
mod mark;
mod sides;
mod snapping;
mod speed;
mod steps;
mod through;

pub(crate) use aim::item as item_for;
pub(crate) use camera::FocusOnSelection;
use gpui_kit::assets::IconName;
use gpui_kit::base::LogicalStyledExt;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::toolbar::{Toolbar, ToolbarGroup};
use gpui_kit::component::{ActiveTheme, Icon, Sizable, v_flex};
use gpui_kit::{
    Action, App, AvailableSpace, Bounds, ClickEvent, Context, Div, Entity, FocusHandle,
    InteractiveElement, IntoElement, ParentElement, Pixels, SharedString, Styled, Subscription,
    Window, actions, canvas, div, size,
};
pub(crate) use ground::PutOnTheGround;
pub(crate) use line_up::choice as to_line_up;
pub(crate) use looks::Wireframe;
pub(crate) use through::{BACK, LOOK, LookThroughCamera};
use wrensmith_link::message::{HandleTool, ViewChange};

use super::view::{KEY_CONTEXT, KEY_NAME, SceneView};
use crate::engine::{Aim, Engine, Eye, Looks, Sight, Tools};
use crate::language::Text;
use crate::menus::{self, MenuName, Menus, Place, State};
use crate::pieces::{Flat, WithTip};
use crate::project::Project;
use crate::theme::scaled;

actions!(
    scene,
    [
        /// Lets a click only select.
        SelectTool,
        /// Shows the handles that move things.
        MoveTool,
        /// Shows the handles that turn things.
        TurnTool,
        /// Shows the handles that make things larger and smaller.
        ScaleTool,
    ]
);

/// One tool, for its button, its command and its key.
struct Tool {
    does: HandleTool,
    id: &'static str,
    name: Text,
    icon: IconName,
    key: &'static str,
    action: Box<dyn Action>,
}

fn all() -> [Tool; 4] {
    [
        Tool {
            does: HandleTool::Select,
            id: "select",
            name: Text::new("tools.select"),
            icon: IconName::MousePointer2,
            key: "q",
            action: Box::new(SelectTool),
        },
        Tool {
            does: HandleTool::Move,
            id: "move",
            name: Text::new("tools.move"),
            icon: IconName::Move,
            key: "w",
            action: Box::new(MoveTool),
        },
        Tool {
            does: HandleTool::Turn,
            id: "turn",
            name: Text::new("tools.turn"),
            icon: IconName::RotateCw,
            key: "e",
            action: Box::new(TurnTool),
        },
        Tool {
            does: HandleTool::Scale,
            id: "scale",
            name: Text::new("tools.scale"),
            icon: IconName::MoveDiagonal,
            key: "r",
            action: Box::new(ScaleTool),
        },
    ]
}

pub(crate) fn add_items(menus: &mut Menus) {
    for (order, tool) in (10..).step_by(10).zip(all()) {
        menus.shortcut(tool.key, tool.action.boxed_clone(), KEY_CONTEXT);
        menus.boxed_item(Place(MenuName::Edit, 40, order), tool.name, tool.action);
    }
    axes::add_items(menus);
    snapping::add_items(menus);
    camera::add_items(menus);
    steps::add_items(menus);
    line_up::add_items(menus);
    ground::add_items(menus);
    aim::add_items(menus);
    looks::add_items(menus);
    through::add_items(menus);
    sides::add_items(menus);
    speed::add_items(menus);
}

/// Says why one of the commands can do nothing now.
pub(crate) fn why_not(action: &dyn Action) -> Option<Text> {
    let is_tool = all().iter().any(|tool| tool.action.partial_eq(action));
    let why = (is_tool || axes::is_one(action) || snapping::is_one(action))
        .then(|| Text::new("tools.why_no_tool"));
    why.or_else(|| steps::why_not(action))
        .or_else(|| camera::why_not(action))
        .or_else(|| ground::why_not(action))
        .or_else(|| aim::why_not(action))
        .or_else(|| line_up::why_not(action))
        .or_else(|| looks::why_not(action))
        .or_else(|| through::why_not(action))
        .or_else(|| sides::why_not(action))
        .or_else(|| speed::is_one(action).then(|| Text::new("tools.why_no_side")))
}

/// Says why one of them does nothing with what is selected, although the window hears it.
pub(crate) fn why_not_now(action: &dyn Action, engine: &Engine) -> Option<Text> {
    steps::why_not_now(action, engine)
}

/// Lets a window hear the commands for the scene in its view. Only the camera moves where no handles are.
pub(crate) fn handle<E: InteractiveElement>(element: E, project: &Entity<Project>, cx: &App) -> E {
    let engine = project.read(cx).engine();
    if !engine.read(cx).is_in_view() {
        return element;
    }
    let element = camera::handle(element, engine);
    let element = match engine.read(cx).looks() {
        Some(looks) => looks::handle(element, looks, engine),
        None => element,
    };
    let sight = engine.read(cx).sight();
    let element = sides::handle(element, sight.is_none(), engine);
    let of_window = engine.read(cx);
    let scene = of_window.scene_in_view();
    let aim = scene.and_then(|scene| of_window.aim(scene));
    let now = scene.and_then(|scene| of_window.through(scene));
    let selected = scene.and_then(|scene| of_window.selected(scene).first().copied());
    let camera = selected.filter(|_| aim == Some(Aim::Camera));
    let element = through::handle(element, camera, now, engine);
    let count = scene.map_or(0, |scene| of_window.selected(scene).len());
    let element = aim::handle(element, aim, engine);
    let element = line_up::handle(element, count, engine);
    let Some(now) = engine.read(cx).tools().tool else {
        return element;
    };
    let element = speed::handle(element, engine);
    let element = all().into_iter().fold(element, |element, tool| {
        let does = tool.does;
        on(element, tool.action.as_ref(), engine, move |engine, cx| {
            engine.change_view(ViewChange::Tool(does), cx);
        })
    });
    let element = axes::handle(element, engine);
    let element = snapping::handle(element, engine);
    let of_window = engine.read(cx);
    let scene = of_window.scene_in_view();
    let is_empty = |scene| of_window.selected(scene).is_empty() && !of_window.can_be_chosen(scene);
    if scene.is_none_or(is_empty) {
        return element;
    }
    let element = ground::handle(element, engine);
    steps::handle(element, now, engine, cx)
}

/// Does something for a command, or hands the key on while the camera flies with it.
fn on<E: InteractiveElement>(
    element: E,
    action: &dyn Action,
    engine: &Entity<Engine>,
    what: impl Fn(&mut Engine, &mut Context<Engine>) + 'static,
) -> E {
    let engine = engine.clone();
    element.on_boxed_action(action, move |_, _, cx| {
        if engine.read(cx).is_busy() {
            cx.propagate();
        } else {
            engine.update(cx, |engine, cx| what(engine, cx));
        }
    })
}

/// Draws a window again when the tools can do something else than before, and marks the tool in the menus.
pub(crate) fn follow<V: 'static>(
    project: &Entity<Project>,
    window: &mut Window,
    cx: &mut Context<V>,
) -> [Subscription; 2] {
    let engine = project.read(cx).engine().clone();
    let of_window = engine.clone();
    let mut last = None;
    [
        cx.observe_in(&engine, window, move |_, engine, window, cx| {
            let engine = engine.read(cx);
            let selected = engine.scene_in_view().map(|scene| engine.selected(scene));
            // With three, everything can be lined up.
            let count = selected.map_or(0, |it| it.len().min(3));
            let now = (engine.tools(), engine.looks(), engine.sight());
            let scene = engine.scene_in_view();
            let aim = scene.and_then(|scene| engine.aim(scene));
            let camera = scene.and_then(|scene| engine.selected(scene).first().copied());
            let camera = camera.filter(|_| aim == Some(Aim::Camera));
            let through = scene.and_then(|scene| engine.through(scene));
            let what = (now, count, aim, camera, through);
            if last.replace(what) != Some(what) {
                mark_items(now, window, cx);
                cx.notify();
            }
        }),
        cx.observe_window_activation(window, move |_, window, cx| {
            let engine = of_window.read(cx);
            let now = (engine.tools(), engine.looks(), engine.sight());
            mark_items(now, window, cx);
        }),
    ]
}

fn mark_items(
    (now, looks, sight): (Tools, Option<Looks>, Option<Sight>),
    window: &Window,
    cx: &mut App,
) {
    if window.is_window_active() {
        let marks = all().into_iter().map(|tool| {
            let checked = now.tool == Some(tool.does);
            (tool.action, State { checked, off: None })
        });
        let axes = axes::marks(now.tool.map(|_| now.space));
        let marks = marks.chain(axes).chain(snapping::marks(&now));
        let marks = marks.chain(sides::marks(sight)).chain(speed::marks(sight));
        menus::mark(marks.chain(looks::marks(looks)).collect(), cx);
    }
}

/// Shows whether a button of the bar is on. The usual colour of a main button is too dark for a shape on a dark bar.
fn marked(button: Button, is_on: bool, cx: &App) -> Button {
    let button = button.aria_selected(is_on);
    if is_on {
        button.primary().bg(cx.theme().primary)
    } else {
        button.flat(cx)
    }
}

/// How high a view is that has room for the mark below the bars, in the pixels of the designs. Without it, the menus and
/// the keys do the same.
const HIGH: f32 = 210.;

/// What the parts over the picture show.
#[derive(Clone, Copy)]
pub(super) struct Over {
    pub(super) tools: Tools,
    pub(super) looks: Looks,
    pub(super) sight: Option<Sight>,
    pub(super) eye: Eye,
}

/// Makes what lies over the picture: the tools where a line begins, how the view shows the scene at its end, and the
/// mark of the axes below.
///
/// The second bar is one button when both do not fit beside each other. The tools show their values only as long as they
/// fit on one line, because more lines would cover the view of somebody with large text. How wide they are depends on the language, the
/// size of the text and the steps, so they are measured. A low view has no room for two lines and that button. The
/// axes and the steps are in the Edit menu then, and one line has the tools and the button.
pub(super) fn over(
    now: Over,
    view: &Entity<SceneView>,
    focus: &FocusHandle,
) -> impl IntoElement + use<> {
    let (view, focus) = (view.clone(), focus.clone());
    let place = move |bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App| {
        let both = view.update(cx, |_, cx| {
            let tools = over_the_picture(tools(now.tools, true, &focus, cx), cx);
            let looks = looks::bar(now.looks, now.sight, false, &focus, cx);
            [tools, over_the_picture(looks, cx)]
        });
        let natural = size(AvailableSpace::MaxContent, AvailableSpace::MaxContent);
        let [of_tools, of_looks] = both.map(|bar| {
            let mut bar = bar.into_any_element();
            bar.layout_as_root(natural, window, cx).width
        });
        let wide = bounds.size.width - scaled(2. * EDGE, cx);
        let has_words = of_tools <= wide;
        let is_small = of_tools + scaled(BESIDE, cx) + of_looks > wide;
        let is_low = is_small && {
            let [above, button] = view.update(cx, |_, cx| {
                let tools = tools(now.tools, has_words, &focus, cx);
                let looks = looks::bar(now.looks, now.sight, true, &focus, cx);
                [tools, looks].map(|bar| over_the_picture(bar, cx))
            });
            let button = button
                .into_any_element()
                .layout_as_root(natural, window, cx);
            let lines = size(AvailableSpace::Definite(wide), AvailableSpace::MaxContent);
            let above = above.into_any_element().layout_as_root(lines, window, cx);
            let needed = above.height + button.height + scaled(3. * EDGE, cx);
            of_tools + scaled(BESIDE, cx) + button.width > wide && needed > bounds.size.height
        };
        let has_mark = bounds.size.height >= scaled(HIGH, cx);
        let mut all = view.update(cx, |_, cx| {
            bars(&now, [has_words, is_small, is_low, has_mark], &focus, cx).into_any_element()
        });
        let space = bounds.size.map(AvailableSpace::Definite);
        all.prepaint_as_root(bounds.origin, space, window, cx);
        all
    };
    canvas(place, |_, mut all, window, cx| all.paint(window, cx))
        .absolute()
        .inset_0()
        .size_full()
}

/// How far the bars are from the edge of the view and from what is below them, in the pixels of the designs.
const EDGE: f32 = 10.;
/// How near the two bars come to each other.
const BESIDE: f32 = 4.;

/// Makes a bar with the little room around its buttons that the designs have.
fn row(id: &'static str, cx: &App) -> Toolbar {
    let between = scaled(2., cx);
    Toolbar::new(id).min_h_0().p(between).gap(between)
}

fn bars(
    now: &Over,
    [has_words, is_small, is_low, has_mark]: [bool; 4],
    focus: &FocusHandle,
    cx: &Context<SceneView>,
) -> impl IntoElement + use<> {
    let has_tools = now.tools.tool.is_some();
    let tools = has_tools.then(|| {
        let bar = if is_low {
            let button = looks::one(now.looks, now.sight, focus, cx);
            row("tools", cx)
                .content(choice(now.tools, cx))
                .content(button)
        } else {
            tools(now.tools, has_words, focus, cx)
        };
        over_the_picture(bar, cx)
    });
    let looks = (!is_low || tools.is_none()).then(|| {
        let looks = looks::bar(now.looks, now.sight, is_small, focus, cx);
        over_the_picture(looks, cx)
    });
    // Without the room for both, the second one goes below the first. Between them the pointer reaches the view.
    let bars = div()
        .w_full()
        .flex()
        .flex_row_dir(cx)
        .flex_wrap()
        .items_start()
        .justify_between()
        .gap_x(scaled(BESIDE, cx))
        .gap_y(scaled(EDGE, cx))
        .child(div().max_w_full().children(tools))
        .children(looks);
    let mark = now.sight.filter(|_| has_mark);
    let mark = mark.map(|sight| mark::mark(now.eye, sight.side, cx));
    v_flex()
        .w_full()
        .p(scaled(EDGE, cx))
        .gap(scaled(EDGE, cx))
        .child(bars)
        .child(div().flex().flex_row_dir(cx).justify_end().children(mark))
}

/// Makes words that keep the room of the longest ones, so that nothing beside them moves when they change.
fn steady(now: impl Into<SharedString>, all: impl IntoIterator<Item = SharedString>) -> Div {
    let one = |words: SharedString| {
        let one = div().col_start(1).row_start(1).whitespace_nowrap();
        one.child(words)
    };
    div()
        .grid()
        .grid_cols(1)
        .children(all.into_iter().map(|words| one(words).invisible()))
        .child(one(now.into()))
}

fn over_the_picture(bar: Toolbar, cx: &App) -> Div {
    div()
        // The view behind it hears nothing of the pointer.
        .occlude()
        .max_w_full()
        .bg(cx.theme().popover)
        .text_color(cx.theme().popover_foreground)
        .border_1()
        .border_color(cx.theme().border)
        .rounded(cx.theme().radius_lg)
        .shadow_md()
        .child(bar)
}

/// Makes the buttons of the four tools, of which one is chosen.
fn choice(now: Tools, cx: &Context<SceneView>) -> ToolbarGroup {
    let group = ToolbarGroup::new("tool")
        .label(Text::new("tools.tools"))
        .flex()
        .flex_row_dir(cx)
        .gap(scaled(2., cx));
    all().into_iter().fold(group, |group, tool| {
        let is_chosen = now.tool == Some(tool.does);
        let icon = Icon::new(tool.icon);
        let icon = if is_chosen {
            icon
        } else {
            icon.text_color(cx.theme().muted_foreground)
        };
        let button = Button::new(tool.id)
            .small()
            .size(scaled(28., cx))
            .icon(icon)
            .accessibility_label(tool.name)
            .with_tip_and_keys(tool.name, tool.action.as_ref(), KEY_NAME)
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                let tool = ViewChange::Tool(tool.does);
                this.engine
                    .update(cx, |engine, cx| engine.change_view(tool, cx));
                if !event.is_keyboard() {
                    // The next key belongs to the view.
                    this.focus.focus(window, cx);
                }
            }));
        group.content(marked(button, is_chosen, cx))
    })
}

fn tools(now: Tools, has_words: bool, focus: &FocusHandle, cx: &Context<SceneView>) -> Toolbar {
    // In a narrow view the rest goes on in the next line.
    snapping::buttons(now, has_words, focus, cx)
        .into_iter()
        .fold(
            row("tools", cx)
                .flex_wrap()
                .content(choice(now, cx))
                .content(axes::button(now.space, has_words, focus, cx)),
            Toolbar::content,
        )
}
