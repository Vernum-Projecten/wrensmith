// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Keeps a click for something else away from a question that just opened.
//!
//! A question can open at the moment between looking and clicking. So no press counts until a person could see it
//! for [`READABLE`]. Chromium does the same for its own dialogs (`InputEventActivationProtector`), and Firefox
//! waits a second (`security.dialog_enable_delay`). GPUI Kit 1.2.0 has nothing for it.
//!
//! It holds for every dialog of a window that has the [`guard`], so no question has to think of it. The Escape
//! key and what a person types in a field always count. A screen reader presses with the mouse of GPUI, so it
//! waits as well.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use gpui_kit::component::WindowExt;
use gpui_kit::component::dialog::DialogId;
use gpui_kit::{
    App, DispatchPhase, Global, IntoElement, KeystrokeEvent, MouseDownEvent, Styled, Window,
    WindowId, canvas,
};

use crate::messages;

/// The time of a double click, as in Chromium.
pub(crate) const READABLE: Duration = Duration::from_millis(500);

/// The dialog on top of each window, and since when a person sees it.
#[derive(Default)]
struct Questions(HashMap<WindowId, (DialogId, Seen)>);

impl Global for Questions {}

/// Since when a person sees something.
#[derive(Clone, Copy)]
pub(crate) struct Seen {
    since: Instant,
    place: Place,
}

/// Where its window was at the last look.
#[derive(Clone, Copy, Eq, PartialEq)]
enum Place {
    InFront,
    Behind,
    /// Behind, and a press came already.
    ///
    /// The click that brings a window to the front arrives before the system says that the window is there. A
    /// screen reader can press in a window that stays behind.
    PressedBehind,
}

impl Seen {
    pub(crate) fn new(cx: &App) -> Self {
        Self {
            since: cx.background_executor().now(),
            // The next look corrects it.
            place: Place::InFront,
        }
    }

    /// Notes where the window is now. What comes to the front is seen from then on.
    pub(crate) fn look(&mut self, window: &Window, cx: &App) {
        match (window.is_window_active(), self.place) {
            (true, Place::Behind | Place::PressedBehind) => *self = Self::new(cx),
            (false, Place::InFront) => self.place = Place::Behind,
            (true, Place::InFront) | (false, _) => {}
        }
    }

    /// Whether a press at this moment comes before a person could read it. The first press in a window that is
    /// not in front is for the window.
    pub(crate) fn is_early(&mut self, window: &Window, cx: &App) -> bool {
        self.look(window, cx);
        let now = cx.background_executor().now();
        if self.place == Place::Behind {
            self.since = now;
            self.place = Place::PressedBehind;
        }
        now.saturating_duration_since(self.since) < READABLE
    }
}

pub(super) fn connect(cx: &mut App) {
    cx.set_global(Questions::default());
    cx.intercept_keystrokes(hold_key).detach();
    cx.on_window_closed(|cx, window| {
        cx.global_mut::<Questions>().0.remove(&window);
    })
    .detach();
}

/// Returns a part without a size that holds back the mouse. Every window that can have a dialog draws it.
pub(crate) fn guard() -> impl IntoElement {
    canvas(
        |_, _, _| {},
        |_, (), window, cx| {
            with_question(window, cx, Seen::look);
            window.on_mouse_event(|_: &MouseDownEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture && is_early(window, cx) {
                    cx.stop_propagation();
                }
            });
        },
    )
    .absolute()
    .size_0()
}

/// Holds back the keys that press a button. With another key they are a shortcut, or a new one in its field.
fn hold_key(event: &KeystrokeEvent, window: &mut Window, cx: &mut App) {
    let stroke = &event.keystroke;
    let presses = matches!(stroke.key.as_str(), "enter" | "space") && !stroke.modifiers.modified();
    if !presses || window.has_focused_input(cx) {
        return;
    }
    if is_early(window, cx) || messages::is_early_for_keys(window, cx) {
        cx.stop_propagation();
    }
}

/// Whether a press at this moment comes before a person could read the dialog on top.
fn is_early(window: &mut Window, cx: &mut App) -> bool {
    with_question(window, cx, Seen::is_early) == Some(true)
}

/// Uses what is known about the dialog on top, and notes it when it is new.
fn with_question<R>(
    window: &mut Window,
    cx: &mut App,
    act: impl FnOnce(&mut Seen, &Window, &App) -> R,
) -> Option<R> {
    let id = window.window_handle().window_id();
    let dialog = window.active_dialog(cx);
    let before = cx.global_mut::<Questions>().0.remove(&id);
    let dialog = dialog?;
    let before = before.filter(|(known, _)| *known == dialog);
    let mut seen = before.map_or_else(|| Seen::new(cx), |(_, seen)| seen);
    let found = act(&mut seen, window, cx);
    cx.global_mut::<Questions>().0.insert(id, (dialog, seen));
    Some(found)
}

/// Call it when a dialog has other buttons now and nobody pressed anything for it. Then it counts as new.
pub(crate) fn has_changed(window: &Window, cx: &mut App) {
    let id = window.window_handle().window_id();
    cx.global_mut::<Questions>().0.remove(&id);
}

#[cfg(test)]
pub(crate) mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use gpui_kit::component::WindowExt;
    use gpui_kit::test::{TestEventExt, TestQueryExt, TestWindowExt};
    use gpui_kit::{
        AnyWindowHandle, AppContext, MouseButton, Pixels, Point, TestAppContext, VisualContext,
        point,
    };

    use super::READABLE;
    use crate::MainWindow;
    use crate::layouts::{ask_name, ask_to_delete};

    /// Brings a question to the front, when there is one, and gives a person the time to see it.
    pub(crate) fn read(window: AnyWindowHandle, cx: &mut TestAppContext) {
        let asks = cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.has_active_dialog(cx)
        });
        if asks.unwrap() {
            activate(window, cx);
            cx.executor().advance_clock(READABLE);
            cx.run_until_parked();
        }
    }

    fn window(cx: &mut TestAppContext) -> AnyWindowHandle {
        cx.update(crate::start);
        cx.update(|cx| MainWindow::open(cx).detach());
        cx.run_until_parked();
        let window = cx.windows()[0];
        activate(window, cx);
        window
    }

    /// Opens a question, and returns how often a person agreed to it.
    fn ask(window: AnyWindowHandle, cx: &mut TestAppContext) -> Rc<Cell<u32>> {
        let agreed = Rc::new(Cell::new(0));
        let count = Rc::clone(&agreed);
        cx.update_window(window, |_, window, cx| {
            ask_to_delete("Mine", window, cx, move |_, _| count.set(count.get() + 1));
            window.render_frame(cx);
        })
        .unwrap();
        agreed
    }

    pub(crate) fn activate(window: AnyWindowHandle, cx: &mut TestAppContext) {
        cx.update_window(window, |_, window, _| window.activate_window())
            .unwrap();
        cx.run_until_parked();
    }

    fn another_in_front(cx: &mut TestAppContext) -> AnyWindowHandle {
        let other = cx.add_empty_window().window_handle();
        activate(other, cx);
        other
    }

    fn press(key: &str, window: AnyWindowHandle, cx: &mut TestAppContext) {
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.press(key, cx);
        })
        .unwrap();
        cx.run_until_parked();
    }

    /// Clicks where the button is that agrees.
    fn click(window: AnyWindowHandle, cx: &mut TestAppContext) {
        let button = cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.find_by_label("Delete").bounds().center()
        });
        click_at(button.unwrap(), window, cx);
    }

    fn click_at(place: Point<Pixels>, window: AnyWindowHandle, cx: &mut TestAppContext) {
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.pointer_down(place, MouseButton::Left, cx);
            window.pointer_up(place, MouseButton::Left, cx);
        })
        .unwrap();
        cx.run_until_parked();
    }

    #[gpui_kit::test]
    fn a_click_for_something_else_answers_nothing(cx: &mut TestAppContext) {
        let window = window(cx);
        let agreed = ask(window, cx);
        click(window, cx);
        cx.executor().advance_clock(READABLE / 2);
        click(window, cx);
        assert_eq!(agreed.get(), 0);
        cx.executor().advance_clock(READABLE / 2);
        click(window, cx);
        assert_eq!(agreed.get(), 1);
    }

    /// It would close the question before anybody saw it.
    #[gpui_kit::test]
    fn a_click_beside_a_new_question_does_not_close_it(cx: &mut TestAppContext) {
        let window = window(cx);
        cx.update_window(window, |_, window, cx| {
            window.open_dialog(cx, |dialog, _, _| dialog.title("New"));
            window.render_frame(cx);
        })
        .unwrap();
        let is_open = |cx: &mut TestAppContext| {
            cx.update_window(window, |_, window, cx| window.has_active_dialog(cx))
                .unwrap()
        };
        let size = cx.update_window(window, |_, window, _| window.viewport_size());
        let size = size.unwrap();
        let beside = point(size.width * 0.05, size.height * 0.9);
        click_at(beside, window, cx);
        assert!(is_open(cx));
        cx.executor().advance_clock(READABLE);
        click_at(beside, window, cx);
        assert!(!is_open(cx));
    }

    #[gpui_kit::test]
    fn a_key_for_something_else_answers_nothing(cx: &mut TestAppContext) {
        let window = window(cx);
        let agreed = ask(window, cx);
        // The focus starts at the button that changes nothing.
        press("tab", window, cx);
        press("enter", window, cx);
        press("space", window, cx);
        assert_eq!(agreed.get(), 0);
        cx.executor().advance_clock(READABLE);
        press("enter", window, cx);
        assert_eq!(agreed.get(), 1);
    }

    /// Leaving changes nothing, so it needs no time.
    #[gpui_kit::test]
    fn the_escape_key_always_counts(cx: &mut TestAppContext) {
        let window = window(cx);
        ask(window, cx);
        press("escape", window, cx);
        let asks = cx.update_window(window, |_, window, cx| window.has_active_dialog(cx));
        assert!(!asks.unwrap());
    }

    /// A double click that closes the question on top does not answer the one below.
    #[gpui_kit::test]
    fn a_question_that_comes_back_is_new_again(cx: &mut TestAppContext) {
        let window = window(cx);
        let below = ask(window, cx);
        cx.executor().advance_clock(READABLE);
        let above = ask(window, cx);
        cx.executor().advance_clock(READABLE);
        for key in ["tab", "enter", "tab", "enter"] {
            press(key, window, cx);
        }
        assert_eq!((below.get(), above.get()), (0, 1));
    }

    #[gpui_kit::test]
    fn what_a_person_types_counts_at_once(cx: &mut TestAppContext) {
        let window = window(cx);
        let saved = Rc::new(Cell::new(false));
        let is_saved = Rc::clone(&saved);
        cx.update_window(window, |_, window, cx| {
            ask_name(Some("Mine"), window, cx, move |_, _, _| is_saved.set(true));
            window.render_frame(cx);
        })
        .unwrap();
        cx.run_until_parked();
        press("enter", window, cx);
        assert!(saved.get());
    }

    /// The click that brings the window to the front is for the window.
    #[gpui_kit::test]
    fn a_question_behind_another_window_waits_until_it_is_in_front(cx: &mut TestAppContext) {
        let window = window(cx);
        let other = another_in_front(cx);
        let agreed = ask(window, cx);
        cx.executor().advance_clock(READABLE * 4);
        activate(window, cx);
        click(window, cx);
        assert_eq!(agreed.get(), 0);
        // Each return counts.
        cx.executor().advance_clock(READABLE);
        activate(other, cx);
        activate(window, cx);
        click(window, cx);
        assert_eq!(agreed.get(), 0);
        cx.executor().advance_clock(READABLE);
        click(window, cx);
        assert_eq!(agreed.get(), 1);
    }

    /// macOS and Windows say that a window is in front after the click that brought it there.
    #[gpui_kit::test]
    fn the_first_click_in_a_window_behind_is_for_the_window(cx: &mut TestAppContext) {
        let window = window(cx);
        let other = another_in_front(cx);
        let agreed = ask(window, cx);
        cx.executor().advance_clock(READABLE * 4);
        click(window, cx);
        assert_eq!(agreed.get(), 0);
        activate(window, cx);
        click(window, cx);
        assert_eq!(agreed.get(), 0);
        cx.executor().advance_clock(READABLE);
        activate(other, cx);
        // A screen reader can press in a window that stays behind.
        click(window, cx);
        assert_eq!(agreed.get(), 0);
        cx.executor().advance_clock(READABLE);
        click(window, cx);
        assert_eq!(agreed.get(), 1);
    }
}
