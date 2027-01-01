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

/// The time of a double click, as in Chromium.
pub(crate) const READABLE: Duration = Duration::from_millis(500);

/// The dialog on top of each window.
#[derive(Default)]
struct Questions(HashMap<WindowId, Seen>);

impl Global for Questions {}

struct Seen {
    dialog: DialogId,
    since: Instant,
    /// A person sees a window behind another one only when it comes to the front.
    was_in_front: bool,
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
            is_too_new(window, cx);
            window.on_mouse_event(|_: &MouseDownEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture && is_too_new(window, cx) {
                    cx.stop_propagation();
                }
            });
        },
    )
    .absolute()
    .size_0()
}

/// Holds back the keys that press a button.
fn hold_key(event: &KeystrokeEvent, window: &mut Window, cx: &mut App) {
    let presses = matches!(event.keystroke.key.as_str(), "enter" | "space");
    if presses && is_too_new(window, cx) && !window.has_focused_input(cx) {
        cx.stop_propagation();
    }
}

/// Whether a person could not yet see the dialog on top. Notes it when it is new.
fn is_too_new(window: &mut Window, cx: &mut App) -> bool {
    let id = window.window_handle().window_id();
    let dialog = window.active_dialog(cx);
    let (now, is_in_front) = (cx.background_executor().now(), window.is_window_active());
    let all = &mut cx.global_mut::<Questions>().0;
    let Some(dialog) = dialog else {
        all.remove(&id);
        return false;
    };
    let new = || Seen {
        dialog,
        since: now,
        was_in_front: is_in_front,
    };
    let seen = all.entry(id).or_insert_with(new);
    if seen.dialog != dialog || (is_in_front && !seen.was_in_front) {
        *seen = new();
    }
    is_early(seen.since, now)
}

/// Call it when a dialog has other buttons now and nobody pressed anything for it. Then it counts as new.
pub(crate) fn has_changed(window: &Window, cx: &mut App) {
    let id = window.window_handle().window_id();
    cx.global_mut::<Questions>().0.remove(&id);
}

/// Whether a press at this moment comes too early for what is there since then.
pub(crate) fn is_early(since: Instant, now: Instant) -> bool {
    now.saturating_duration_since(since) < READABLE
}

#[cfg(test)]
pub(crate) mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use gpui_kit::component::WindowExt;
    use gpui_kit::test::{TestEventExt, TestQueryExt, TestWindowExt};
    use gpui_kit::{AnyWindowHandle, AppContext, MouseButton, TestAppContext};

    use super::READABLE;
    use crate::MainWindow;
    use crate::layouts::{ask_name, ask_to_delete};

    /// Gives a person the time to see the question, when there is one.
    pub(crate) fn read(window: AnyWindowHandle, cx: &mut TestAppContext) {
        let asks = cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.has_active_dialog(cx)
        });
        if asks.unwrap() {
            cx.executor().advance_clock(READABLE);
            cx.run_until_parked();
        }
    }

    fn window(cx: &mut TestAppContext) -> AnyWindowHandle {
        cx.update(crate::start);
        cx.update(|cx| MainWindow::open(cx).detach());
        cx.run_until_parked();
        cx.windows()[0]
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
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            let place = window.find_by_label("Delete").bounds().center();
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
        let other = cx.add_empty_window();
        other.update(|window, _| window.activate_window());
        other.run_until_parked();
        let agreed = ask(window, cx);
        cx.executor().advance_clock(READABLE * 4);
        cx.update_window(window, |_, window, _| window.activate_window())
            .unwrap();
        cx.run_until_parked();
        click(window, cx);
        assert_eq!(agreed.get(), 0);
        cx.executor().advance_clock(READABLE);
        click(window, cx);
        assert_eq!(agreed.get(), 1);
    }
}
