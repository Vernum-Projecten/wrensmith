// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What holds after any row of moves, for the sizes of the panels.

use proptest::prelude::*;
use proptest::test_runner::{Config, TestRunner};

use super::*;

/// One thing that a person does.
#[derive(Clone, Debug)]
enum Act {
    Toggle(&'static str),
    ToggleSide(Side),
    MoveTo(&'static str, Side),
    /// Drags a tab to a place in a panel, as parts of its width and height.
    Drag(usize, usize, f32, f32),
    /// Drags the edge after a panel.
    Edge(usize, bool, f32),
    Resize(bool, bool),
    Below(BottomPlace),
    Window(f32, f32),
    Text(u16),
}

const NAMES: [&str; 6] = ["scene", "view", "assets", "console", "inspector", "agent"];

fn an_act() -> impl Strategy<Value = Act> {
    let name = || prop::sample::select(NAMES.to_vec());
    let place = || prop::sample::select(vec![0.06_f32, 0.3, 0.5, 0.94]);
    let window = vec![(800., 500.), (1000., 700.), (1440., 850.), (2400., 1300.)];
    let side = |of: Vec<Side>| prop::sample::select(of);
    prop_oneof![
        3 => name().prop_map(Act::Toggle),
        1 => side(vec![Side::Left, Side::Right, Side::Bottom]).prop_map(Act::ToggleSide),
        1 => (name(), side(Side::ALL.to_vec())).prop_map(|(name, to)| Act::MoveTo(name, to)),
        5 => (0..6_usize, 0..6_usize, place(), place())
            .prop_map(|(tab, to, x, y)| Act::Drag(tab, to, x, y)),
        2 => (0..6_usize, any::<bool>(), -200_f32..200.)
            .prop_map(|(at, is_wide, by)| Act::Edge(at, is_wide, by)),
        1 => (any::<bool>(), any::<bool>()).prop_map(|(wide, grows)| Act::Resize(wide, grows)),
        1 => prop::sample::select(BottomPlace::ALL.to_vec()).prop_map(Act::Below),
        2 => prop::sample::select(window).prop_map(|(width, height)| Act::Window(width, height)),
        1 => prop::sample::select(vec![75_u16, 100, 200]).prop_map(Act::Text),
    ]
}

fn perform(act: &Act, window: AnyWindowHandle, cx: &mut TestAppContext) {
    let action: Box<dyn Action> = match act {
        Act::Toggle(name) => Box::new(toggle(name)),
        Act::ToggleSide(side) => side.toggle().unwrap(),
        Act::MoveTo(name, side) => {
            let workspace = workspace(cx);
            cx.update_window(window, |_, window, cx| {
                workspace.update(cx, |it, cx| it.move_to(name, *side, window, cx));
            })
            .unwrap();
            cx.run_until_parked();
            return;
        }
        Act::Drag(tab, to, x, y) => {
            let places = places_or_none(window, cx);
            let tabs = cx.update_window(window, |_, window, _| {
                let tabs = heads(window);
                tabs.iter()
                    .map(|tab| tab.bounds().center())
                    .collect::<Vec<_>>()
            });
            let tabs = tabs.unwrap();
            let to = places.values().nth(to % places.len().max(1));
            if let (Some(from), Some(to)) = (tabs.get(tab % tabs.len().max(1)), to) {
                let x = to.left() + to.size.width * *x;
                drag(window, *from, point(x, to.top() + to.size.height * *y), cx);
            }
            return;
        }
        Act::Edge(at, is_wide, by) => {
            let places = places_or_none(window, cx);
            if let Some(place) = places.values().nth(at % places.len().max(1)) {
                let (from, by) = if *is_wide {
                    let from = point(place.right() + px(0.5), place.center().y);
                    (from, point(px(*by), px(0.)))
                } else {
                    let from = point(place.center().x, place.bottom() + px(0.5));
                    (from, point(px(0.), px(*by)))
                };
                drag(window, from, from + by, cx);
            }
            return;
        }
        Act::Below(place) => place.action(),
        Act::Resize(true, true) => Box::new(panels::Wider),
        Act::Resize(true, false) => Box::new(panels::Narrower),
        Act::Resize(false, true) => Box::new(panels::Taller),
        Act::Resize(false, false) => Box::new(panels::Shorter),
        Act::Window(width, height) => {
            resize_window(window, *width, *height, cx);
            return;
        }
        Act::Text(percent) => {
            let look = Look {
                size: InterfaceSize::new(*percent),
                ..Look::default()
            };
            cx.update(|cx| set_look(look, cx));
            cx.run_until_parked();
            return;
        }
    };
    cx.update_window(window, |_, window, cx| window.dispatch_action(action, cx))
        .unwrap();
    cx.run_until_parked();
}

/// After any row of moves every panel stands in the window and beside the others, something has
/// the focus, and a restart in a window of the same size shows the same sizes.
#[gpui_kit::test]
fn any_row_of_moves_keeps_the_panels_in_their_places(cx: &mut TestAppContext) {
    let mut config = Config::with_cases(CASES);
    config.failure_persistence = None;
    config.max_shrink_iters = 200;
    let cx = std::cell::RefCell::new(cx);
    let rows = prop::collection::vec(an_act(), 1..25);
    let mut runner = TestRunner::new_with_rng(
        config,
        prop::test_runner::TestRng::deterministic_rng(prop::test_runner::RngAlgorithm::ChaCha),
    );
    let done = runner.run(&rows, |row| {
        let cx = cx.borrow();
        let around = tempfile::tempdir().unwrap();
        let mut first = cx.new_app();
        let window = start(around.path(), &mut first);
        resize_window(window, 1440., 900., &mut first);
        for act in &row {
            perform(act, window, &mut first);
            let (places, size, has_focus) = look_at(window, &mut first);
            assert_no_overlap(&places, size.width.into(), size.height.into());
            assert!(has_focus, "nothing has the focus after {act:?}");
            assert_eq!(places.len(), on_screen(&first).len(), "{places:?}");
        }
        let look = first.read(crate::theme::look);
        let (before, size, _) = look_at(window, &mut first);
        wait(&mut first);
        first.quit();
        let mut second = cx.new_app();
        let window = start(around.path(), &mut second);
        second.update(|cx| set_look(look, cx));
        resize_window(window, size.width.into(), size.height.into(), &mut second);
        let (after, ..) = look_at(window, &mut second);
        assert_same(&after, &before);
        second.quit();
        Ok(())
    });
    if let Err(error) = done {
        panic!("{error}");
    }
}

type Seen = (Places, gpui_kit::Size<Pixels>, bool);

fn look_at(window: AnyWindowHandle, cx: &mut TestAppContext) -> Seen {
    let places = places_or_none(window, cx);
    cx.update_window(window, |_, window, cx| {
        let focused = window.focused(cx);
        let has_focus = focused.is_some_and(|focused| focused.is_rendered(window));
        (places, window.viewport_size(), has_focus)
    })
    .unwrap()
}

/// How many rows. More of them ran on the computer of the maker.
const CASES: u32 = 15;

/// Three parts in a row, and one of them is hidden while the window is small.
#[gpui_kit::test]
fn a_part_hidden_in_a_small_window_changes_nothing_after_a_restart(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let mut first = cx.new_app();
    let window = start(around.path(), &mut first);
    resize_window(window, 1440., 900., &mut first);
    for tab in ["Tools", "File"] {
        let view = places(window, &mut first)["Game"];
        let tab = tab_at(tab, window, &mut first);
        drag(
            window,
            tab,
            point(view.right() - px(10.), view.center().y),
            &mut first,
        );
    }
    assert_eq!(side("assets", &first), Some(Side::Middle));
    resize_window(window, 1000., 700., &mut first);
    perform(&Act::Toggle("console"), window, &mut first);
    resize_window(window, 1440., 850., &mut first);
    let before = places(window, &mut first);
    wait(&mut first);
    first.quit();
    let mut second = cx.new_app();
    let window = start(around.path(), &mut second);
    resize_window(window, 1440., 850., &mut second);
    assert_same(&places(window, &mut second), &before);
    second.quit();
}
