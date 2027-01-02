// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the app does when the graphics card or its driver ends the engine, and which scene it closes.

use super::*;

/// Whether the card in the tab says this. Problems says it too.
fn is_on_the_card(text: &str, window: AnyWindowHandle, cx: &mut TestAppContext) -> bool {
    let all = words(window, cx);
    all.iter().filter(|words| words.contains(text)).count() == 2
}

#[gpui_kit::test]
fn a_graphics_card_that_does_not_open_is_tried_often_and_then_told(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["island.bsn"]);
    write(&desk.path("programs/ends"), &"card ".repeat(5)).unwrap();
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    show_problems(window, cx);
    let clock = cx.executor().now();
    choose("island.bsn", window, cx);
    wait_words("The 3D view does not run", cx);
    assert!(is_on_the_card("The graphics card did not open", window, cx));
    assert_eq!(starts(&desk).len(), 5, "the first start and four more");
    let took = cx.executor().now().duration_since(clock);
    assert!(took >= Duration::from_secs(20), "only {took:?} of pauses");
    assert!(!closed_scenes(&desk).contains("island.bsn"));
    click("start-again", cx);
    wait_for("the picture", cx, draws("island.bsn"));
    assert_eq!(starts(&desk).len(), 6);
}

/// The refusal came while the project opened, so there is no scene that it could belong to.
#[gpui_kit::test]
fn a_shader_that_is_refused_before_any_scene_closes_none(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["island.bsn"]);
    write(&desk.path("programs/ends"), "early").unwrap();
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    choose("island.bsn", window, cx);
    wait_for("the picture", cx, draws("island.bsn"));
    assert_eq!(starts(&desk).len(), 2, "it starts again by itself");
    assert!(!closed_scenes(&desk).contains("island.bsn"));
}

#[gpui_kit::test]
fn a_shader_that_is_always_refused_before_any_scene_is_told(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["island.bsn"]);
    write(&desk.path("programs/ends"), &"early ".repeat(5)).unwrap();
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    show_problems(window, cx);
    choose("island.bsn", window, cx);
    wait_words("The 3D view does not run", cx);
    let words = "could not prepare a part of the 3D view";
    assert!(is_on_the_card(words, window, cx));
    assert!(!closed_scenes(&desk).contains("island.bsn"));
    click("start-again", cx);
    wait_for("the picture", cx, draws("island.bsn"));
}

/// Only what this scene shows can need that shader, so the others open.
#[gpui_kit::test]
fn a_scene_whose_shader_is_always_refused_stays_closed_and_the_others_open(
    cx: &mut TestAppContext,
) {
    let (desk, folder) = prepare(&["island.bsn", "good.bsn"]);
    write(&desk.path("programs/ends"), &"shader ".repeat(5)).unwrap();
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    show_problems(window, cx);
    let clock = cx.executor().now();
    choose("island.bsn", window, cx);
    wait_words("This scene stays closed", cx);
    let words = "could not prepare a part of the 3D view";
    assert!(is_on_the_card(words, window, cx));
    assert_eq!(starts(&desk).len(), 5, "the first start and four more");
    let took = cx.executor().now().duration_since(clock);
    assert!(took >= Duration::from_secs(20), "only {took:?} of pauses");
    choose("good.bsn", window, cx);
    wait_for("the picture", cx, draws("good.bsn"));
    choose("island.bsn", window, cx);
    click("open-again", cx);
    wait_for("the picture", cx, draws("island.bsn"));
    act(window, "wrensmith::CloseProject", cx);
    wait_id("projects", cx);
    assert!(
        !closed_scenes(&desk).contains("island.bsn"),
        "a driver changes"
    );
}

#[gpui_kit::test]
fn a_driver_that_refuses_shaders_in_two_scenes_is_told_as_such(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["island.bsn", "good.bsn"]);
    write(&desk.path("programs/ends"), &"shader ".repeat(10)).unwrap();
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    show_problems(window, cx);
    choose("island.bsn", window, cx);
    wait_words("This scene stays closed", cx);
    choose("good.bsn", window, cx);
    wait_words("The 3D view does not run", cx);
    let words = "could not prepare a part of the 3D view";
    assert!(is_on_the_card(words, window, cx));
    assert_eq!(starts(&desk).len(), 10);
    click("start-again", cx);
    wait_for("the picture", cx, draws("good.bsn"));
}

/// Each engine works for more than a minute, so the pauses begin anew every time.
#[gpui_kit::test]
fn a_shader_that_is_refused_later_each_time_has_an_end(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["island.bsn"]);
    write(&desk.path("programs/ends"), &"later ".repeat(9)).unwrap();
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    choose("island.bsn", window, cx);
    for times in 1..=3 {
        // The last picture of the engine before stands there until the app hears of its end.
        wait_so("the start", cx, |_| starts(&desk).len() == times);
        wait_for("the picture", cx, draws("island.bsn"));
        refuse_a_shader_later(&desk, window, cx);
    }
    wait_words("This scene stays closed", cx);
    assert_eq!(starts(&desk).len(), 3);
}

/// A line in Problems is true as long as it stands there.
#[gpui_kit::test]
fn a_problem_that_is_over_goes_and_can_come_again(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["fading.bsn"]);
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    show_problems(window, cx);
    choose("fading.bsn", window, cx);
    wait_words("Bevy 0.20 has a fault there", cx);
    wait_for("the picture", cx, draws("fading.bsn"));
    click_the_view(window, cx);
    key_down("g", window, cx);
    wait_words("There are no problems.", cx);
    key_down("c", window, cx);
    wait_words("Bevy 0.20 has a fault there", cx);
}

fn click_the_view(window: AnyWindowHandle, cx: &mut TestAppContext) {
    activate(window, cx);
    let view = look(window, cx, |window| window.find("view").bounds()).unwrap();
    let inside = view.origin + point(px(10.), px(20.));
    VisualTestContext::from_window(window, cx).simulate_click(inside, Modifiers::default());
}

/// Lets the engine work for a while, and then its driver refuses something.
fn refuse_a_shader_later(desk: &Desk, window: AnyWindowHandle, cx: &mut TestAppContext) {
    cx.executor().advance_clock(Duration::from_secs(90));
    click_the_view(window, cx);
    // Right after the key the next engine can be there already.
    let last = starts(desk).pop().unwrap();
    key_down("x", window, cx);
    wait_so("the end of the engine", cx, |_| !last.is_running());
}

/// Nothing is in the view, so there is no scene to close.
#[gpui_kit::test]
fn a_shader_that_is_refused_later_without_a_scene_has_an_end_too(cx: &mut TestAppContext) {
    let desk = end_beside_a_mistake(5, Duration::from_secs(90), cx);
    wait_words("The 3D view does not run", cx);
    assert_eq!(starts(&desk).len(), 5);
}

/// An engine that ends by chance every few hours comes back each time, also without a scene.
#[gpui_kit::test]
fn an_engine_that_worked_for_hours_beside_a_mistake_starts_again(cx: &mut TestAppContext) {
    let desk = end_beside_a_mistake(6, Duration::from_hours(3), cx);
    wait_so("the next engine", cx, |_| starts(&desk).len() == 7);
}

/// Lets so many engines work for so long, with a scene in front that has a mistake.
///
/// The click asks for the scene, and the next engine asks again when it joins. Until that answer comes the card keeps
/// its words, and the clock may not go on. So the engine waits, and the mistake is in another line for each question.
fn end_beside_a_mistake(times: usize, work: Duration, cx: &mut TestAppContext) -> Desk {
    let (desk, folder) = prepare(&["mistake.bsn"]);
    write(&desk.path("programs/ends"), &"later ".repeat(9)).unwrap();
    let mute = desk.path("programs/mute");
    write(&mute, "").unwrap();
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    choose("mistake.bsn", window, cx);
    for times in 1..=times {
        wait_so("the next engine", cx, |_| starts(&desk).len() == times);
        // The first line has the thing, and the mistake begins in the third one.
        let line = times + 2;
        wait_words(&format!("in line {line} of its file"), cx);
        let text = MISTAKE.replace("\n\n", &"\n".repeat(line));
        write(&folder.join("assets/mistake.bsn"), &text).unwrap();
        fs::remove_file(&mute).unwrap();
        let last = starts(&desk).pop().unwrap();
        wait_so("the engine without a scene", cx, |_| {
            last.has_no_scene(&desk)
        });
        wait_words(&format!("in line {} of its file", line + 1), cx);
        cx.executor().advance_clock(work);
        write(&mute, "").unwrap();
        click("open-again", cx);
        wait_so("the end of the engine", cx, |_| !last.is_running());
    }
    desk
}

/// A picture came between the two scenes, so the driver can do its work, and each scene has its own fault.
#[gpui_kit::test]
fn two_scenes_whose_shaders_are_refused_stay_closed_after_a_picture_in_between(
    cx: &mut TestAppContext,
) {
    let (desk, folder) = prepare(&["island.bsn", "good.bsn"]);
    let ends = "shader ".repeat(5) + &"later ".repeat(3);
    write(&desk.path("programs/ends"), &ends).unwrap();
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    choose("island.bsn", window, cx);
    wait_words("This scene stays closed", cx);
    choose("good.bsn", window, cx);
    // The first five were for the other scene.
    for times in 6..=8 {
        wait_so("the start", cx, |_| starts(&desk).len() == times);
        wait_for("the picture", cx, draws("good.bsn"));
        refuse_a_shader_later(&desk, window, cx);
    }
    wait_words("This scene stays closed", cx);
}

/// It ended twice in a row without a word, and it never came to the scene.
#[gpui_kit::test]
fn an_engine_that_ends_before_its_project_is_open_closes_no_scene(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["island.bsn"]);
    write(&desk.path("programs/ends"), "away away").unwrap();
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    choose("island.bsn", window, cx);
    wait_for("the picture", cx, draws("island.bsn"));
    assert_eq!(starts(&desk).len(), 3);
    assert!(!closed_scenes(&desk).contains("island.bsn"));
}

/// Each engine needs more than a minute for the project and then ends without a word.
#[gpui_kit::test]
fn an_engine_that_never_opens_its_project_has_an_end(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["island.bsn"]);
    write(&desk.path("programs/ends"), &"held ".repeat(9)).unwrap();
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    choose("island.bsn", window, cx);
    for before in 0..5 {
        let held = desk.path(&format!("programs/held-{before}"));
        wait_so("the question", cx, |_| held.exists());
        cx.executor().advance_clock(Duration::from_secs(90));
        write(&desk.path(&format!("programs/goes-on-{before}")), "").unwrap();
    }
    wait_words("The 3D view does not run", cx);
    assert_eq!(starts(&desk).len(), 5);
    assert!(!closed_scenes(&desk).contains("island.bsn"));
}

/// The engine crashes right after it said so. Without the reason, the app would start it again and again.
///
/// Some news wake the app, and it
/// finds the end right behind them, before it comes to the answer about the project.
#[gpui_kit::test]
fn a_project_that_an_engine_refused_before_its_end_is_told(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["island.bsn", "other.bsn"]);
    write(&desk.path("programs/ends"), "refuses").unwrap();
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    choose("island.bsn", window, cx);
    wait_so("the question", cx, |_| desk.path("programs/asked").exists());
    write(&desk.path("programs/goes-on"), "").unwrap();
    let engine = starts(&desk).remove(0);
    while engine.is_running() {
        std::thread::sleep(Duration::from_millis(5));
    }
    // The threads of the connection hear both, while the app does nothing.
    std::thread::sleep(Duration::from_millis(100));
    cx.run_until_parked();
    // The first tab shows its own answer.
    choose("other.bsn", window, cx);
    wait_words("The folder of the game cannot be read", cx);
    assert_eq!(starts(&desk).len(), 1);
}

/// The scene ends the engine twice, and in between it was the graphics card.
fn stays_closed_after_the_second_time(fault: &str, cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["island.bsn"]);
    write(&desk.path("programs/ends"), &format!("crash {fault} crash")).unwrap();
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    choose("island.bsn", window, cx);
    wait_words("This scene stays closed", cx);
    assert_eq!(starts(&desk).len(), 3);
    act(window, "wrensmith::CloseProject", cx);
    wait_id("projects", cx);
    assert!(closed_scenes(&desk).contains("island.bsn"));
}

#[gpui_kit::test]
fn a_scene_that_ends_the_engine_is_known_although_the_card_did_not_open_once(
    cx: &mut TestAppContext,
) {
    stays_closed_after_the_second_time("card", cx);
}

#[gpui_kit::test]
fn a_scene_that_ends_the_engine_is_known_although_a_shader_was_refused_once(
    cx: &mut TestAppContext,
) {
    stays_closed_after_the_second_time("shader", cx);
}

/// The card stood there already. A screen reader reads a line aloud when it changes and is a `LiveRegion`, and only
/// such a line gives its words twice: as its name and as its value.
#[gpui_kit::test]
fn the_card_of_a_refused_scene_says_when_the_3d_view_stopped(cx: &mut TestAppContext) {
    const REFUSED: &str = "This scene cannot be opened";
    const STOPPED: &str = "The 3D view does not run";
    let times = |text: &str, window, cx: &mut TestAppContext| {
        let all = words(window, cx);
        all.iter().filter(|words| *words == text).count()
    };
    let has = |id: &'static str, window, cx: &mut TestAppContext| {
        look(window, cx, |window| window.try_find(id).is_some()).unwrap()
    };
    let (desk, folder) = prepare(&["mistake.bsn"]);
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    choose("mistake.bsn", window, cx);
    wait_words(REFUSED, cx);
    assert_eq!(times(REFUSED, window, cx), 2);
    // The app says it before the engine runs.
    wait_so("the engine", cx, |_| {
        starts(&desk)
            .first()
            .is_some_and(|it| it.has_no_scene(&desk))
    });
    write(&desk.path("programs/dies"), "").unwrap();
    starts(&desk)[0].end();
    wait_words(STOPPED, cx);
    assert_eq!(times(STOPPED, window, cx), 2);
    assert_eq!(times(REFUSED, window, cx), 1);
    wait_words("in line 3 of its file: The file ends too early", cx);
    assert!(
        !has("open-again", window, cx),
        "it could not open the scene now"
    );
    fs::remove_file(desk.path("programs/dies")).unwrap();
    click("start-again", cx);
    // The scene gets another try without another click, and has the same mistake.
    wait_id("open-again", cx);
    wait_so("the next engine", cx, |_| {
        starts(&desk).last().is_some_and(Engine::is_running)
    });
    assert_eq!(times(REFUSED, window, cx), 2);
    assert!(!has("start-again", window, cx));
}
