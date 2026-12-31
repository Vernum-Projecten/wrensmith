// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The scenes of a project in the main window, with an engine in a process of its own that draws
//! one colour (Q-12, Q-19).

#![expect(
    clippy::disallowed_methods,
    reason = "a pointer has its place in pixels"
)]

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui_kit::test::{TestQueryExt, TestWindowExt};
use gpui_kit::{
    AnyWindowHandle, AppContext, KeyDownEvent, KeyUpEvent, Keystroke, Modifiers, MouseButton, Role,
    ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext, Window, point, px,
};
use sysinfo::{Pid, ProcessesToUpdate, System};

use crate::desk::{Desk, write};
use crate::person::*;

/// Makes a computer with this engine and a game with these scenes.
pub(crate) fn prepare(scenes: &[&str]) -> (Desk, PathBuf) {
    let mut desk = new_desk();
    let stand_in = Path::new(env!("CARGO_BIN_EXE_wrensmith_stand_in"));
    desk.has_engine(stand_in, stand_in).unwrap();
    let folder = desk.game("herd", MAIN).unwrap();
    for scene in scenes {
        write(&folder.join("assets").join(scene), "").unwrap();
    }
    (desk, folder)
}

pub(crate) fn open_and_trust(folder: &Path, cx: &mut TestAppContext) -> AnyWindowHandle {
    open_folder(folder, cx);
    click("trust", cx);
    wait_id("project", cx)
}

/// Returns the numbers of the processes that were the engine.
pub(crate) fn starts(desk: &Desk) -> Vec<u32> {
    let text = fs::read_to_string(desk.path("programs/starts")).unwrap_or_default();
    text.lines().map(|line| line.parse().unwrap()).collect()
}

fn is_running(number: u32) -> bool {
    let pid = Pid::from_u32(number);
    let mut system = System::new().unwrap();
    system.refresh_processes(ProcessesToUpdate::Some(&[pid]), true);
    system
        .process(pid)
        .is_some_and(|it| it.status() != sysinfo::ProcessStatus::Zombie)
}

/// Ends an engine that this test started, as the system does it.
fn end(number: u32) {
    let pid = Pid::from_u32(number);
    let mut system = System::new().unwrap();
    system.refresh_processes(ProcessesToUpdate::Some(&[pid]), true);
    assert!(system.process(pid).unwrap().kill());
}

/// Opens a scene of the list with the mouse.
pub(crate) fn choose(name: &str, window: AnyWindowHandle, cx: &mut TestAppContext) {
    wait_words(name, cx);
    let row = look(window, cx, |window| {
        let rows = window.find_all_by_role(Role::ListItem);
        let found = rows.iter().find(|row| row.label() == Some(name));
        found.map(|row| row.bounds().center())
    });
    let row = row.flatten().unwrap_or_else(|| panic!("{name}"));
    click_at(window, row, cx);
}

/// Whether a picture of this scene is in the window, with nothing over it.
pub(crate) fn draws(name: &str) -> impl Fn(&Window) -> bool {
    let label = format!("3D view of {name}");
    move |window| {
        let views = window.find_all("view");
        views.iter().any(|it| it.label() == Some(&label))
            && window.find_all("scene-card").is_empty()
    }
}

fn act_with(window: AnyWindowHandle, name: &str, data: serde_json::Value, cx: &mut TestAppContext) {
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        let action = cx.build_action(name, Some(data)).unwrap();
        window.dispatch_action(action, cx);
    })
    .unwrap();
    cx.run_until_parked();
}

#[gpui_kit::test]
fn a_scene_opens_from_the_list_while_the_game_is_not_built(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["island.bsn", "caves/deep.bsn"]);
    // The build waits for this, and the scene does not.
    write(&folder.join("build.rs"), TRAP).unwrap();
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    wait_words("deep.bsn, caves", cx);
    assert_eq!(starts(&desk).len(), 0, "nobody looks at a scene yet");
    choose("island.bsn", window, cx);
    wait_for("the picture", cx, draws("island.bsn"));
    assert!(!folder.join("go").exists());
    // The second one is drawn by the same engine.
    choose("deep.bsn, caves", window, cx);
    wait_for("the other picture", cx, draws("deep.bsn"));
    assert_eq!(starts(&desk).len(), 1);
    fs::write(folder.join("go"), "").unwrap();
}

#[gpui_kit::test]
fn an_engine_that_is_gone_comes_back_with_the_scene(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["island.bsn"]);
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    choose("island.bsn", window, cx);
    wait_for("the picture", cx, draws("island.bsn"));
    for times in 1..=2 {
        let last = starts(&desk).pop().unwrap();
        end(last);
        wait_so("the next engine", cx, |_| starts(&desk).len() == times + 1);
        wait_for("the picture", cx, draws("island.bsn"));
    }
    assert!(cx.windows().contains(&window), "the app stays");
}

#[gpui_kit::test]
fn a_scene_that_ends_the_engine_stays_closed_until_a_person_wants_it(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["island.bsn", "crash.bsn"]);
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    choose("crash.bsn", window, cx);
    wait_words("This scene stays closed", cx);
    assert_eq!(starts(&desk).len(), 2, "the first end can be chance");
    choose("island.bsn", window, cx);
    wait_for("the picture", cx, draws("island.bsn"));
    choose("crash.bsn", window, cx);
    wait_words("This scene stays closed", cx);
    assert_eq!(starts(&desk).len(), 3);
    click("open-again", cx);
    let island = starts(&desk)[2];
    wait_so("one more try", cx, |_| !is_running(island));
    wait_words("This scene stays closed", cx);
    assert_eq!(starts(&desk).len(), 3, "one more try is enough");
}

#[gpui_kit::test]
fn a_good_scene_is_not_blamed_when_the_engine_ends_by_chance(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["island-once.bsn"]);
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    // The engine ends in the middle of opening it, and only this time.
    choose("island-once.bsn", window, cx);
    wait_for("the picture", cx, draws("island-once.bsn"));
    assert_eq!(starts(&desk).len(), 2);
}

#[gpui_kit::test]
fn a_scene_that_the_engine_names_as_the_reason_is_not_tried_twice(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["guilty.bsn"]);
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    choose("guilty.bsn", window, cx);
    wait_words("This scene stays closed", cx);
    wait_words("The scene needs more than 512 MB of memory", cx);
    assert_eq!(starts(&desk).len(), 1);
}

#[gpui_kit::test]
fn an_engine_that_never_comes_is_given_up_and_told(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["island.bsn"]);
    write(&desk.path("programs/dies"), "").unwrap();
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    choose("island.bsn", window, cx);
    wait_words("The 3D view does not run", cx);
    assert_eq!(starts(&desk).len(), 5, "the first start and four more");
    fs::remove_file(desk.path("programs/dies")).unwrap();
    click("start-again", cx);
    wait_for("the picture", cx, draws("island.bsn"));
}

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
        wait_for("the picture", cx, draws("island.bsn"));
        assert_eq!(starts(&desk).len(), times);
        refuse_a_shader_later(&desk, window, cx);
    }
    wait_words("This scene stays closed", cx);
    assert_eq!(starts(&desk).len(), 3);
}

/// Lets the engine work for a while, and then its driver refuses something.
fn refuse_a_shader_later(desk: &Desk, window: AnyWindowHandle, cx: &mut TestAppContext) {
    cx.executor().advance_clock(Duration::from_secs(90));
    activate(window, cx);
    let view = look(window, cx, |window| window.find("view").bounds()).unwrap();
    let inside = view.origin + point(px(10.), px(20.));
    VisualTestContext::from_window(window, cx).simulate_click(inside, Modifiers::default());
    key_down("x", window, cx);
    let last = starts(desk).pop().unwrap();
    wait_so("the end of the engine", cx, |_| !is_running(last));
}

/// Nothing is in the view, so there is no scene to close.
#[gpui_kit::test]
fn a_shader_that_is_refused_later_without_a_scene_has_an_end_too(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["mistake.bsn"]);
    write(&desk.path("programs/ends"), &"later ".repeat(9)).unwrap();
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    choose("mistake.bsn", window, cx);
    // The app sends this one right after each question for a scene.
    let questions = || {
        let inputs = fs::read_to_string(desk.path("programs/inputs")).unwrap_or_default();
        inputs.matches("AllReleased").count()
    };
    for times in 1..=3 {
        let before = questions();
        // Until then the card is still the one from the engine before.
        wait_so("the question", cx, |_| {
            starts(&desk).len() == times && questions() > before
        });
        wait_words("a bracket is missing", cx);
        cx.executor().advance_clock(Duration::from_secs(90));
        click("open-again", cx);
        let last = starts(&desk).pop().unwrap();
        wait_so("the end of the engine", cx, |_| !is_running(last));
    }
    // The card tells the mistake in the scene first.
    click("open-again", cx);
    wait_words("The 3D view does not run", cx);
    assert_eq!(starts(&desk).len(), 3);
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
    for _ in 0..3 {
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

#[gpui_kit::test]
fn a_mistake_in_a_scene_is_told_with_its_line(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["mistake.bsn"]);
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    choose("mistake.bsn", window, cx);
    wait_words("in line 3 of its file: a bracket is missing", cx);
}

#[gpui_kit::test]
fn the_engine_runs_only_for_a_project_that_is_trusted_and_open(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["island.bsn"]);
    start(&desk, cx);
    open_folder(&folder, cx);
    click("open-without-trust", cx);
    let window = wait_id("project", cx);
    choose("island.bsn", window, cx);
    wait_words("draws its scenes when you trust it", cx);
    for _ in 0..20 {
        step(cx);
    }
    assert!(starts(&desk).is_empty(), "nobody trusts it");
    click("decide", cx);
    click("trust", cx);
    wait_for("the picture", cx, draws("island.bsn"));
    let first = starts(&desk)[0];
    act(window, "wrensmith::StopTrusting", cx);
    wait_so("the end of the engine", cx, |_| !is_running(first));
    click("decide", cx);
    click("trust", cx);
    wait_for("the picture", cx, draws("island.bsn"));
    let second = starts(&desk)[1];
    act(window, "wrensmith::CloseProject", cx);
    wait_so("the end of the engine", cx, |_| !is_running(second));
}

#[gpui_kit::test]
fn the_last_scenes_open_again_with_the_project_and_a_closed_one_does_not(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["island.bsn", "beach.bsn"]);
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    choose("beach.bsn", window, cx);
    choose("island.bsn", window, cx);
    wait_for("the picture", cx, draws("island.bsn"));
    // The keys of the window close only the tab here.
    press(window, "tab", cx);
    act_with(
        window,
        "panel::Open",
        serde_json::json!({ "tab": "scene:assets/beach.bsn" }),
        cx,
    );
    wait_for("the picture", cx, draws("beach.bsn"));
    let keys = if cfg!(target_os = "macos") {
        "cmd-w"
    } else {
        "ctrl-w"
    };
    press(window, keys, cx);
    assert!(cx.windows().contains(&window));
    wait_for("the other tab", cx, draws("island.bsn"));
    // Another layout keeps the open scene in front.
    act(window, "layout::Reset", cx);
    wait_for("the same scene", cx, draws("island.bsn"));
    act(window, "wrensmith::CloseProject", cx);
    wait_id("projects", cx);
    open_folder(&folder, cx);
    let window = wait_for("the picture", cx, draws("island.bsn"));
    let said = words(window, cx);
    assert!(!said.iter().any(|it| it == "3D view of beach.bsn"));
}

/// Returns the last size of the view that the engine heard of, and how many there were.
fn sizes(desk: &Desk) -> (Option<(f32, f32)>, usize) {
    let text = fs::read_to_string(desk.path("programs/sizes")).unwrap_or_default();
    let last = text.lines().last().and_then(|line| {
        let (width, height) = line.split_once(' ')?;
        Some((width.parse().ok()?, height.parse().ok()?))
    });
    (last, text.lines().count())
}

fn activate(window: AnyWindowHandle, cx: &mut TestAppContext) {
    // A test window that is in front from its start hears nothing of that.
    VisualTestContext::from_window(window, cx).deactivate_window();
    cx.update_window(window, |_, window, _| window.activate_window())
        .unwrap();
    cx.run_until_parked();
}

fn go_to(scene: &str, window: AnyWindowHandle, cx: &mut TestAppContext) {
    let tab = format!("scene:assets/{scene}");
    act_with(window, "panel::Open", serde_json::json!({ "tab": tab }), cx);
}

#[gpui_kit::test]
fn of_two_scenes_beside_each_other_the_one_in_use_gives_the_size(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["island.bsn", "beach.bsn"]);
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    for scene in ["island.bsn", "beach.bsn"] {
        choose(scene, window, cx);
        wait_for("the picture", cx, draws(scene));
    }
    act(window, "panel::MoveRight", cx);
    wait_for("both", cx, |window| window.find_all("view").len() == 2);
    // GPUI tells about the focus only in the window that a person works in.
    activate(window, cx);
    for scene in ["beach.bsn", "island.bsn", "beach.bsn"] {
        go_to(scene, window, cx);
        let label = format!("3D view of {scene}");
        wait_for("its size", cx, |window| {
            let views = window.find_all("view");
            let view = views.iter().find(|it| it.label() == Some(&label));
            view.is_some_and(|view| {
                let size = view.bounds().size.scale(window.scale_factor());
                let is_near = |told: f32, side: gpui_kit::ScaledPixels| (told - side.0).abs() <= 1.;
                sizes(&desk).0.is_some_and(|(width, height)| {
                    is_near(width, size.width) && is_near(height, size.height)
                })
            })
        });
        // Only the other one has a card then.
        wait_for("its picture", cx, |window| {
            window.find_all("scene-card").len() == 1
        });
        let before = sizes(&desk).1;
        for _ in 0..30 {
            step(cx);
        }
        assert_eq!(sizes(&desk).1, before, "nothing changes at rest");
    }
}

#[gpui_kit::test]
fn an_engine_that_hangs_can_be_started_again(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["hangs.bsn", "island.bsn"]);
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    choose("hangs.bsn", window, cx);
    wait_words("The 3D view is busy", cx);
    choose("island.bsn", window, cx);
    wait_words("The 3D view is busy", cx);
    click("start-again", cx);
    wait_for("the picture", cx, draws("island.bsn"));
    let all = starts(&desk);
    assert_eq!(all.len(), 2);
    wait_so("the end of the first one", cx, |_| !is_running(all[0]));
}

/// The signs turn the end of a name around, or show nothing (T-25).
#[gpui_kit::test]
fn a_name_with_hidden_signs_shows_them(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["harmless\u{202e}nsb.bsn", "a\u{200b}b/c\u{200b}d.bsn"]);
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    wait_id("scenes", cx);
    for scene in ["harmless\u{202e}nsb.bsn", "a\u{200b}b/c\u{200b}d.bsn"] {
        go_to(scene, window, cx);
    }
    wait_words("3D view of c\\u{200b}d.bsn", cx);
    let said = words(window, cx);
    assert!(
        said.iter()
            .any(|it| it.contains("harmless\\u{202e}nsb.bsn"))
    );
    let hidden = ['\u{202e}', '\u{200b}'];
    let raw: Vec<_> = said.iter().filter(|it| it.contains(hidden)).collect();
    assert!(raw.is_empty(), "{raw:?}");
}

#[gpui_kit::test]
fn the_chosen_scene_stays_chosen_when_another_one_comes(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["m.bsn", "z.bsn"]);
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    activate(window, cx);
    choose("m.bsn", window, cx);
    wait_for("the picture", cx, draws("m.bsn"));
    go_to("z.bsn", window, cx);
    wait_for("the picture", cx, draws("z.bsn"));
    // Another program makes it while this window is in front.
    write(&folder.join("assets/a.bsn"), "").unwrap();
    wait_words("a.bsn", cx);
    let search = look(window, cx, |window| {
        let fields = window.find_all_by_role(Role::TextInput);
        fields.first().map(|field| field.bounds().center())
    });
    click_at(window, search.flatten().unwrap(), cx);
    press(window, "enter", cx);
    wait_for("the scene that was chosen", cx, draws("m.bsn"));
}

#[gpui_kit::test]
fn an_empty_scene_says_so_and_opens_again_after_a_change(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["empty.bsn"]);
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    choose("empty.bsn", window, cx);
    wait_words("This scene is empty", cx);
    // The person writes something into the file, and here it breaks.
    fs::remove_file(folder.join("assets/empty.bsn")).unwrap();
    click("open-again", cx);
    wait_words("Its file is gone", cx);
}

#[gpui_kit::test]
fn what_the_engine_says_stands_in_the_problems_until_the_scene_closes(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["odd.bsn", "island.bsn"]);
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    wait_words("There are no problems.", cx);
    choose("odd.bsn", window, cx);
    wait_words(
        "does not know these components, and leaves them out: village::Goblin",
        cx,
    );
    wait_words("The scene uses this file, and it is not there.", cx);
    wait_words("assets/fox\\u{202e}.glb", cx);
    wait_words("The moon is full.", cx);
    wait_words("2 errors", cx);
    wait_words("1 warning", cx);
    // Another scene in front changes nothing, and coming back does not say it twice.
    choose("island.bsn", window, cx);
    wait_for("the picture", cx, draws("island.bsn"));
    wait_words("2 errors", cx);
    go_to("odd.bsn", window, cx);
    wait_for("the picture", cx, draws("odd.bsn"));
    wait_words("2 errors", cx);
    act(window, "panel::CloseTab", cx);
    wait_words("There are no problems.", cx);
    wait_words("0 errors", cx);
}

#[gpui_kit::test]
fn a_scene_that_ends_the_engine_later_is_named_and_the_others_open(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["late.bsn", "island.bsn"]);
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    choose("late.bsn", window, cx);
    for times in 1..=3 {
        wait_so("the engine", cx, |_| starts(&desk).len() == times);
        wait_for("the picture", cx, draws("late.bsn"));
        end(starts(&desk)[times - 1]);
    }
    wait_words("This scene stays closed", cx);
    assert_eq!(starts(&desk).len(), 3);
    choose("island.bsn", window, cx);
    wait_for("the picture", cx, draws("island.bsn"));
}

/// Returns what the engine heard, except the size of the view.
fn inputs(desk: &Desk) -> Vec<String> {
    let text = fs::read_to_string(desk.path("programs/inputs")).unwrap_or_default();
    text.lines().map(Into::into).collect()
}

/// Whether these inputs came in this order, with others between them.
fn came(desk: &Desk, wanted: &[&str]) -> bool {
    let all = inputs(desk);
    let mut all = all.iter();
    wanted.iter().all(|part| all.any(|it| it.contains(part)))
}

#[gpui_kit::test]
fn the_pointer_the_wheel_and_the_keys_go_to_the_engine(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["island.bsn"]);
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    activate(window, cx);
    choose("island.bsn", window, cx);
    wait_for("the picture", cx, draws("island.bsn"));
    let view = look(window, cx, |window| window.find("view").bounds()).unwrap();
    let inside = view.origin + point(px(10.), px(20.));
    let outside = view.origin - point(px(5.), px(5.));
    let none = Modifiers::default();
    let mut person = VisualTestContext::from_window(window, cx);
    person.simulate_mouse_move(inside, None, none);
    person.simulate_mouse_down(inside, MouseButton::Right, none);
    // The view follows a drag to the outside.
    person.simulate_mouse_move(outside, MouseButton::Right, none);
    person.simulate_mouse_up(outside, MouseButton::Right, none);
    person.simulate_mouse_move(inside, None, none);
    person.simulate_event(ScrollEvent {
        position: inside,
        delta: ScrollDelta::Lines(point(1., 2.)),
        ..Default::default()
    });
    let pointer = [
        "PointerMoved { to: Point { x: 20.0, y: 40.0 } }",
        "Button { button: Right, down: true }",
        "PointerMoved { to: Point { x: -10.0, y: -10.0 } }",
        "Button { button: Right, down: false }",
        "PointerLeft",
        "PointerMoved { to: Point { x: 20.0, y: 40.0 } }",
        "Wheel { by: Lines { by: Point { x: -1.0, y: -2.0 } } }",
    ];
    wait_so("the pointer", cx, |_| came(&desk, &pointer));
    press(window, "w", cx);
    let mut person = VisualTestContext::from_window(window, cx);
    person.simulate_event(KeyUpEvent {
        keystroke: Keystroke::parse("w").unwrap(),
    });
    // The key of the app goes to the next part, and the engine does not hear it.
    press(window, "tab", cx);
    let keys = [
        "Focus { has: true }",
        "Key { key: Sign('w'), down: true, again: false }",
        "Key { key: Sign('w'), down: false, again: false }",
        "Focus { has: false }",
    ];
    wait_so("the keys", cx, |_| came(&desk, &keys));
    assert!(!inputs(&desk).iter().any(|it| it.contains("Tab")));
}

fn key(name: &str) -> Keystroke {
    Keystroke {
        key: name.into(),
        modifiers: Modifiers::default(),
        key_char: None,
    }
}

fn key_down(name: &str, window: AnyWindowHandle, cx: &mut TestAppContext) {
    VisualTestContext::from_window(window, cx).simulate_event(KeyDownEvent {
        keystroke: key(name),
        is_held: false,
        prefer_character_input: false,
    });
}

fn key_up(name: &str, window: AnyWindowHandle, cx: &mut TestAppContext) {
    let keystroke = key(name);
    VisualTestContext::from_window(window, cx).simulate_event(KeyUpEvent { keystroke });
}

#[gpui_kit::test]
fn the_view_has_the_keyboard_after_its_scene_opened_again(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["empty.bsn"]);
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    activate(window, cx);
    choose("empty.bsn", window, cx);
    wait_words("This scene is empty", cx);
    let before = inputs(&desk).len();
    click("open-again", cx);
    wait_so("the keyboard", cx, |_| {
        let mut last = inputs(&desk).into_iter().skip(before);
        last.rfind(|it| it.contains("Focus")) == Some("Focus { has: true }".into())
    });
    // Then the engine hears when it goes, and lets go of every key.
    VisualTestContext::from_window(window, cx).deactivate_window();
    wait_so("the end of it", cx, |_| {
        let mut last = inputs(&desk).into_iter().skip(before);
        last.rfind(|it| it.contains("Focus")) == Some("Focus { has: false }".into())
    });
}

#[gpui_kit::test]
fn what_goes_up_while_the_engine_is_busy_is_not_lost(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["island.bsn"]);
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    activate(window, cx);
    choose("island.bsn", window, cx);
    wait_for("the picture", cx, draws("island.bsn"));
    let view = look(window, cx, |window| window.find("view").bounds()).unwrap();
    let inside = view.origin + point(px(10.), px(20.));
    let none = Modifiers::default();
    VisualTestContext::from_window(window, cx).simulate_mouse_down(
        inside,
        MouseButton::Right,
        none,
    );
    key_down("w", window, cx);
    // The engine hangs with this one.
    key_down("z", window, cx);
    wait_words("The 3D view is busy", cx);
    VisualTestContext::from_window(window, cx).simulate_mouse_up(inside, MouseButton::Right, none);
    key_up("w", window, cx);
    fs::write(desk.path("programs/goes-on"), "").unwrap();
    let up = [
        "Button { button: Right, down: false }",
        "Key { key: Sign('w'), down: false, again: false }",
    ];
    wait_so("what went up", cx, |_| came(&desk, &up));
}

/// The names come from an American, a German and a French keyboard.
#[gpui_kit::test]
fn a_key_goes_up_also_when_shift_changed_its_name(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["island.bsn"]);
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    activate(window, cx);
    choose("island.bsn", window, cx);
    wait_for("the picture", cx, draws("island.bsn"));
    key_down("w", window, cx);
    for (down, up) in [("!", "1"), ("2", "@"), ("\u{df}", "?"), ("\u{e9}", "2")] {
        key_down(down, window, cx);
        key_up(up, window, cx);
        let sign = down.chars().next().unwrap();
        let up = format!("Key {{ key: Sign({sign:?}), down: false, again: false }}");
        wait_so("the key", cx, |_| came(&desk, &[&up]));
    }
    let w = "Key { key: Sign('w'), down: false";
    assert!(!came(&desk, &[w]), "this one is still down");
}

#[gpui_kit::test]
fn a_scene_that_closed_while_it_opened_leaves_no_problems(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["odd-slow.bsn", "island.bsn"]);
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    choose("odd-slow.bsn", window, cx);
    wait_so("the question", cx, |_| desk.path("programs/asked").exists());
    act(window, "panel::CloseTab", cx);
    fs::write(desk.path("programs/goes-on"), "").unwrap();
    // The engine told the others before it opens this one.
    choose("island.bsn", window, cx);
    wait_for("the picture", cx, draws("island.bsn"));
    let said = words(window, cx);
    assert!(said.iter().any(|it| it == "0 errors"), "{said:?}");
}

#[gpui_kit::test]
fn the_scene_that_was_in_the_view_is_blamed_and_not_a_broken_one(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["island.bsn", "mistake.bsn"]);
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    for times in 1..=3 {
        go_to("island.bsn", window, cx);
        wait_so("the engine", cx, |_| starts(&desk).len() == times);
        wait_for("the picture", cx, draws("island.bsn"));
        go_to("mistake.bsn", window, cx);
        click("open-again", cx);
        wait_words("This scene cannot be opened", cx);
        end(starts(&desk)[times - 1]);
        if times < 3 {
            wait_so("the next engine", cx, |_| starts(&desk).len() == times + 1);
        }
    }
    wait_words("This scene cannot be opened", cx);
    go_to("island.bsn", window, cx);
    wait_words("This scene stays closed", cx);
}

#[gpui_kit::test]
fn a_scene_that_ended_the_engine_stays_closed_with_its_project(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["crash.bsn"]);
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    choose("crash.bsn", window, cx);
    wait_words("This scene stays closed", cx);
    assert_eq!(starts(&desk).len(), 2);
    act(window, "wrensmith::CloseProject", cx);
    wait_id("projects", cx);
    open_folder(&folder, cx);
    let window = wait_words("This scene stays closed", cx);
    assert_eq!(starts(&desk).len(), 2, "nothing of it started");
    // The person repaired it.
    fs::write(desk.path("programs/repaired"), "").unwrap();
    click("open-again", cx);
    wait_for("the picture", cx, draws("crash.bsn"));
    act(window, "wrensmith::CloseProject", cx);
    wait_id("projects", cx);
    open_folder(&folder, cx);
    wait_for("the picture", cx, draws("crash.bsn"));
}

#[gpui_kit::test]
fn the_list_follows_the_files_of_a_game_that_had_none(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&[]);
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    activate(window, cx);
    wait_words("This game has no scenes yet", cx);
    write(&folder.join("assets/caves/deep.bsn"), "").unwrap();
    wait_words("deep.bsn, caves", cx);
    fs::rename(folder.join("assets/caves"), folder.join("assets/holes")).unwrap();
    wait_words("deep.bsn, holes", cx);
    fs::remove_file(folder.join("assets/holes/deep.bsn")).unwrap();
    wait_words("This game has no scenes yet", cx);
}

#[gpui_kit::test]
fn an_engine_for_another_bevy_is_told_with_both_versions(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["island.bsn"]);
    write(&desk.path("programs/bevy"), "0.19.0").unwrap();
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    choose("island.bsn", window, cx);
    wait_words("this version of Wrensmith draws Bevy 0.19.0", cx);
    assert_eq!(starts(&desk).len(), 1, "the next one has the same");
}

/// The test language of a debug build is the only one from right to left.
#[cfg(debug_assertions)]
#[gpui_kit::test]
fn the_button_of_the_card_is_at_the_right_from_right_to_left(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["empty.bsn"]);
    desk.speak("ar-XB").unwrap();
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    choose("empty.bsn", window, cx);
    wait_id("open-again", cx);
    let (card, button) = look(window, cx, |window| {
        let bounds = |id| window.find(id).bounds();
        (bounds("scene-card"), bounds("open-again"))
    })
    .unwrap();
    let (before, behind) = (button.left() - card.left(), card.right() - button.right());
    assert!(before > behind, "{card:?} {button:?}");
}

#[gpui_kit::test]
fn a_button_stays_down_while_another_one_clicks(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["island.bsn"]);
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    activate(window, cx);
    choose("island.bsn", window, cx);
    wait_for("the picture", cx, draws("island.bsn"));
    let view = look(window, cx, |window| window.find("view").bounds()).unwrap();
    let inside = view.origin + point(px(10.), px(20.));
    let (left, right, none) = (MouseButton::Left, MouseButton::Right, Modifiers::default());
    let mut person = VisualTestContext::from_window(window, cx);
    person.simulate_mouse_down(inside, right, none);
    person.simulate_mouse_down(inside, left, none);
    person.simulate_mouse_up(inside, left, none);
    // On Wayland GPUI knows of no button after any one went up.
    person.simulate_mouse_move(inside + point(px(5.), px(5.)), None, none);
    wait_so("the move", cx, |_| {
        came(&desk, &["button: Left, down: false", "PointerMoved"])
    });
    let up = "Button { button: Right, down: false }";
    assert!(!came(&desk, &[up]), "{:?}", inputs(&desk));
    VisualTestContext::from_window(window, cx).simulate_mouse_up(inside, right, none);
    wait_so("the end", cx, |_| came(&desk, &[up]));
}

/// On Linux a key has the sign that `AltGr` gives it, and here that is a German keyboard.
#[gpui_kit::test]
fn a_key_goes_up_also_when_alt_gr_changed_its_name(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["island.bsn"]);
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    activate(window, cx);
    choose("island.bsn", window, cx);
    wait_for("the picture", cx, draws("island.bsn"));
    for (down, up) in [("@", "q"), ("q", "@")] {
        key_down(down, window, cx);
        // The app took this one when it went down.
        key_up("enter", window, cx);
        cx.run_until_parked();
        let early = format!("Key {{ key: Sign('{down}'), down: false");
        assert!(!came(&desk, &[&early]), "{:?}", inputs(&desk));
        key_up(up, window, cx);
        let up = format!("Key {{ key: Sign('{down}'), down: false, again: false }}");
        wait_so("the key", cx, |_| came(&desk, &[&up]));
    }
}

/// Returns the file with the scenes that stay closed.
fn closed_scenes(desk: &Desk) -> String {
    let folders = desk.folders().unwrap();
    fs::read_to_string(folders.data().join("scenes.toml")).unwrap_or_default()
}

#[gpui_kit::test]
fn two_scenes_that_open_again_are_both_forgiven(cx: &mut TestAppContext) {
    let names = ["crash-a.bsn", "crash-b.bsn"];
    let (desk, folder) = prepare(&names);
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    for name in names {
        choose(name, window, cx);
        wait_words("This scene stays closed", cx);
    }
    wait_so("the list", cx, |_| {
        names.iter().all(|name| closed_scenes(&desk).contains(name))
    });
    fs::write(desk.path("programs/repaired"), "").unwrap();
    click("open-again", cx);
    go_to("crash-a.bsn", window, cx);
    click("open-again", cx);
    wait_for("the picture", cx, draws("crash-a.bsn"));
    go_to("crash-b.bsn", window, cx);
    wait_for("the picture", cx, draws("crash-b.bsn"));
    wait_so("an empty list", cx, |_| {
        !names.iter().any(|name| closed_scenes(&desk).contains(name))
    });
}

#[gpui_kit::test]
fn a_scene_is_not_remembered_when_the_engine_had_another_reason(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["lost.bsn"]);
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    choose("lost.bsn", window, cx);
    wait_words("This scene stays closed", cx);
    wait_words("The connection to the graphics card was lost", cx);
    assert_eq!(starts(&desk).len(), 2);
    act(window, "wrensmith::CloseProject", cx);
    wait_id("projects", cx);
    assert!(!closed_scenes(&desk).contains("lost.bsn"));
}
