// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Layouts that are saved, named, used and deleted.

use std::time::{Duration, Instant};

use wrensmith_project::window_place::{WindowFile, WindowOwner};

use super::*;

#[gpui_kit::test]
fn the_layout_comes_back_after_a_restart(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    act(window, toggle("agent"), cx);
    act(window, panels::MoveLeft, cx);
    act(window, panels::Wider, cx);
    act(window, toggle("assets"), cx);
    let shown = on_screen(cx);
    // Closing the window saves what did not settle yet.
    act(window, CloseWindow, cx);
    cx.quit();
    let mut cx = cx.new_app();
    start(around.path(), &mut cx);
    assert_eq!(on_screen(&cx), shown);
    assert_eq!(side("agent", &cx), Some(Side::Left));
    assert_eq!(width(Side::Left, &cx), Some(px(292.)));
}

#[gpui_kit::test]
fn a_panel_that_is_gone_leaves_the_rest_and_keeps_its_place(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    act(window, toggle("agent"), cx);
    act(window, panels::MoveLeft, cx);
    wait(cx);
    cx.quit();
    // This app has every panel but the agent.
    let mut cx = cx.new_app();
    let fewer = |cx: &mut App| {
        for kind in kinds() {
            if kind.name() != "agent" {
                panels::add(kind, cx);
            }
        }
    };
    let window = start_app_with(around.path(), fewer, &mut cx);
    let shown = cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.find_all_by_role(Role::Tab).len()
    });
    assert_eq!(shown.unwrap(), 5, "nobody sees the one that is gone");
    act(window, toggle("console"), &mut cx);
    wait(&mut cx);
    cx.quit();
    let mut cx = cx.new_app();
    start(around.path(), &mut cx);
    assert_eq!(side("agent", &cx), Some(Side::Left));
    assert!(on_screen(&cx).contains(&"console"));
}

#[gpui_kit::test]
fn a_file_that_cannot_be_used_gives_the_layout_of_the_app(cx: &mut TestAppContext) {
    for text in [
        "[[[",
        "version = 1\npanels = \"{\"\n",
        "version = 9\npanels = \"\"\n",
    ] {
        let around = tempfile::tempdir().unwrap();
        let file = layout_file(around.path());
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, text).unwrap();
        let mut cx = cx.new_app();
        let window = start(around.path(), &mut cx);
        assert_eq!(on_screen(&cx), ["scene", "view", "assets", "inspector"]);
        act(window, toggle("scene"), &mut cx);
        wait(&mut cx);
        let now = fs::read_to_string(&file).unwrap();
        assert_eq!(now == text, text.contains('9'), "only a newer file stays");
        cx.quit();
    }
}

#[gpui_kit::test]
fn a_layout_with_a_name_is_saved_used_and_deleted(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    act(window, toggle("agent"), cx);
    act(window, panels::MoveLeft, cx);
    assert!(!can(window, &Delete, cx), "the one of the app has no name");
    act(window, Save, cx);
    cx.simulate_keystrokes(window, "M i n e enter");
    cx.run_until_parked();
    let named = Use {
        name: "Mine".into(),
    };
    assert!(cx.read(|cx| cx.global::<Menus>().state(&named).is_some()));
    act(window, Reset, cx);
    assert_eq!(side("agent", cx), Some(Side::Right));
    cx.quit();

    let mut cx = cx.new_app();
    let window = start(around.path(), &mut cx);
    act(window, named.clone(), &mut cx);
    assert_eq!(side("agent", &cx), Some(Side::Left));
    act(window, Delete, &mut cx);
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        let delete = window.find_by_label("Delete").bounds().center();
        window.pointer_down(delete, MouseButton::Left, cx);
        window.pointer_up(delete, MouseButton::Left, cx);
    })
    .unwrap();
    cx.run_until_parked();
    assert!(cx.read(|cx| cx.global::<Menus>().state(&named).is_none()));
    assert_eq!(side("agent", &cx), Some(Side::Left), "the panels stay");
    assert_eq!(open_topics(&mut cx), []);
}

#[gpui_kit::test]
fn a_named_layout_that_is_not_saved_is_told(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    let file = around.path().join("data/layouts.toml");
    fs::write(&file, "version = 9\n").unwrap();
    act(window, Save, cx);
    cx.simulate_keystrokes(window, "A enter");
    cx.run_until_parked();
    assert_eq!(open_topics(cx), [Topic::LayoutNotSaved]);
    assert_eq!(fs::read_to_string(&file).unwrap(), "version = 9\n");
}

fn name_of(workspace: &Entity<Workspace>, cx: &TestAppContext) -> Option<String> {
    cx.read(|cx| workspace.read(cx).name().map(ToString::to_string))
}

#[gpui_kit::test]
fn a_layout_can_be_deleted_as_soon_as_it_has_a_name(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    assert!(state(&Delete, cx).off.is_some());
    save_as_mine(window, cx);
    assert!(state(&Delete, cx).off.is_none());
    act(window, Delete, cx);
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find_by_label("Cancel").focused(), Some(true));
    })
    .unwrap();
    click_label("Delete", window, cx);
    assert!(state(&Delete, cx).off.is_some());
}

/// The end of the app can come before the background had time for the layout.
#[gpui_kit::test]
fn the_end_of_the_app_waits_for_a_named_layout(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    let workspace = workspace(cx);
    cx.update_window(window, |_, window, cx| {
        workspace.update(cx, |it, cx| it.save_as("Mine".into(), window, cx));
        layouts::save_the_rest(cx).unwrap()();
    })
    .unwrap();
    let files = LayoutFiles::new(&folders(around.path()));
    assert_eq!(files.read_named().unwrap()[0].name, "Mine");
}

/// Nothing that a person chose last gets lost, also when every background thread of GPUI waits for a disk.
#[gpui_kit::test]
fn the_end_of_the_app_saves_everything_without_a_background_thread(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    act(window, toggle("agent"), cx);
    resize_window(window, 1111., 777., cx);
    cx.executor().set_block_on_ticks(0..=0);
    cx.update(|cx| cx.dispatch_action(&crate::theme::Dark));
    let settings = around.path().join("settings/settings.toml");
    let project = ProjectRoot::open(project(around.path())).unwrap();
    let places = WindowFile::new(&folders(around.path()));
    let layouts = LayoutFiles::new(&folders(around.path()));
    let owner = owner(around.path());
    // Windows can refuse to read a file while another one takes its place.
    let missing = || {
        let text = fs::read_to_string(&settings).unwrap_or_default();
        let places = places.read().unwrap_or_default();
        let place = places.get(WindowOwner::Project(&project));
        let is_wide = place.is_some_and(|place| place.bounds.width() > 1110.);
        let layout = layouts.read(&owner).ok().flatten();
        let is_there = [
            ("the theme", text.contains("theme = \"dark\"")),
            ("the place", is_wide),
            ("the layout", layout.is_some()),
        ];
        let missing = is_there.into_iter().filter(|(_, is_there)| !is_there);
        missing.map(|(what, _)| what).collect::<Vec<_>>()
    };
    assert_eq!(missing(), ["the theme", "the place", "the layout"]);
    cx.quit();
    let end = Instant::now() + Duration::from_secs(20);
    while !missing().is_empty() && Instant::now() < end {
        std::thread::yield_now();
    }
    assert_eq!(missing(), [""; 0]);
}

#[gpui_kit::test]
fn the_side_that_opened_last_stays_after_a_restart(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    resize_window(window, 800., 500., cx);
    act(window, panels::ToggleLeftSide, cx);
    act(window, CloseWindow, cx);
    cx.quit();
    let mut cx = cx.new_app();
    let window = start(around.path(), &mut cx);
    resize_window(window, 800., 500., &mut cx);
    assert_eq!(width(Side::Left, &cx), Some(px(260.)));
    assert_eq!(width(Side::Right, &cx), None);
}

#[gpui_kit::test]
fn a_named_layout_that_cannot_be_read_is_not_offered(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let file = around.path().join("data/layouts.toml");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    let text = "version = 1\n[[layout]]\nname = \"Mine\"\npanels = \"{\"\n";
    fs::write(&file, text).unwrap();
    start(around.path(), cx);
    assert!(cx.read(|cx| cx.global::<Menus>().state(&named("Mine")).is_none()));
    assert_eq!(
        fs::read_to_string(&file).unwrap(),
        text,
        "nothing is thrown away"
    );
}

#[gpui_kit::test]
fn a_deleted_layout_is_gone_in_every_window_and_every_file(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let first = start(around.path(), cx);
    save_as_mine(first, cx);
    wait(cx);
    let one = workspace(cx);
    open_window(&around.path().join("other"), cx);
    let (two, second) = (workspace(cx), cx.windows()[1]);
    act(second, named("Mine"), cx);
    assert_eq!(name_of(&two, cx).as_deref(), Some("Mine"));
    act(second, Delete, cx);
    click_label("Delete", second, cx);
    assert_eq!((name_of(&one, cx), name_of(&two, cx)), (None, None));
    act(first, toggle("scene"), cx);
    wait(cx);
    assert_eq!(saved(around.path()).unwrap().name, None);
}

/// The file of a project can still hold the name of a layout that is gone since.
#[gpui_kit::test]
fn a_window_does_not_bring_back_the_name_of_a_deleted_layout(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    save_as_mine(window, cx);
    wait(cx);
    cx.quit();
    fs::remove_file(around.path().join("data/layouts.toml")).unwrap();
    let mut cx = cx.new_app();
    let window = start(around.path(), &mut cx);
    assert_eq!(name_of(&workspace(&cx), &cx), None);
    act(window, CloseWindow, &mut cx);
    assert_eq!(saved(around.path()).unwrap().name, None);
}

/// A name that cannot be found is not deleted when nobody could read all the names.
#[gpui_kit::test]
fn a_window_keeps_its_name_when_the_named_layouts_cannot_be_read(cx: &mut TestAppContext) {
    let unusable = "version = 1\n[[layout]]\nname = \"Mine\"\npanels = \"{\"\n";
    for text in ["version = 9\n", "[[layout", unusable] {
        let around = tempfile::tempdir().unwrap();
        let mut first = cx.new_app();
        let window = start(around.path(), &mut first);
        save_as_mine(window, &mut first);
        wait(&mut first);
        first.quit();
        fs::write(around.path().join("data/layouts.toml"), text).unwrap();
        let mut second = cx.new_app();
        let window = start(around.path(), &mut second);
        let name = name_of(&workspace(&second), &second);
        assert_eq!(name.as_deref(), Some("Mine"), "{text}");
        act(window, toggle("scene"), &mut second);
        act(window, CloseWindow, &mut second);
        second.quit();
        let kept = saved(around.path()).unwrap().name;
        assert_eq!(kept.as_deref(), Some("Mine"), "{text}");
    }
}

#[gpui_kit::test]
fn a_layout_that_was_not_written_is_tried_again_at_the_end(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    // A file stands where the folder has to be.
    let folder = around.path().join("data/layouts");
    fs::write(&folder, "").unwrap();
    act(window, toggle("scene"), cx);
    wait(cx);
    assert!(folder.is_file());
    fs::remove_file(&folder).unwrap();
    cx.quit();
    assert!(saved(around.path()).is_some());
}

#[gpui_kit::test]
fn a_screen_reader_says_why_a_name_does_not_work(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    save_as_mine(window, cx);
    act(window, Save, cx);
    let replaces = "This replaces the layout with the same name.".to_owned();
    let said = live_words(window, cx);
    assert!(said.contains(&replaces), "{said:?}");
    cx.simulate_keystrokes(window, &["a"; 41].join(" "));
    let said = live_words(window, cx);
    assert!(
        said.contains(&"This name is too long. Use at most 40 letters.".to_owned()),
        "{said:?}"
    );
}

#[gpui_kit::test]
fn a_split_keeps_its_sizes_after_a_restart_and_in_a_named_layout(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    split_the_middle(window, cx);
    go_to("console", window, cx);
    act(window, panels::Wider, cx);
    let before = places(window, cx);
    save_as_mine(window, cx);
    act(window, Reset, cx);
    act(window, named("Mine"), cx);
    assert_eq!(places(window, cx), before);
    act(window, CloseWindow, cx);
    cx.quit();
    for _ in 0..2 {
        let mut cx = cx.new_app();
        let window = start(around.path(), &mut cx);
        resize_window(window, 1440., 900., &mut cx);
        assert_eq!(places(window, &mut cx), before);
        act(window, CloseWindow, &mut cx);
        cx.quit();
    }
}

#[gpui_kit::test]
fn the_focus_returns_after_a_question_from_the_layout_menu(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    act(window, toggle("inspector"), cx);
    act(window, toggle("inspector"), cx);
    for keys in ["escape", "M i n e enter"] {
        click_label("Layout: Default", window, cx);
        click_label("Save the layout…", window, cx);
        cx.simulate_keystrokes(window, keys);
        cx.executor()
            .advance_clock(std::time::Duration::from_secs(1));
        cx.run_until_parked();
        assert_eq!(focused(window, cx), Some("inspector"), "{keys}");
    }
}

#[gpui_kit::test]
fn the_name_of_the_layout_of_the_app_is_taken(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    act(window, Save, cx);
    cx.simulate_keystrokes(window, "d e f a u l t");
    let taken = "The layout of the app has this name. Choose another one.".to_owned();
    let said = live_words(window, cx);
    assert!(said.contains(&taken), "{said:?}");
    cx.simulate_keystrokes(window, "enter");
    cx.run_until_parked();
    assert_eq!(cx.read(layouts::names), [""; 0]);
}

/// A person can repair by hand what the app could not read.
#[gpui_kit::test]
fn a_layout_that_makes_no_sense_is_copied_before_it_is_replaced(cx: &mut TestAppContext) {
    for text in ["", "version = 1\n", "version = 1\npanels = \"{\"\n"] {
        let around = tempfile::tempdir().unwrap();
        let folder = around.path().join("data/layouts");
        fs::create_dir_all(&folder).unwrap();
        let file = layout_file(around.path());
        let name = file.file_stem().unwrap().to_str().unwrap().to_owned();
        fs::write(&file, text).unwrap();
        let mut cx = cx.new_app();
        let window = start(around.path(), &mut cx);
        for _ in 0..2 {
            act(window, toggle("scene"), &mut cx);
            wait(&mut cx);
        }
        let copy = folder.join(format!("{name}.broken-1.toml"));
        assert_eq!(fs::read_to_string(&copy).unwrap(), text);
        let second = folder.join(format!("{name}.broken-2.toml"));
        assert!(!second.exists(), "one is enough");
        cx.quit();
    }
}

/// The layout button has the headings and the panels of the designs.
#[gpui_kit::test]
fn the_layout_button_offers_the_panels_too(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    click_label("Layout: Default", window, cx);
    let panels = cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        let items = window.find_all_by_role(Role::MenuItem);
        // The row of menus in the window has a "Tools" too, and the open menu comes after it.
        let console = items.iter().rfind(|item| item.label() == Some("Tools"));
        let at = console.unwrap().bounds().center();
        window.pointer_down(at, MouseButton::Left, cx);
        window.pointer_up(at, MouseButton::Left, cx);
    });
    panels.unwrap();
    cx.run_until_parked();
    assert!(on_screen(cx).contains(&"console"));
}
