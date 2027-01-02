// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a person does in the 3D view, on its way to the engine: the pointer, the keys and the
//! wheel.
//!
//! The keys of the app come first, so Tab still leaves the view and a menu key still opens its
//! menu. The engine hears only the others.

use gpui_kit::{
    Bounds, Context, Entity, Hitbox, KeyDownEvent, KeyUpEvent, ModifiersChangedEvent, MouseButton,
    MouseDownEvent, MouseExitEvent, MouseMoveEvent, MouseUpEvent, NavigationDirection, Pixels,
    ScrollDelta, ScrollEvent, Window, rems,
};
use wrensmith_link::message::{Button, Input, InputNumber, Key, Modifiers, Point, Scroll};

use super::keys::{digit, key};
use super::view::SceneView;
use crate::engine::{Needs, in_order};

/// How far the pointer may move during a click, in root sizes.
const CLICK: f32 = 0.25;

/// What the engine believes about the pointer and the keys.
#[derive(Debug, Default)]
pub(super) struct Held {
    is_inside: bool,
    /// As long as one is down, the view follows the pointer outside too.
    buttons: Vec<MouseButton>,
    /// The press of the left button that is down.
    drag: Option<InputNumber>,
    /// Where the right button went down, as long as that can become a click.
    right_click: Option<gpui_kit::Point<Pixels>>,
    /// Whether GPUI knows when none is down. On Wayland it forgets the others when one goes up.
    are_buttons_known: bool,
    keys: Vec<Key>,
    /// What was down the last time that GPUI said it.
    modifiers: gpui_kit::Modifiers,
}

impl SceneView {
    fn give(&self, input: Input, cx: &Context<Self>) -> Option<InputNumber> {
        self.engine.read(cx).input(&self.scene, input)
    }

    fn pointer(&mut self, at: gpui_kit::Point<Pixels>, place: Place, cx: &Context<Self>) {
        // The engine begins to fly with the first move that it hears of.
        if self.held.right_click.is_some() {
            return;
        }
        if !self.held.buttons.is_empty() || (place.is_over && self.is_live(cx)) {
            self.held.is_inside = true;
            if let Some(to) = point_in(at, place.bounds, place.scale) {
                self.give(Input::PointerMoved { to }, cx);
            }
        } else {
            self.pointer_left(cx);
        }
    }

    fn pointer_left(&mut self, cx: &Context<Self>) {
        if self.held.buttons.is_empty() && std::mem::take(&mut self.held.is_inside) {
            self.give(Input::PointerLeft {}, cx);
        }
    }

    fn press(&mut self, button: MouseButton, down: bool, cx: &mut Context<Self>) {
        self.held.buttons.retain(|held| *held != button);
        if down {
            self.held.buttons.push(button);
        }
        self.tell_busy(cx);
        self.held.are_buttons_known = down;
        let button = match button {
            MouseButton::Left => Button::Left,
            MouseButton::Right => Button::Right,
            MouseButton::Middle => Button::Middle,
            MouseButton::Navigate(NavigationDirection::Back) => Button::Back,
            MouseButton::Navigate(NavigationDirection::Forward) => Button::Forward,
        };
        let number = self.give(Input::Button { button, down }, cx);
        if button != Button::Left {
            return;
        }
        // The desk makes one edit of a whole drag.
        let scenes = self.engine.read(cx).scenes().read(cx);
        if down {
            self.held.drag = number;
            if let Some(press) = number {
                scenes.drag_begins(press, self.held.modifiers.shift);
            }
        } else if let Some(press) = self.held.drag.take() {
            scenes.drag_ends(press);
            self.engine
                .update(cx, |engine, cx| engine.click_goes(&self.scene, cx));
        }
    }

    /// Keeps the keys for the engine as long as it has a button or a key. A key that is still down when the button
    /// goes up belongs to it until it goes up too.
    fn tell_busy(&self, cx: &mut Context<Self>) {
        let is_busy = !self.held.buttons.is_empty() || !self.held.keys.is_empty();
        self.engine.update(cx, |engine, _| engine.set_busy(is_busy));
    }

    /// Turns the steps of the handles around while Control is down, or Command on a Mac.
    fn snap(&self, modifiers: gpui_kit::Modifiers, cx: &mut Context<Self>) {
        let is_down = modifiers.secondary(cx);
        self.engine
            .update(cx, |engine, cx| engine.snap_the_other_way(is_down, cx));
    }

    pub(super) fn key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.is_live(cx) {
            return;
        }
        if let Some(digit) = digit(&event.keystroke, cx)
            && !self.engine.read(cx).is_busy()
        {
            // The digit has the command.
            window.defer(cx, move |window, cx| {
                window.dispatch_keystroke(digit, cx);
            });
            cx.stop_propagation();
            return;
        }
        // A press with a key is a flight, and no click.
        self.held.right_click = None;
        if let Some(key) = key(&event.keystroke.key, cx) {
            if event.is_held && !self.held.keys.contains(&key) {
                self.release_as(key, cx);
            }
            if !self.held.keys.contains(&key) {
                self.held.keys.push(key);
                self.tell_busy(cx);
            }
            let again = event.is_held;
            self.give(
                Input::Key {
                    key,
                    down: true,
                    again,
                },
                cx,
            );
            cx.stop_propagation();
        }
    }

    pub(super) fn key_up(&mut self, event: &KeyUpEvent, cx: &mut Context<Self>) {
        self.engine.update(cx, |engine, _| engine.end_gesture());
        if let Some(key) = key(&event.keystroke.key, cx) {
            if self.held.keys.contains(&key) {
                self.release(|held| *held == key, cx);
            } else {
                self.release_as(key, cx);
            }
        }
    }

    pub(super) fn modifiers(&mut self, event: &ModifiersChangedEvent, cx: &mut Context<Self>) {
        self.snap(event.modifiers, cx);
        // NOTE: AppKit, `NSApplication.sendEvent`: a key that goes up while Command is down is told
        // to nobody. So the keys go up with Command.
        let goes_up = self.held.modifiers.platform && !event.modifiers.platform;
        if cfg!(target_os = "macos") && goes_up {
            self.release(|_| true, cx);
        }
        self.held.modifiers = event.modifiers;
        let down = modifiers(event.modifiers);
        self.give(Input::Modifiers { down }, cx);
    }

    /// Lets go of a key that went down under another name, before Shift or `AltGr` came or went.
    ///
    /// GPUI does not say which place on the keyboard it was. A key that goes up too early is down
    /// again after its next press, and one that stays down never ends.
    fn release_as(&mut self, now: Key, cx: &mut Context<Self>) {
        if !matches!(now, Key::Sign(_)) {
            return;
        }
        if self.held.keys.iter().any(|held| can_change(*held)) {
            self.release(|held| can_change(*held), cx);
        } else if can_change(now) {
            self.release(|held| matches!(held, Key::Sign(_)), cx);
        }
    }

    fn release(&mut self, goes_up: impl Fn(&Key) -> bool, cx: &mut Context<Self>) {
        let (up, held) = self.held.keys.drain(..).partition(|key| goes_up(key));
        self.held.keys = held;
        self.tell_busy(cx);
        let up: Vec<Key> = up;
        for key in up {
            let (down, again) = (false, false);
            self.give(Input::Key { key, down, again }, cx);
        }
    }

    /// Tells the engine whether the keyboard belongs to this view, when that is new.
    pub(super) fn tell_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let has = window.is_window_active() && self.focus.is_focused(window);
        let down = modifiers(window.modifiers());
        let scene = &self.scene;
        let is_new = self.engine.update(cx, |engine, _| {
            let is_new = engine.set_focus(scene, has);
            if is_new && has {
                engine.input(scene, Input::Modifiers { down });
            }
            is_new
        });
        if is_new {
            // Without the focus no key is down for the engine.
            self.held.keys.clear();
            self.tell_busy(cx);
            self.engine.update(cx, |engine, _| engine.end_gesture());
        }
    }

    /// Notes that the buttons went up where the view did not hear it.
    fn lift(&mut self, cx: &mut Context<Self>) {
        if !self.held.are_buttons_known {
            return;
        }
        for button in std::mem::take(&mut self.held.buttons) {
            self.press(button, false, cx);
        }
    }
}

/// Whether a key can write another sign when no modifier is down.
///
/// GPUI names a key by the sign that it writes: Shift makes `!` of `1`, and on a French keyboard `2`
/// of `é`. On Linux `AltGr` makes `@` of `q`. Shift alone never changes the name of a letter from A
/// to Z.
fn can_change(key: Key) -> bool {
    matches!(key, Key::Sign(sign) if !sign.is_ascii_alphabetic())
}

/// Where the view is at the moment of an event.
#[derive(Clone, Copy)]
struct Place {
    bounds: Bounds<Pixels>,
    scale: f32,
    is_over: bool,
}

/// Listens to the pointer until the next drawing. Call it while the view is painted.
pub(super) fn listen(view: &Entity<SceneView>, hitbox: &Hitbox, window: &mut Window) {
    let place = {
        let hitbox = hitbox.clone();
        move |window: &Window| Place {
            bounds: hitbox.bounds,
            scale: window.scale_factor(),
            is_over: hitbox.is_hovered(window),
        }
    };
    let (own, at) = (view.clone(), place.clone());
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
        if phase.bubble() {
            let place = at(window);
            own.update(cx, |view, cx| {
                if event.pressed_button.is_none() {
                    view.lift(cx);
                }
                let from = view.held.right_click;
                if from.is_some_and(|from| is_far(event.position - from, window)) {
                    view.held.right_click = None;
                }
                view.pointer(event.position, place, cx);
            });
        }
    });
    let own = view.clone();
    window.on_mouse_event(move |_: &MouseExitEvent, phase, _, cx| {
        if phase.bubble() {
            own.update(cx, |view, cx| view.pointer_left(cx));
        }
    });
    let (own, at) = (view.clone(), place.clone());
    window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
        let place = at(window);
        if phase.bubble() && place.is_over {
            own.update(cx, |view, cx| {
                if view.is_live(cx) {
                    view.pointer(event.position, place, cx);
                    // The key can have gone down in another window.
                    view.snap(event.modifiers, cx);
                    view.held.modifiers = event.modifiers;
                    let is_alone = view.held.buttons.is_empty();
                    let is_click = is_alone && event.button == MouseButton::Right;
                    view.held.right_click = is_click.then_some(event.position);
                    view.press(event.button, true, cx);
                } else if event.button == MouseButton::Left {
                    // The engine never hears of a click on an old picture.
                    let (engine, scene) = (view.engine.clone(), view.scene.clone());
                    in_order(&view.engine, Needs::Nothing, cx, move |cx| {
                        engine.update(cx, |engine, cx| engine.click_is_lost(scene, cx));
                    });
                }
            });
        }
    });
    let (own, at) = (view.clone(), place);
    window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
        let place = at(window);
        own.update(cx, |view, cx| {
            // Something over the view can keep it for itself, but it hears it only after this.
            if phase.capture() && view.held.buttons.contains(&event.button) {
                view.pointer(event.position, place, cx);
                view.press(event.button, false, cx);
                let click = view.held.right_click.take();
                view.pointer(event.position, place, cx);
                if event.button == MouseButton::Right
                    && let Some(at) = click
                    && let Some(under) = point_in(at, place.bounds, place.scale)
                {
                    view.open_menu(under, at, window, cx);
                }
            }
        });
    });
    let (own, hitbox) = (view.clone(), hitbox.clone());
    window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
        if phase.bubble()
            && hitbox.should_handle_scroll(window)
            && let Some(by) = scroll(event.delta, window.scale_factor())
        {
            let is_live = own.update(cx, |view, cx| {
                let is_live = view.is_live(cx);
                if is_live {
                    // A press with the wheel is a flight, and no click.
                    view.held.right_click = None;
                    view.give(Input::Wheel { by }, cx);
                }
                is_live
            });
            if is_live {
                cx.stop_propagation();
            }
        }
    });
}

/// Whether the pointer went so far that a press is no click any more.
fn is_far(by: gpui_kit::Point<Pixels>, window: &Window) -> bool {
    let limit = rems(CLICK).to_pixels(window.rem_size());
    by.x.abs() > limit || by.y.abs() > limit
}

/// Returns a place in the pixels of the picture.
fn point_in(at: gpui_kit::Point<Pixels>, view: Bounds<Pixels>, scale: f32) -> Option<Point> {
    let inside = at - view.origin;
    Point::new(f32::from(inside.x) * scale, f32::from(inside.y) * scale)
}

/// GPUI says how the content moves, and the engine wants to know how the view moves over it.
fn scroll(delta: ScrollDelta, scale: f32) -> Option<Scroll> {
    Some(match delta {
        ScrollDelta::Lines(by) => Scroll::Lines {
            by: Point::new(-by.x, -by.y)?,
        },
        ScrollDelta::Pixels(by) => Scroll::Pixels {
            by: Point::new(-f32::from(by.x) * scale, -f32::from(by.y) * scale)?,
        },
    })
}

fn modifiers(down: gpui_kit::Modifiers) -> Modifiers {
    Modifiers {
        control: down.control,
        alt: down.alt,
        shift: down.shift,
        platform: down.platform,
    }
}

#[cfg(test)]
#[expect(
    clippy::disallowed_methods,
    reason = "a pointer has its place in pixels"
)]
mod tests {
    use gpui_kit::{Bounds, ScrollDelta, point, px, size};
    use wrensmith_link::message::{Point, Scroll};

    use super::{point_in, scroll};

    #[test]
    fn a_place_counts_in_pixels_from_the_corner_of_the_view() {
        let view = Bounds::new(point(px(100.), px(50.)), size(px(300.), px(200.)));
        let at = point_in(point(px(110.), px(45.)), view, 2.);
        assert_eq!(at, Point::new(20., -10.), "also outside of it");
    }

    #[test]
    fn the_wheel_counts_to_the_right_and_down() {
        let lines = scroll(ScrollDelta::Lines(point(0., 3.)), 2.);
        let by = Point::new(0., -3.).unwrap();
        assert_eq!(lines, Some(Scroll::Lines { by }), "a line has no size");
        let pixels = scroll(ScrollDelta::Pixels(point(px(1.), px(-4.))), 2.);
        let by = Point::new(-2., 8.).unwrap();
        assert_eq!(pixels, Some(Scroll::Pixels { by }));
    }
}
