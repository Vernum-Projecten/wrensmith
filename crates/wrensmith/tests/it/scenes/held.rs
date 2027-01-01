// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The app goes on while its engine does nothing at all.

use std::time::Instant;

use super::*;

/// More than the connection and its queue take, so that a write would wait too.
const MANY: u16 = 5_000;

/// Shorter than any limit for an answer, and much longer than the app needs for all of this. The clicks end at the
/// latest when the view says that the engine is silent, so a slow computer only does fewer of them.
const LIMIT: Duration = Duration::from_secs(40);

/// Whether the window as it was drawn last has a card over the view.
fn says_that_it_is_silent(window: AnyWindowHandle, cx: &mut TestAppContext) -> bool {
    cx.update_window(window, |_, window, _| {
        window.try_find("scene-card").is_some()
    })
    .unwrap()
}

/// The engine goes on only after all of this. Something in the app that waits for it would take
/// until its limit.
#[gpui_kit::test]
fn nothing_in_the_app_waits_for_an_engine_that_hangs(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["island.bsn", "other.bsn"]);
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    activate(window, cx);
    choose("island.bsn", window, cx);
    wait_for("the picture", cx, draws("island.bsn"));
    let view = look(window, cx, |window| window.find("view").bounds()).unwrap();
    let inside = view.origin + point(px(10.), px(200.));
    let none = Modifiers::default();
    // The engine hangs with this one.
    key_down("z", window, cx);
    let began = Instant::now();
    let mut done = 0;
    for step in 0..MANY {
        // From then on the clicks are for the words over the view, and the engine gets none of them.
        if says_that_it_is_silent(window, cx) {
            break;
        }
        let at = inside + point(px(f32::from(step % 50)), px(0.));
        let mut person = VisualTestContext::from_window(window, cx);
        person.simulate_mouse_move(at, None, none);
        person.simulate_click(at, none);
        done = step.saturating_add(1);
    }
    choose("other.bsn", window, cx);
    go_to("island.bsn", window, cx);
    VisualTestContext::from_window(window, cx).simulate_resize(size(px(900.), px(700.)));
    VisualTestContext::from_window(window, cx).deactivate_window();
    activate(window, cx);
    go_to("other.bsn", window, cx);
    act(window, "panel::CloseTab", cx);
    let took = began.elapsed();
    // A slow computer does too few to fill the queue, and then a wait for room in it stays unseen.
    eprintln!("{done} clicks while the engine was silent, in {took:?}");
    assert!(took < LIMIT, "{took:?}");
    fs::write(desk.path("programs/goes-on"), "").unwrap();
    wait_for("the picture", cx, draws("island.bsn"));
    assert_eq!(starts(&desk).len(), 1, "it is still the same engine");
}
