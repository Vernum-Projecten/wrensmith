// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The 3D view of one scene.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::base::TestSupportExt;
use gpui_kit::component::menu::ShowContextMenu;
use gpui_kit::component::{ActiveTheme, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    AnyElement, App, AppContext, Bounds, Context, Corners, CursorStyle, DevicePixels, Entity,
    FocusHandle, Focusable, HitboxBehavior, InteractiveElement, IntoElement, ParentElement, Pixels,
    Point, Render, RenderImage, Role, ScaledPixels, ScrollHandle, Size, StatefulInteractiveElement,
    Styled, Subscription, Task, Window, canvas, div, point, relative, rems,
};
use wrensmith_link::message::{PathInProject, PixelArea, PixelSize, Position, ViewSize};

use super::add::{self, AddHere};
use super::compare::{self, Comparing, LookAgain};
use super::inputs::{self, Held};
use super::open::{Opened, has_work, send_typed};
use super::unsaved::{self, Closes};
use super::{name, small, things, through, tools};
use crate::engine::{Engine, Seen, Status};
use crate::language::Text;
use crate::panels::documents::{Document, Then};
use crate::pieces::LINE_ROOM;
use crate::project::Project;
use crate::window::reading;

/// The name of the view for its keys. A tip asks with this one, and never with a condition.
pub(super) const KEY_NAME: &str = "SceneView";

/// Where the keys of the view count. A text field over it keeps its own.
pub(super) const KEY_CONTEXT: &str = "SceneView && !Input";

/// The tab of one scene.
pub(super) struct SceneView {
    pub(super) project: Entity<Project>,
    pub(super) engine: Entity<Engine>,
    pub(super) scene: PathInProject,
    pub(super) focus: FocusHandle,
    /// The tab is in front of the others.
    is_in_front: bool,
    /// The picture on the screen. It stays while the engine starts again.
    pub(super) picture: Option<Arc<RenderImage>>,
    /// Where in it the small picture of a camera is.
    pub(super) small_at: Option<PixelArea>,
    pub(super) held: Held,
    /// Where the words about the file are, when they need more room than there is.
    pub(super) words: ScrollHandle,
    /// What the scene and its file have that differs, while another program has the file changed.
    pub(super) comparing: Entity<Comparing>,
    /// The same for the words about what is hidden.
    pub(super) about_hidden: ScrollHandle,
    pub(super) about_pointing: ScrollHandle,
    /// Where the line itself is, when it scrolls with its buttons.
    line_place: ScrollHandle,
    /// Where the keyboard opens the menu.
    pub(super) middle: Rc<Cell<Point<Pixels>>>,
    /// The place in the scene of the last right click, for what comes there.
    pub(super) clicked: Option<Task<Option<Position>>>,
    /// How large the view is, for what has to fit over it.
    pub(super) room: Rc<Cell<Size<Pixels>>>,
    _changes: Vec<Subscription>,
}

impl SceneView {
    pub(super) fn new(
        project: Entity<Project>,
        scene: PathInProject,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let engine = project.read(cx).engine().clone();
        let screen = engine.read(cx).screen().clone();
        let camera = engine.read(cx).camera().clone();
        let scenes = engine.read(cx).scenes().clone();
        let focus = cx.focus_handle();
        let comparing = cx.new(|cx| Comparing::new(scenes.clone(), scene.clone(), cx));
        let closes = (engine.clone(), scene.clone());
        let keys = (engine.clone(), focus.clone());
        Self {
            _changes: vec![
                cx.observe_in(&engine, window, |this, engine, window, cx| {
                    if engine.read(cx).is_free() {
                        this.tell(window, cx);
                    }
                    cx.notify();
                }),
                cx.observe_in(&screen, window, |this, _, window, cx| {
                    this.take_picture(window, cx);
                }),
                cx.observe(&scenes, |_, _, cx| cx.notify()),
                cx.observe(&comparing, |_, _, cx| cx.notify()),
                cx.subscribe_in(
                    &comparing,
                    window,
                    |this, comparing, _: &LookAgain, window, cx| {
                        compare::show(comparing, &this.focus, window, cx);
                    },
                ),
                // The mark of the axes turns with it.
                cx.observe(&camera, |_, _, cx| cx.notify()),
                // The project can be trusted while this tab is open.
                cx.observe(&project, |_, _, cx| cx.notify()),
                cx.observe_window_visibility(window, |this, _, window, cx| {
                    this.tell(window, cx);
                }),
                // NOTE: gpui 0.3.0, `App::notify`: a view that is told while the window draws is not drawn again,
                // and the window tells about the focus then.
                cx.on_focus_in(&focus, window, |_, window, cx| {
                    cx.defer_in(window, Self::tell);
                }),
                // The buttons over the picture are in the same part, and their keys are not for the engine.
                cx.on_focus(&focus, window, |_, window, cx| {
                    cx.defer_in(window, Self::tell_focus);
                }),
                cx.on_blur(&focus, window, Self::tell_focus),
                // A key that is for a command comes to no other listener.
                cx.intercept_keystrokes(move |_, window, cx| {
                    let (engine, focus) = &keys;
                    if focus.is_focused(window) {
                        engine.update(cx, Engine::begin_gesture);
                    }
                }),
                cx.on_release_in(window, move |this, window, cx| {
                    this.drop_picture(window);
                    let (engine, scene) = &closes;
                    let scenes = engine.read(cx).scenes().clone();
                    drop(send_typed(&scenes, None, cx));
                    engine.update(cx, |engine, cx| engine.close(scene, cx));
                }),
            ],
            project,
            engine,
            scene,
            focus,
            is_in_front: false,
            picture: None,
            small_at: None,
            held: Held::default(),
            words: ScrollHandle::default(),
            comparing,
            about_hidden: ScrollHandle::default(),
            about_pointing: ScrollHandle::default(),
            line_place: ScrollHandle::default(),
            middle: Rc::default(),
            clicked: None,
            room: Rc::default(),
        }
    }

    /// Lets the engine draw for this view, or not when nobody sees it. Two views can stand beside
    /// each other, and then the one with the focus has it.
    pub(super) fn tell(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let is_seen = self.is_in_front && window.is_visible();
        let is_in_use = self.focus.contains_focused(window, cx);
        let scene = &self.scene;
        self.engine.update(cx, |engine, cx| {
            if !is_seen {
                engine.hide(scene, cx);
            } else if is_in_use || engine.is_free() {
                engine.show(scene, cx);
            }
        });
        self.tell_focus(window, cx);
    }

    fn take_picture(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let scene = &self.scene;
        let screen = self.engine.read(cx).screen().clone();
        let new = screen.update(cx, |screen, _| screen.picture_of(scene));
        if let Some((new, small_at)) = new {
            self.drop_picture(window);
            (self.picture, self.small_at) = (Some(new), small_at);
            cx.notify();
        }
    }

    fn drop_picture(&mut self, window: &mut Window) {
        if let Some(old) = self.picture.take()
            && let Err(error) = window.drop_image(old)
        {
            tracing::warn!(%error, "a picture stays on the graphics card");
        }
    }

    /// Whether the picture shows the scene as it is, and is not from an engine that is gone.
    pub(super) fn is_live(&self, cx: &App) -> bool {
        let engine = self.engine.read(cx);
        self.picture.is_some()
            && matches!(engine.status(&self.scene, cx), Status::IsOpen { .. })
            && engine.screen().read(cx).shows(&self.scene)
    }

    /// Returns the one line over the picture that matters most.
    fn line_over_it(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        // Two of them would cover a small view.
        let other = self.about_the_click(window, cx);
        let other = other.or_else(|| self.about_the_file(window, cx));
        let other = other.or_else(|| self.about_the_circle(window, cx));
        if let Some(through) = self.about_the_camera_of_the_view(other.is_some(), window, cx) {
            // The way back stays in sight, and what is above it scrolls when there is too little room.
            let other = other.map(|other| v_flex().w_full().min_h_0().child(other));
            let way_back = div().w_full().flex_shrink_0().child(through);
            let both = v_flex().w_full().min_h_0().children(other).child(way_back);
            return Some(both.into_any_element());
        }
        other
            // This one has the button that shows everything again.
            .or_else(|| self.about_the_hidden(window, cx))
            .or_else(|| self.about_the_cameras(window, cx))
    }
}

impl Focusable for SceneView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Document for SceneView {
    fn is_unsaved(&self, cx: &App) -> bool {
        let scenes = self.engine.read(cx).scenes().read(cx);
        let is_unsaved =
            matches!(scenes.get(&self.scene), Some(Opened::IsOpen(state)) if has_work(state));
        is_unsaved || scenes.has_typed(&self.scene)
    }

    fn before_close(&mut self, then: Then, window: &mut Window, cx: &mut Context<Self>) {
        let (project, scene) = (self.project.clone(), self.scene.clone());
        // The question reads this view.
        window.defer(cx, move |window, cx| {
            unsaved::ask(&project, Closes::Tab(scene), window, cx, then);
        });
    }

    fn set_seen(&mut self, is_seen: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.is_in_front = is_seen;
        if !is_seen {
            // A large picture would stay in the memory for each open tab.
            self.drop_picture(window);
            self.held = Held::default();
        }
        self.tell(window, cx);
    }
}

impl SceneView {
    /// Draws the newest picture, and tells the engine how large the next one has to be.
    fn measured(&self, has_small: bool, cx: &Context<Self>) -> impl Styled + IntoElement + use<> {
        let picture = self.picture.clone();
        let own = cx.entity();
        let (engine, scene) = (self.engine.clone(), self.scene.clone());
        let (middle, room) = (Rc::clone(&self.middle), Rc::clone(&self.room));
        let (drawn, screen) = (cx.weak_entity(), self.engine.read(cx).screen().clone());
        canvas(
            move |bounds, window, cx| {
                middle.set(bounds.center());
                if room.replace(bounds.size) != bounds.size {
                    let drawn = drawn.clone();
                    // Fails when the tab closed in the meantime.
                    cx.defer(move |cx| drop(drawn.update(cx, |_, cx| cx.notify())));
                }
                // The card of the small picture says right after this whether it goes somewhere else.
                let small = engine.read(cx).small_at().filter(|_| has_small);
                if let Some(size) = view_size(bounds, window.scale_factor())
                    && let size = size.with_camera(small)
                    && engine.read(cx).needs_size(&scene, size)
                {
                    engine.update(cx, |engine, cx| engine.resize(size, cx));
                }
                window.insert_hitbox(bounds, HitboxBehavior::Normal)
            },
            move |bounds, hitbox, window, cx| {
                inputs::listen(&own, &hitbox, window);
                if let Some(picture) = picture {
                    let place = paint(Arc::clone(&picture), bounds, window);
                    let seen = Seen {
                        picture,
                        place,
                        view: hitbox,
                    };
                    screen.update(cx, |screen, _| screen.is_seen(seen));
                }
            },
        )
    }
}

impl Render for SceneView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_live = self.is_live(cx);
        let label = Text::new("scene.view").with(&[("name", &name(&self.scene))]);
        let small = self.small(cx);
        let measured = self.measured(small.is_some(), cx);
        let engine = self.engine.read(cx);
        let points = engine.points_for(&self.scene).is_some();
        let looks = engine
            .looks()
            // No tool counts while the next click is for a field, and a small view has room for the things then.
            .filter(|_| is_live && !points && engine.has_in_view(&self.scene));
        let over = looks.map(|looks| tools::Over {
            tools: engine.tools(),
            looks,
            sight: engine.sight(),
            eye: *engine.camera().read(cx),
        });
        let is_through = is_live && self.engine.read(cx).through(&self.scene).is_some();
        let line = self.line_over_it(window, cx);
        let card = self.card(line.is_some(), window, cx);
        let has_card = card.is_some();
        let small = small.filter(|_| !has_card);
        let line = line.or_else(|| {
            small.as_ref()?;
            self.about_the_room(window, cx)
        });
        // The card keeps the other half of a small view, and that can be too little for two buttons.
        let line = line.map(|line| {
            if has_card {
                let whole = reading::whole("line-place", line, &self.line_place);
                whole.max_h(rems(LINE_ROOM)).into_any_element()
            } else {
                line
            }
        });
        let view = things::handle_clipboard(div(), &self.project, cx)
            .key_context(KEY_NAME)
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &ShowContextMenu, window, cx| {
                this.open_menu_with_a_key(window, cx);
            }))
            .on_action(cx.listener(|this, _: &AddHere, window, cx| {
                add::open_here(&this.project, this.clicked.take(), window, cx);
            }))
            .on_key_down(cx.listener(Self::key_down))
            .on_key_up(cx.listener(|this, event, _, cx| this.key_up(event, cx)))
            .on_modifiers_changed(cx.listener(|this, event, _, cx| this.modifiers(event, cx)))
            .size_full()
            .relative()
            .bg(cx.theme().tab_bar)
            .child(
                div()
                    .id("view")
                    .test_support()
                    .role(Role::Canvas)
                    .aria_label(label)
                    .absolute()
                    .inset_0()
                    .child(measured.size_full())
                    .when(points, |view| view.cursor(CursorStyle::Crosshair))
                    // An old picture is no scene that a person can work in.
                    .when(!is_live, |view| view.opacity(0.35)),
            )
            .children(card);
        // The bar is beside the view for the keyboard, so the engine hears no key that is for a button.
        let view = div()
            .flex_1()
            .w_full()
            .min_h_0()
            .relative()
            .child(view)
            .children(over.map(|over| tools::over(over, &cx.entity(), &self.focus)))
            .child(
                // It lies over the picture, so nothing moves when a line comes or goes.
                v_flex()
                    .absolute()
                    .inset_0()
                    .justify_end()
                    .children(small.map(small::in_the_corner))
                    .child(
                        v_flex()
                            .w_full()
                            .max_h(relative(if has_card { 0.5 } else { 1. }))
                            .children(line),
                    ),
            )
            .children(is_through.then(|| through::frame(cx)));
        v_flex()
            .relative()
            .size_full()
            .child(self.save_news(cx))
            .child(view)
    }
}

/// Returns the pixels of the screen that the view covers, when it covers any.
fn view_size(bounds: Bounds<Pixels>, scale: f32) -> Option<ViewSize> {
    let Size { width, height } = pixels(bounds, scale);
    ViewSize::new(PixelSize::new(width, height)?, scale)
}

/// Returns the whole pixel that GPUI puts an edge on.
///
/// NOTE: gpui 0.3.0, `util::round_to_device_pixel`: one that lies in the middle goes towards zero.
fn snapped(edge: Pixels, scale: f32) -> ScaledPixels {
    let exact = f32::from(edge) * scale;
    ScaledPixels((exact.abs() - 0.5).ceil().copysign(exact))
}

/// Counts the pixels between the edges.
fn pixels(bounds: Bounds<Pixels>, scale: f32) -> Size<u32> {
    Size {
        width: between(bounds.left(), bounds.right(), scale),
        height: between(bounds.top(), bounds.bottom(), scale),
    }
}

/// Counts the pixels from one edge to another one.
pub(super) fn between(from: Pixels, to: Pixels, scale: f32) -> u32 {
    let whole = |edge: Pixels| i32::from(DevicePixels::from(snapped(edge, scale)));
    u32::try_from(whole(to).saturating_sub(whole(from))).unwrap_or(0)
}

/// Paints the picture over the whole view, and returns where all of it stands. One of another size keeps its form, and
/// loses a part of its edges until the next one comes.
fn paint(picture: Arc<RenderImage>, bounds: Bounds<Pixels>, window: &mut Window) -> Bounds<Pixels> {
    let size = picture.size(0);
    let view = pixels(bounds, window.scale_factor()).map(DevicePixels::from);
    let whole = if size == view {
        bounds
    } else {
        cover(size, bounds)
    };
    let painted = window.paint_image(bounds, whole, Corners::default(), picture, 0, false);
    if let Err(error) = painted {
        tracing::error!(%error, "a picture of the scene was not painted");
    }
    whole
}

/// Returns the smallest place in the form of the picture that leaves no part of the view free.
fn cover(picture: Size<DevicePixels>, view: Bounds<Pixels>) -> Bounds<Pixels> {
    let count = |pixels: DevicePixels| f64::from(i32::from(pixels).max(1));
    let (width, height) = (count(picture.width), count(picture.height));
    let ratio = |room: Pixels, count: f64| f64::from(f32::from(room)) / count;
    let larger = ratio(view.size.width, width).max(ratio(view.size.height, height));
    let size = Size {
        width: Pixels::from(width * larger),
        height: Pixels::from(height * larger),
    };
    let room = view.size - size;
    Bounds::new(view.origin + point(room.width / 2., room.height / 2.), size)
}

#[cfg(test)]
#[expect(clippy::disallowed_methods, reason = "a view has its size in pixels")]
mod tests {
    use gpui_kit::{Bounds, DevicePixels, Size, point, px, size};

    use super::{cover, pixels};

    fn device(width: i32, height: i32) -> Size<DevicePixels> {
        size(DevicePixels::from(width), DevicePixels::from(height))
    }

    /// GPUI rounds the edges, so a view of one width can cover a pixel more or less.
    #[test]
    fn a_picture_has_the_pixels_between_the_edges_of_the_view() {
        let at = |x: f32| Bounds::new(point(px(x), px(0.)), size(px(100.4), px(50.)));
        assert_eq!(pixels(at(0.), 1.).width, 100);
        assert_eq!(pixels(at(0.2), 1.).width, 101);
        assert_eq!(pixels(at(0.), 1.5).width, 151);
        assert_eq!(pixels(at(0.), 2.).height, 100);
        let nothing = Bounds::new(point(px(9.), px(9.)), size(px(0.), px(-4.)));
        assert_eq!(pixels(nothing, 2.), size(0, 0));
    }

    #[test]
    fn a_picture_of_another_size_leaves_no_stripe_and_keeps_its_form() {
        let view = Bounds::new(point(px(10.), px(20.)), size(px(300.), px(200.)));
        for (width, height) in [(300, 200), (200, 200), (400, 100), (1, 9_000)] {
            let whole = cover(device(width, height), view);
            assert!(whole.left() <= view.left() + px(0.01), "{whole:?}");
            assert!(whole.right() >= view.right() - px(0.01), "{whole:?}");
            assert!(whole.top() <= view.top() + px(0.01), "{whole:?}");
            assert!(whole.bottom() >= view.bottom() - px(0.01), "{whole:?}");
            let middle = whole.center() - view.center();
            assert!(middle.x.abs() < px(0.1) && middle.y.abs() < px(0.1));
        }
    }
}
