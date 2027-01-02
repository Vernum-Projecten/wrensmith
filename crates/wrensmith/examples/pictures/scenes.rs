// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The scenes of a project. The engine of this build draws them, and the program that stands for
//! it in the tests shows what can go wrong.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui_kit::test::{TestEventExt, TestQueryExt, TestWindowExt};
use gpui_kit::{App, MouseButton, Pixels, Point, Role, Window, point, px};
use wrensmith_project::ProjectRoot;
use wrensmith_project::trust::identity;
use wrensmith_scene::file::{InProject, Recovery, SceneName};
use wrensmith_scene::{Author, Command, Edit, OpenScene};

use super::desk::{self, Desk};
use super::folders;
use super::projects::{Made, Scene, new_desk};
use super::sample;
use super::stand_in::{StandIn, ready};

const GAME: &str = "fn main() { bevy::run() }\n";
/// A scene with one thing.
pub(super) const HUT: &str = "#Hut\n";
/// A scene with a ball that stands above the ground, for use in another one.
const VILLAGE: &str = "#Village bevy_ecs::hierarchy::Children [ #Ball \
    bevy_mesh::components::Mesh3d(\"models/shapes.gltf#Mesh1/Primitive0\") \
    bevy_pbr::mesh_material::MeshMaterial3d<bevy_pbr::pbr_material::StandardMaterial>\
    (\"models/shapes.gltf#Material0/std\") bevy_transform::components::transform::Transform \
    { translation: glam::Vec3 { x: 2.0, y: 1.0, z: 0.0 } } ]\n";
/// The bracket in its third line has no end.
const MISTAKE: &str = "#Hut\nChildren [\n    #Door(\n";

const GROUP: &str = if cfg!(target_os = "macos") {
    "cmd-g"
} else {
    "ctrl-g"
};

const EVERYTHING: &str = if cfg!(target_os = "macos") {
    "cmd-a"
} else {
    "ctrl-a"
};

const FIND: &str = if cfg!(target_os = "macos") {
    "cmd-f"
} else {
    "ctrl-f"
};

/// Things in other things, and some without a name.
const ISLAND: &str = "#Sun bevy_light::directional_light::DirectionalLight
--
bevy_ecs::name::Name(\"Game camera\") bevy_camera::components::Camera3d
--
#Creatures
bevy_ecs::hierarchy::Children [
    bevy_ecs::name::Name(\"Kestrel 41\")
    bevy_ecs::hierarchy::Children [
        #Body
        --
        #Skeleton
        bevy_ecs::hierarchy::Children [ #Head ]
    ]
    --
    bevy_ecs::name::Name(\"Forager 4\")
    --
    bevy_ecs::name::Name(\"Forager 9\")
]
--
#Rocks
bevy_ecs::hierarchy::Children [ #Large -- #Small ]
--
bevy_light::point_light::PointLight
--
bevy_ecs::name::Name(\"A very long name that somebody gave a thing of this island\")
";

/// Returns a program that the build put beside the examples.
fn built(name: &str) -> Result<PathBuf, Box<dyn Error>> {
    let own = std::env::current_exe()?;
    let folder = own.ancestors().nth(2).ok_or("no folder")?;
    let program = folder.join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
    if program.is_file() {
        Ok(program)
    } else {
        Err(format!("build {name} first").into())
    }
}

/// Makes a computer with this engine, and a game with these scenes.
pub(super) fn game(
    engine: &str,
    scenes: &[(&str, &str)],
) -> Result<(Desk, PathBuf), Box<dyn Error>> {
    let mut desk = new_desk()?;
    desk.has_engine(&built("wrensmith_stand_in")?, &built(engine)?)?;
    let folder = desk.game("evolution", GAME)?;
    for (name, text) in scenes {
        desk::write(&folder.join("assets").join(name), text)?;
    }
    Ok((desk, folder))
}

pub(super) fn open(desk: Desk, folder: &Path) -> Result<Scene, Box<dyn Error>> {
    let mut scene = Scene::open(desk)?;
    scene.open_folder(folder)?;
    scene.click("trust")?;
    scene.wait_for("project")?;
    Ok(scene)
}

pub(super) fn show(scene: &mut Scene, name: &str) -> Made {
    let tab = format!("scene:assets/{name}");
    scene.run("panel::Open", Some(serde_json::json!({ "tab": tab })))
}

pub(super) fn wait_for_the_picture(scene: &mut Scene) -> Made {
    scene.wait("the picture", &|window| {
        window.try_find("view").is_some() && window.try_find("scene-card").is_none()
    })
}

pub(crate) fn draw_all(to: &Path) -> Made {
    folders::folders(to)?;
    let (desk, folder) = game("wrensmith_engine", &[])?;
    let mut scene = open(desk, &folder)?;
    scene.wait_for("no-scenes")?;
    scene.draw("scenes-none", to)?;
    drop(scene);

    let cubes = sample::deep_scene(49)?;
    let scenes = [
        ("island.bsn", cubes.as_str()),
        ("creatures/herd.bsn", &cubes),
        ("empty.bsn", ""),
    ];
    let (desk, folder) = game("wrensmith_engine", &scenes)?;
    std::fs::create_dir_all(folder.join("assets/models"))?;
    sample::write_cube(&folder.join("assets"), [0.3, 0.6, 0.2])?;
    let mut scene = open(desk, &folder)?;
    show(&mut scene, "creatures/herd.bsn")?;
    show(&mut scene, "island.bsn")?;
    wait_for_the_picture(&mut scene)?;
    scene.has_view = true;
    scene.click("view")?;
    scene.wait_for("move")?;
    scene.click("move")?;
    scene.draw("scene", to)?;
    scene.run("scene::ToggleSnapping", None)?;
    scene.draw("scene-snap", to)?;
    scene.draw_strong("scene-snap", to)?;
    scene.click("side")?;
    scene.draw_usual("scene-sides", to)?;
    let window = scene.window().ok_or("no window")?;
    super::frame::type_keys(&mut scene.cx, window, "escape");
    scene.run("scene::LookFromTop", None)?;
    scene.draw("scene-from-the-top", to)?;
    scene.run("scene::LookInPerspective", None)?;
    scene.click("speed")?;
    scene.draw_usual("scene-speeds", to)?;
    super::frame::type_keys(&mut scene.cx, window, "escape");
    scene.make_smallest()?;
    scene.click("view-menu")?;
    super::frame::type_keys(&mut scene.cx, window, "down enter");
    scene.draw_now("scene-view-menu-smallest", to)?;
    super::frame::type_keys(&mut scene.cx, window, "escape escape");
    show(&mut scene, "empty.bsn")?;
    scene.wait_for("add-first")?;
    scene.draw("scene-empty", to)?;
    drop(scene);
    work(to)?;
    tree(to)?;
    gone(to)?;
    waits(to)?;
    right_to_left(to)?;
    faults_of_the_card(to)?;
    troubles(to)
}

/// Adds things to a scene, while another program changes its file.
pub(crate) fn work(to: &Path) -> Made {
    let ground = "#Floor bevy_mesh::components::Mesh3d(\"models/shapes.gltf#Mesh6/Primitive0\") \
        bevy_pbr::mesh_material::MeshMaterial3d<bevy_pbr::pbr_material::StandardMaterial>\
        (\"models/shapes.gltf#Material0/std\") bevy_transform::components::transform::Transform \
        -- #Sun bevy_light::directional_light::DirectionalLight { shadow_maps_enabled: true } \
        bevy_transform::components::transform::Transform { rotation: \
        glam::Quat { x: -0.43046, y: 0.22414, z: 0.11208, w: 0.86719 } }";
    let (desk, folder) = game("wrensmith_engine", &[("island.bsn", ground)])?;
    wrensmith_project::shapes::bring(&ProjectRoot::open(&folder)?, Path::new("assets"))?;
    std::fs::create_dir_all(folder.join("assets/models"))?;
    sample::write_cube(&folder.join("assets"), [0.3, 0.6, 0.2])?;
    desk::write(&folder.join("assets/levels/village.bsn"), VILLAGE)?;
    desk::write(&folder.join("assets/empty.bsn"), "")?;
    let mut scene = open(desk, &folder)?;
    show(&mut scene, "island.bsn")?;
    wait_for_the_picture(&mut scene)?;
    scene.has_view = true;
    scene.run("scene::Add", None)?;
    scene.wait_for("add")?;
    scene.draw("add", to)?;
    let window = scene.window().ok_or("no window")?;
    super::frame::type_keys(&mut scene.cx, window, "f r o m");
    scene.draw("add-from-the-project", to)?;
    super::frame::type_keys(
        &mut scene.cx,
        window,
        "backspace backspace backspace backspace",
    );
    super::frame::type_keys(&mut scene.cx, window, "c a");
    scene.draw("add-search", to)?;
    super::frame::type_keys(&mut scene.cx, window, "enter");
    scene.wait("the edit", &|window| {
        window.try_find("bar-undo").is_some() && window.try_find("add").is_none()
    })?;
    scene.draw("add-done", to)?;
    for (keys, name) in [("m o d e l s", "add-model"), ("v i l l", "add-scene")] {
        scene.run("scene::Add", None)?;
        scene.wait_for("add")?;
        super::frame::type_keys(&mut scene.cx, window, keys);
        scene.settle()?;
        super::frame::type_keys(&mut scene.cx, window, "enter");
        scene.wait("the end of the list", &|window| {
            window.try_find("add").is_none()
        })?;
        scene.draw(name, to)?;
    }
    scene.run("panel::CloseTab", None)?;
    scene.wait_for("unsaved-question")?;
    scene.draw("unsaved-tab", to)?;
    scene.click("stay")?;
    fs::write(folder.join("assets/island.bsn"), HUT)?;
    scene.wait_for("file-changed")?;
    scene.draw("scene-file-changed", to)?;
    show(&mut scene, "empty.bsn")?;
    scene.wait_for("add-first")?;
    scene.draw("scene-empty", to)?;
    drop(scene);
    only_the_game(to)?;
    coming(to)?;
    unsaved(to)
}

/// Making, renaming and deleting scenes.
pub(crate) fn files(to: &Path) -> Made {
    const STARTS: &str =
        "#[cfg(any())]\nfn first() { queue_spawn_scene(bsn! { :\"island.bsn\" }); }\n";
    const ALL: &str = if cfg!(target_os = "macos") {
        "cmd-a"
    } else {
        "ctrl-a"
    };
    let scenes = [
        ("island.bsn", HUT),
        ("burrow.bsn", HUT),
        ("first_winter.bsn", HUT),
        ("levels/village.bsn", ":\"island.bsn\" #One"),
        ("levels/caves.bsn", ":\"island.bsn\" #Two"),
    ];
    let (desk, folder) = game("wrensmith_engine", &scenes)?;
    let trash = desk.path("trash");
    desk::write(&folder.join("src/lib.rs"), STARTS)?;
    let mut scene = open(desk, &folder)?;
    show(&mut scene, "burrow.bsn")?;
    wait_for_the_picture(&mut scene)?;
    scene.has_view = true;
    let window = scene.window().ok_or("no window")?;
    scene.run("scene::Add", None)?;
    scene.wait_for("add")?;
    super::frame::type_keys(&mut scene.cx, window, "enter");
    scene.wait("the edit", &|window| {
        window.try_find("bar-undo").is_some() && window.try_find("add").is_none()
    })?;
    let list = serde_json::json!({ "panel": "scenes" });
    scene.run("panel::Toggle", Some(list))?;
    scene.draw("scenes-list", to)?;
    scene.draw_strong("scenes-list", to)?;
    choose(&mut scene, "first_winter.bsn", MouseButton::Right)?;
    scene.draw("scenes-menu", to)?;
    super::frame::type_keys(&mut scene.cx, window, "down down enter");
    scene.wait_for("rename")?;
    scene.draw("scenes-name", to)?;
    super::frame::type_keys(&mut scene.cx, window, "i s l a n d");
    scene.wait_for("rename-problem")?;
    scene.draw("scenes-name-taken", to)?;
    scene.draw_strong("scenes-name-taken", to)?;
    super::frame::type_keys(&mut scene.cx, window, "escape");
    scene.settle()?;

    choose(
        &mut scene,
        "island.bsn, The game starts here",
        MouseButton::Right,
    )?;
    super::frame::type_keys(&mut scene.cx, window, "down down enter");
    scene.wait_for("rename")?;
    super::frame::type_keys(&mut scene.cx, window, ALL);
    super::frame::type_keys(&mut scene.cx, window, "b e a c h enter");
    scene.wait_for("rename-question")?;
    scene.draw("scenes-rename", to)?;
    super::frame::type_keys(&mut scene.cx, window, "escape");
    scene.settle()?;
    scene.run("scene::Delete", None)?;
    scene.wait("the question", &|window| window.try_find("ok").is_some())?;
    scene.draw("scenes-delete", to)?;
    super::frame::type_keys(&mut scene.cx, window, "escape");
    scene.settle()?;

    choose(&mut scene, "burrow.bsn, Not saved yet", MouseButton::Right)?;
    super::frame::type_keys(&mut scene.cx, window, "down down down down enter");
    scene.wait_for("unsaved-question")?;
    scene.draw("scenes-delete-unsaved", to)?;
    // The first press behind a menu is for the window alone.
    scene.click("save-and-close")?;
    scene.click("save-and-close")?;
    scene.wait("the end of the question", &|window| {
        window.try_find("unsaved-question").is_none()
    })?;
    scene.wait("no tab", &|window| window.try_find("view").is_none())?;
    scene.settle()?;
    scene.draw("scenes-no-trash", to)?;
    fs::create_dir_all(&trash)?;
    choose(&mut scene, "burrow.bsn", MouseButton::Right)?;
    super::frame::type_keys(&mut scene.cx, window, "down down down down enter");
    scene.wait("the file in the trash", &|_| {
        trash.join("burrow.bsn").exists()
    })?;
    scene.settle()?;
    scene.draw("scenes-deleted", to)?;
    desk::write(&trash.join("no-answer"), "")?;
    choose(&mut scene, "first_winter.bsn", MouseButton::Right)?;
    super::frame::type_keys(&mut scene.cx, window, "down down down down enter");
    scene.wait("the file out of its place", &|_| {
        trash.join("first_winter.bsn").exists()
    })?;
    scene.settle()?;
    scene.draw("scenes-away", to)?;
    scene.click("new-scene")?;
    scene.wait_for("scene-form")?;
    scene.draw("scenes-new", to)?;
    scene.draw_strong("scenes-new", to)?;
    drop(scene);
    let (desk, folder) = game("wrensmith_engine", &[])?;
    let mut scene = open(desk, &folder)?;
    scene.wait_for("no-scenes")?;
    scene.draw("scenes-none", to)
}

/// Clicks on a row of the list of scenes.
pub(super) fn choose(scene: &mut Scene, row: &str, button: MouseButton) -> Made {
    let row = place(scene, row)?;
    pointer(scene, |window, cx| {
        window.pointer_down(row, button, cx);
        window.pointer_up(row, button, cx);
    })
}

/// Leaves an edit of a scene that no file has, as a crash leaves it.
pub(super) fn keep_work(desk: &Desk, folder: &Path, scene: &str) -> Made {
    let things = OpenScene::from_file(HUT)?.document().all_things();
    keep_edits(desk, folder, scene, HUT, vec![Edit::Duplicate { things }])
}

/// The same with these edits of a scene with this text.
pub(super) fn keep_edits(
    desk: &Desk,
    folder: &Path,
    scene: &str,
    text: &str,
    edits: Vec<Edit>,
) -> Made {
    let mut open = OpenScene::from_file(text)?;
    open.run(&Command::new(Author::Person, edits))?;
    let game = ProjectRoot::open(folder)?;
    let file = game.resolve(format!("assets/{scene}"))?;
    let own = identity(&game).map(|project| InProject {
        project,
        path: format!("assets/{scene}"),
    });
    let name = SceneName::new(file.absolute().display().to_string(), own);
    Recovery::of(&open, &name).save(&Recovery::folder(&desk.folders()?))?;
    Ok(())
}

/// A game that goes on until somebody stops it.
const PLAYS: &str = "fn main() { std::thread::sleep(std::time::Duration::from_secs(600)) }\n";

/// The same question while a first cube waits for its file, after a try to save it, and when its file cannot be written.
pub(crate) fn coming(to: &Path) -> Made {
    const SCENES: [&str; 2] = ["creatures/herd.bsn", "island.bsn"];
    let texts = SCENES.map(|name| (name, HUT));
    let (desk, folder) = game("wrensmith_stand_in", &texts)?;
    for name in SCENES {
        keep_work(&desk, &folder, name)?;
    }
    let silent = desk.path("silent");
    let mut scene = open(desk, &folder)?;
    scene.wait_for("run-game")?;
    for name in SCENES {
        show(&mut scene, name)?;
        wait_for_the_picture(&mut scene)?;
    }
    fs::write(&silent, "")?;
    scene.run("scene::Add", None)?;
    scene.wait_for("add")?;
    scene.settle()?;
    let window = scene.window().ok_or("no window")?;
    super::frame::type_keys(&mut scene.cx, window, "c u b enter");
    scene.run("wrensmith::CloseProject", None)?;
    let waits = |window: &Window| {
        let save = window.try_find("save-and-close");
        window.try_find(("coming", 0_usize)).is_some()
            && save.is_some_and(|it| it.disabled() != Some(true))
    };
    scene.wait("what comes", &waits)?;
    scene.draw("unsaved-coming", to)?;
    scene.click("save-and-close")?;
    scene.wait("the answer", &waits)?;
    scene.draw("unsaved-still-coming", to)?;
    // A file stands where a folder has to be.
    fs::write(folder.join("assets/models"), "")?;
    fs::remove_file(&silent)?;
    scene.click("save-and-close")?;
    scene.wait("the reason", &|window| {
        window.try_find(("no-value", 0_usize)).is_some()
    })?;
    scene.draw("unsaved-did-not-work", to)?;
    all_saved(to)
}

/// The 3D view does not say what a click was for, and then nothing turns out to be unsaved.
fn all_saved(to: &Path) -> Made {
    let (desk, folder) = game("wrensmith_stand_in", &[("island-numb.bsn", HUT)])?;
    let mut scene = open(desk, &folder)?;
    show(&mut scene, "island-numb.bsn")?;
    wait_for_the_picture(&mut scene)?;
    scene.click("view")?;
    scene.run("wrensmith::CloseProject", None)?;
    scene.wait_for("go-on")?;
    scene.draw("unsaved-all-saved", to)
}

/// The same question when nothing is unsaved.
fn only_the_game(to: &Path) -> Made {
    let (desk, folder) = game("wrensmith_stand_in", &[("island.bsn", HUT)])?;
    desk::write(&folder.join("src/main.rs"), PLAYS)?;
    let mut scene = open(desk, &folder)?;
    scene.wait_for("run-game")?;
    scene.run("wrensmith::RunGame", None)?;
    scene.wait_for("bar-stop")?;
    scene.run("wrensmith::CloseProject", None)?;
    scene.wait_for("unsaved-question")?;
    scene.draw("unsaved-game", to)
}

/// The question before a project, the app and a restart take unsaved work with them.
pub(crate) fn unsaved(to: &Path) -> Made {
    const SCENES: [&str; 2] = ["creatures/herd.bsn", "island.bsn"];
    let texts = SCENES.map(|name| (name, HUT));
    let (mut desk, folder) = game("wrensmith_stand_in", &texts)?;
    desk::write(&folder.join("src/main.rs"), PLAYS)?;
    let second = desk.game("farm", GAME)?;
    desk::write(&second.join("assets/barn.bsn"), HUT)?;
    for name in SCENES {
        keep_work(&desk, &folder, name)?;
    }
    keep_work(&desk, &second, "barn.bsn")?;
    desk.updater = Some(Arc::new(StandIn::new(ready())).updater());
    let mut scene = open(desk, &folder)?;
    scene.wait_for("run-game")?;
    for name in SCENES {
        show(&mut scene, name)?;
        wait_for_the_picture(&mut scene)?;
    }
    scene.run("wrensmith::RunGame", None)?;
    scene.wait_for("bar-stop")?;
    scene.run("wrensmith::CloseProject", None)?;
    scene.wait_for("unsaved-question")?;
    scene.draw("unsaved-project", to)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let closed = folder.join("assets/creatures");
        let usual = fs::metadata(&closed)?.permissions();
        fs::set_permissions(&closed, fs::Permissions::from_mode(0o500))?;
        scene.click("save-and-close")?;
        // The other scene is saved, and its row goes.
        scene.wait("the reason", &|window| {
            window.find_all(("unsaved", 1_usize)).is_empty()
        })?;
        scene.settle()?;
        scene.draw("unsaved-failed", to)?;
        scene.draw_strong("unsaved-failed", to)?;
        fs::set_permissions(&closed, usual)?;
    }
    scene.click("stay")?;
    fs::remove_file(folder.join("assets/island.bsn"))?;
    scene.wait_for("file-gone")?;
    scene.run("wrensmith::CloseProject", None)?;
    scene.wait_for("unsaved-question")?;
    scene.draw("unsaved-gone", to)?;
    scene.click("stay")?;
    scene.click("save-again")?;

    let second = second.to_str().ok_or("no text")?;
    let data = serde_json::json!({ "folder": second });
    scene.run("projects::OpenRecent", Some(data))?;
    scene.click("trust")?;
    scene.wait("the other window", &|window| {
        window.try_find("trust").is_none() && window.try_find("bar-stop").is_none()
    })?;
    show(&mut scene, "barn.bsn")?;
    // The other window shows a picture too.
    scene.wait("the work of the other window", &|window| {
        window.try_find("bar-stop").is_none() && window.try_find("bar-undo").is_some()
    })?;
    scene.run("wrensmith::Quit", None)?;
    scene.wait_for("unsaved-question")?;
    scene.draw("unsaved-quit", to)?;
    scene.click("stay")?;
    scene.click("update")?;
    scene.click("restart")?;
    scene.wait_for("unsaved-question")?;
    scene.draw("unsaved-restart", to)
}

/// The things of a scene as a tree, and what a person does with them there.
#[expect(
    clippy::disallowed_methods,
    reason = "a pointer has its place in pixels"
)]
pub(crate) fn tree(to: &Path) -> Made {
    let (desk, folder) = game(
        "wrensmith_engine",
        &[("island.bsn", ISLAND), ("new.bsn", "")],
    )?;
    let mut scene = open(desk, &folder)?;
    show(&mut scene, "island.bsn")?;
    wait_for_the_picture(&mut scene)?;
    scene.wait_for("arrow")?;
    scene.has_view = true;
    for row in ["Creatures", "Kestrel 41"] {
        let at = place(&mut scene, row)?;
        pointer(&mut scene, |window, cx| {
            window.pointer_down(at, MouseButton::Left, cx);
            window.pointer_up(at, MouseButton::Left, cx);
            window.press("right", cx);
        })?;
        scene.settle()?;
    }
    scene.draw("tree", to)?;
    // The group is hidden with everything in it, and the rocks are locked.
    for (row, key) in [("Creatures", "h"), ("Rocks", "l")] {
        let at = place(&mut scene, row)?;
        pointer(&mut scene, |window, cx| {
            window.pointer_down(at, MouseButton::Left, cx);
            window.pointer_up(at, MouseButton::Left, cx);
            window.press(key, cx);
        })?;
    }
    scene.wait("the marks", &|window| {
        let buttons = window.find_all_by_role(Role::Button);
        let is_locked = |label: &str| label.contains(" is locked");
        buttons.iter().any(|it| it.label().is_some_and(is_locked))
    })?;
    scene.draw("tree-hidden", to)?;
    let sun = place(&mut scene, "Sun")?;
    pointer(&mut scene, |window, cx| window.pointer_move(sun, None, cx))?;
    scene.draw_now("tree-eye", to)?;
    for (row, key) in [("Rocks", "l"), ("Creatures", "h"), ("Kestrel 41", "")] {
        let at = place(&mut scene, row)?;
        pointer(&mut scene, |window, cx| {
            window.pointer_down(at, MouseButton::Left, cx);
            window.pointer_up(at, MouseButton::Left, cx);
            if !key.is_empty() {
                window.press(key, cx);
            }
        })?;
    }
    pointer(&mut scene, |window, cx| window.press("f2", cx))?;
    scene.draw("tree-rename", to)?;
    pointer(&mut scene, |window, cx| window.press("escape", cx))?;

    let from = place(&mut scene, "Kestrel 41")?;
    let behind = place(&mut scene, "Forager 4")? + point(px(0.), px(9.));
    let rocks = place(&mut scene, "Rocks")?;
    let held = Some(MouseButton::Left);
    pointer(&mut scene, |window, cx| {
        window.pointer_down(from, MouseButton::Left, cx);
        window.pointer_move(from + point(px(9.), px(0.)), held, cx);
        window.pointer_move(behind, held, cx);
    })?;
    scene.draw_now("tree-drag-behind", to)?;
    pointer(&mut scene, |window, cx| {
        window.pointer_move(rocks, held, cx);
    })?;
    scene.draw_now("tree-drag-into", to)?;
    // It falls nowhere.
    pointer(&mut scene, |window, cx| {
        window.pointer_up(point(px(5.), px(5.)), MouseButton::Left, cx);
    })?;

    let at = place(&mut scene, "Forager 4")?;
    pointer(&mut scene, |window, cx| {
        window.pointer_down(at, MouseButton::Right, cx);
        window.pointer_up(at, MouseButton::Right, cx);
    })?;
    scene.draw_usual("tree-menu", to)?;
    pointer(&mut scene, |window, cx| window.press("escape", cx))?;
    pointer(&mut scene, |window, cx| window.press(FIND, cx))?;
    for letter in ["f", "o", "r", "a"] {
        pointer(&mut scene, |window, cx| window.press(letter, cx))?;
    }
    scene.draw("tree-search", to)?;
    pointer(&mut scene, |window, cx| window.press("z", cx))?;
    scene.draw_usual("tree-search-nothing", to)?;
    pointer(&mut scene, |window, cx| window.press("escape", cx))?;
    group(&mut scene, to)?;
    let sun = place(&mut scene, "Sun")?;
    pointer(&mut scene, |window, cx| {
        window.pointer_down(sun, MouseButton::Left, cx);
        window.pointer_up(sun, MouseButton::Left, cx);
        window.press(EVERYTHING, cx);
    })?;
    scene.settle()?;
    pointer(&mut scene, |window, cx| window.press("h", cx))?;
    scene.wait_for("show-all")?;
    scene.draw("tree-all-hidden", to)?;
    show(&mut scene, "new.bsn")?;
    scene.wait_for("add-first")?;
    scene.draw_usual("tree-empty", to)
}

/// Puts the first two things into a group, and opens it.
fn group(scene: &mut Scene, to: &Path) -> Made {
    let sun = place(scene, "Sun")?;
    pointer(scene, |window, cx| {
        window.pointer_down(sun, MouseButton::Left, cx);
        window.pointer_up(sun, MouseButton::Left, cx);
        window.press("shift-down", cx);
    })?;
    scene.settle()?;
    pointer(scene, |window, cx| window.press(GROUP, cx))?;
    scene.wait("the group", &|window| {
        let rows = window.find_all_by_role(Role::TreeItem);
        rows.iter().any(|row| row.label() == Some("Group"))
    })?;
    pointer(scene, |window, cx| window.press("right", cx))?;
    scene.draw("tree-group", to)
}

/// Returns the middle of a row.
pub(super) fn place(scene: &mut Scene, row: &str) -> Result<Point<Pixels>, Box<dyn Error>> {
    let place = |window: &Window| {
        let mut trees = window.find_all_by_role(Role::TreeItem);
        // A hidden or a locked one says so behind its name.
        let is_it = |label: &str| label.split(", ").next() == Some(row);
        trees.retain(|it| it.label().is_some_and(is_it));
        let mut rows = window.find_all_by_role(Role::ListItem);
        rows.retain(|it| it.label() == Some(row));
        let row = trees.iter().chain(&rows).next();
        row.map(|row| row.bounds().center())
    };
    scene.wait(row, &|window| place(window).is_some())?;
    let window = scene.window().ok_or("no window")?;
    let at = scene
        .cx
        .update_window(window, |_, window, _| place(window))?;
    Ok(at.ok_or("no row")?)
}

pub(super) fn pointer(scene: &mut Scene, does: impl FnOnce(&mut Window, &mut App)) -> Made {
    let window = scene.window().ok_or("no window")?;
    // A window behind another one tells nobody that the focus went.
    scene
        .cx
        .update_window(window, |_, window, _| window.activate_window())?;
    scene.cx.run_until_parked();
    scene.cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        does(window, cx);
    })?;
    scene.cx.run_until_parked();
    Ok(())
}

/// The disk takes long for each scene, and the list of background work says how each one went.
pub(crate) fn slow(to: &Path) -> Made {
    let scenes = [
        ("herd.bsn", HUT),
        ("fence.bsn", HUT),
        ("barn.bsn", "#Hut ("),
    ];
    let (desk, folder) = game("wrensmith_stand_in", &scenes)?;
    let silent = desk.path("silent");
    let mut scene = open(desk, &folder)?;
    scene.wait_for("run-game")?;
    let wait_long = |scene: &mut Scene, name: &str| -> Made {
        fs::write(&silent, "")?;
        show(scene, name)?;
        scene.wait("the scene in the list", &|window| stop_of(window).is_some())
    };
    scene.click("work")?;
    for name in ["herd.bsn", "barn.bsn"] {
        wait_long(&mut scene, name)?;
        fs::remove_file(&silent)?;
        scene.wait("the end", &|window| stop_of(window).is_none())?;
    }
    wait_long(&mut scene, "fence.bsn")?;
    let window = scene.window().ok_or("no window")?;
    scene.cx.update_window(window, |_, window, cx| {
        if let Some(place) = stop_of(window) {
            window.pointer_down(place, MouseButton::Left, cx);
            window.pointer_up(place, MouseButton::Left, cx);
        }
    })?;
    scene.wait("the end", &|window| stop_of(window).is_none())?;
    fs::remove_file(&silent)?;
    wait_long(&mut scene, "fence.bsn")?;
    scene.draw("work-scenes", to)?;
    Ok(fs::remove_file(&silent)?)
}

/// Returns the place of the button that stops something.
fn stop_of(window: &Window) -> Option<Point<Pixels>> {
    let mut all = (1..20_u64).flat_map(|number| window.find_all(("stop-work", number)));
    all.next().map(|button| button.bounds().center())
}

/// The file of an open scene goes, and the save of it fails at first.
pub(crate) fn gone(to: &Path) -> Made {
    let cubes = sample::deep_scene(49)?;
    let scenes = [("creatures/herd.bsn", HUT), ("island.bsn", cubes.as_str())];
    let (desk, folder) = game("wrensmith_engine", &scenes)?;
    std::fs::create_dir_all(folder.join("assets/models"))?;
    sample::write_cube(&folder.join("assets"), [0.3, 0.6, 0.2])?;
    // The other scene has an edit from before a crash.
    let mut herd = OpenScene::from_file(HUT)?;
    let things = herd.document().all_things();
    herd.run(&Command::new(
        Author::Person,
        vec![Edit::Duplicate { things }],
    ))?;
    let game = ProjectRoot::open(&folder)?;
    let file = game.resolve("assets/creatures/herd.bsn")?;
    let own = identity(&game).map(|project| InProject {
        project,
        path: "assets/creatures/herd.bsn".to_owned(),
    });
    let name = SceneName::new(file.absolute().display().to_string(), own);
    Recovery::of(&herd, &name).save(&Recovery::folder(&desk.folders()?))?;
    let mut scene = open(desk, &folder)?;
    show(&mut scene, "island.bsn")?;
    wait_for_the_picture(&mut scene)?;
    fs::remove_file(folder.join("assets/island.bsn"))?;
    scene.wait_for("file-gone")?;
    scene.has_view = true;
    scene.draw("scene-file-gone", to)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let assets = folder.join("assets");
        let usual = fs::metadata(&assets)?.permissions();
        fs::set_permissions(&assets, fs::Permissions::from_mode(0o500))?;
        scene.click("save-again")?;
        scene.wait_for("save-failed")?;
        scene.draw("scene-file-gone-failed", to)?;
        fs::set_permissions(&assets, usual)?;
    }
    Ok(())
}

/// Scenes that are inside each other, as the one in front and further inside.
pub(crate) fn circle(to: &Path) -> Made {
    let (desk, folder) = game(
        "wrensmith_engine",
        &[
            ("herd.bsn", "#Herd :\"town.bsn\""),
            ("town.bsn", "#Town :\"farm.bsn\""),
            ("farm.bsn", "#Farm :\"herd.bsn\""),
            ("island.bsn", "#Island :\"herd.bsn\""),
        ],
    )?;
    let mut scene = open(desk, &folder)?;
    for (file, name) in [
        ("herd.bsn", "scene-circle"),
        ("island.bsn", "scene-circle-inside"),
    ] {
        show(&mut scene, file)?;
        scene.wait_for("take-out")?;
        scene.has_view = true;
        scene.draw(name, to)?;
    }
    Ok(())
}

/// What the tab shows until there is a picture.
fn waits(to: &Path) -> Made {
    for file in ["waits.bsn", "prepares.bsn", "hangs.bsn"] {
        let (desk, folder) = game("wrensmith_stand_in", &[(file, "")])?;
        let sizes = desk.path("programs/sizes");
        let mut scene = open(desk, &folder)?;
        show(&mut scene, file)?;
        if file == "hangs.bsn" {
            scene.wait_for("start-again")?;
        } else {
            // The engine hears the size of the view when it is there, and then of the scene.
            scene.wait("the engine", &|_| {
                fs::metadata(&sizes).is_ok_and(|about| about.len() > 0)
            })?;
        }
        scene.has_view = true;
        let name = file.trim_end_matches(".bsn");
        scene.draw(&format!("scene-{name}"), to)?;
    }
    let (desk, folder) = game("wrensmith_stand_in", &[("island.bsn", HUT)])?;
    desk::write(&desk.path("programs/mute"), "")?;
    let mut scene = open(desk, &folder)?;
    show(&mut scene, "island.bsn")?;
    scene.wait_for("scene-card")?;
    scene.draw("scene-starts", to)
}

fn right_to_left(to: &Path) -> Made {
    let (desk, folder) = game("wrensmith_stand_in", &[("odd.bsn", HUT), ("empty.bsn", "")])?;
    desk.speak("ar-XB")?;
    let mut scene = open(desk, &folder)?;
    show(&mut scene, "odd.bsn")?;
    wait_for_the_picture(&mut scene)?;
    scene.draw("scene-rtl", to)?;
    show(&mut scene, "empty.bsn")?;
    scene.wait_for("add-first")?;
    scene.draw("scene-rtl-empty", to)
}

/// A fault of the graphics card, while the app tries again and after it gave up.
fn faults_of_the_card(to: &Path) -> Made {
    // Only the scene can need that shader, so it stays closed, and the card is not to blame.
    for (fault, button) in [("card", "start-again"), ("shader", "open-again")] {
        let (desk, folder) = game("wrensmith_stand_in", &[("island.bsn", HUT)])?;
        desk::write(&desk.path("programs/ends"), &format!("{fault} ").repeat(5))?;
        let starts = desk.path("programs/starts");
        let mut scene = open(desk, &folder)?;
        show(&mut scene, "island.bsn")?;
        scene.wait("the fourth engine", &|_| {
            fs::read_to_string(&starts).is_ok_and(|all| all.lines().count() >= 4)
        })?;
        scene.draw(&format!("scene-{fault}-again"), to)?;
        scene.wait_for(button)?;
        scene.draw(&format!("scene-{fault}-gave-up"), to)?;
    }
    Ok(())
}

fn troubles(to: &Path) -> Made {
    for (file, text, words) in [
        ("crash.bsn", HUT, "left-closed"),
        ("mistake.bsn", MISTAKE, "refused"),
    ] {
        let (desk, folder) = game("wrensmith_stand_in", &[(file, text)])?;
        let mut scene = open(desk, &folder)?;
        show(&mut scene, file)?;
        scene.wait_for("open-again")?;
        scene.draw(&format!("scene-{words}"), to)?;
    }
    let (desk, folder) = game("wrensmith_stand_in", &[("mistake.bsn", MISTAKE)])?;
    // It ends at the second look at the mistake, and no other one comes.
    desk::write(&desk.path("programs/ends"), "later")?;
    let dies = desk.path("programs/dies");
    let mut scene = open(desk, &folder)?;
    show(&mut scene, "mistake.bsn")?;
    scene.wait_for("open-again")?;
    desk::write(&dies, "")?;
    scene.click("open-again")?;
    scene.wait_for("start-again")?;
    scene.draw("scene-refused-and-gave-up", to)?;
    let (desk, folder) = game("wrensmith_stand_in", &[("odd.bsn", HUT)])?;
    let mut scene = open(desk, &folder)?;
    show(&mut scene, "odd.bsn")?;
    wait_for_the_picture(&mut scene)?;
    scene.draw("scene-problems", to)?;
    let (desk, folder) = game("wrensmith_stand_in", &[("island.bsn", HUT)])?;
    desk::write(&desk.path("programs/dies"), "")?;
    let mut scene = Scene::open(desk)?;
    scene.open_folder(&folder)?;
    scene.click("open-without-trust")?;
    scene.wait_for("project")?;
    show(&mut scene, "island.bsn")?;
    scene.wait_for("decide")?;
    scene.draw("scene-not-trusted", to)?;
    scene.click("decide")?;
    scene.click("trust")?;
    scene.wait_for("start-again")?;
    scene.draw("scene-gave-up", to)
}

/// Draws the bars at the sides: where a person works, with names, and with the mouse on one.
pub(crate) fn places(to: &Path) -> Made {
    let (desk, folder) = game(
        "wrensmith_engine",
        &[("island.bsn", ISLAND), ("new.bsn", "")],
    )?;
    let mut scene = open(desk, &folder)?;
    show(&mut scene, "island.bsn")?;
    wait_for_the_picture(&mut scene)?;
    scene.wait_for("arrow")?;
    scene.has_view = true;
    scene.draw("places", to)?;
    scene.draw_strong("places", to)?;
    scene.click("bar-problems")?;
    scene.click("bar-problems")?;
    scene.draw("places-below", to)?;
    scene.click("cog")?;
    for key in ["down", "down", "down", "right"] {
        pointer(&mut scene, |window, cx| window.press(key, cx))?;
    }
    scene.draw("places-cog", to)?;
    for key in ["escape", "escape"] {
        pointer(&mut scene, |window, cx| window.press(key, cx))?;
    }
    scene.draw_smallest("places-button", to, |scene| scene.click("place"))?;
    scene.click("bar-inspector")?;
    scene.click("bar-inspector")?;
    scene.draw("places-right", to)?;
    scene.click("bar-inspector")?;
    scene.draw("places-hidden", to)?;
    for _ in 0..2 {
        pointer(&mut scene, |window, cx| window.press("f6", cx))?;
    }
    scene.draw_usual("places-keyboard", to)?;
    let window = scene.window().ok_or("no window")?;
    scene.cx.update_window(window, |_, window, cx| {
        let names = cx.build_action("bars::ShowNames", None)?;
        window.dispatch_action(names, cx);
        Ok::<_, Box<dyn std::error::Error>>(())
    })??;
    scene.settle()?;
    scene.draw("places-names", to)?;
    // Something that no file has yet, for the dot.
    scene.run("scene::Add", None)?;
    scene.wait_for("add")?;
    super::frame::type_keys(&mut scene.cx, window, "enter");
    scene.wait("the dot", &|window| {
        window.try_find("bar-undo").is_some() && window.try_find("add").is_none()
    })?;
    scene.draw("places-unsaved", to)
}
