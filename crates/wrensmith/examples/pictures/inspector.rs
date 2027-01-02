// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The inspector beside a scene that the engine of this build draws.

use std::error::Error;
use std::path::Path;

use gpui_kit::test::{ElementSnapshot, TestEventExt, TestQueryExt, TestWindowExt};
use gpui_kit::{AnyWindowHandle, MouseButton, Role, ScrollDelta, Window, point, rems};
use wrensmith_project::{ProjectRoot, colours};

use crate::desk;
use crate::frame::type_keys;
use crate::projects::Scene;
use crate::sample;
use crate::scenes::{game, open, show, wait_for_the_picture};

type Made = Result<(), Box<dyn Error>>;

/// One thing with each kind of field, and a part that the code does not have.
const PARTS: &str = "
    bevy_light::point_light::PointLight {
        color: bevy_color::color::Color::Srgba(
            bevy_color::srgba::Srgba { red: 1.0, green: 0.76, blue: 0.42, alpha: 1.0 }
        ),
        intensity: 2000000.0,
        shadow_maps_enabled: true,
    }
    bevy_camera::visibility::Visibility::Visible
    bevy_sprite::text2d::Text2d(\"The Golden Sheep\")
    village::Hunger { now: 3 }
";

/// The keys for all of a text. These pictures are made on macOS and Linux.
const ALL: &str = if cfg!(target_os = "macos") {
    "cmd-a"
} else {
    "ctrl-a"
};

const CUBE: &str = "#Cube
bevy_mesh::components::Mesh3d(\"models/cube.gltf#Mesh0/Primitive0\")
bevy_pbr::mesh_material::MeshMaterial3d<bevy_pbr::pbr_material::StandardMaterial>(\"materials/cbcbcb.gltf#Material0/std\")
bevy_transform::components::transform::Transform
--
#Other
bevy_mesh::components::Mesh3d(\"models/cube.gltf#Mesh0/Primitive0\")
bevy_pbr::mesh_material::MeshMaterial3d<bevy_pbr::pbr_material::StandardMaterial>(\"materials/cbcbcb.gltf#Material0/std\")
bevy_transform::components::transform::Transform { translation: glam::Vec3 { x: 2.0 } }
--
#Sun
bevy_light::directional_light::DirectionalLight
bevy_transform::components::transform::Transform {
    translation: glam::Vec3 { x: 30.0 },
    rotation: glam::Quat { x: -0.5, y: 0.25, z: 0.0, w: 0.8291562 },
}
";

/// The thing that the engine describes that stands in.
const INN: &str = "#Inn
village::House { rooms: 3, height: 2.5, sign: \"Inn\" }
bevy_transform::components::transform::Transform { translation: glam::Vec3 { x: 2.0 } }
";

/// The row with the colour of a simple shape.
const COLOUR: &str =
    "value-0bevy_pbr::mesh_material::MeshMaterial3d<bevy_pbr::pbr_material::StandardMaterial>";

pub(crate) fn draw_all(to: &Path) -> Made {
    // The sun would stand in the middle too, and a click takes the mark of a light first.
    let turned = "rotation: glam::Quat { x: -0.5";
    let text = sample::deep_scene(1)?.replace(
        turned,
        &format!("translation: glam::Vec3 {{ x: 30.0 }}, {turned}"),
    ) + PARTS;
    let (desk, folder) = game("wrensmith_engine", &[("island.bsn", &text)])?;
    std::fs::create_dir_all(folder.join("assets/models"))?;
    sample::write_cube(&folder.join("assets"), [0.3, 0.6, 0.2])?;
    let mut scene = open(desk, &folder)?;
    scene.wait_for("inspector-empty")?;
    scene.draw("inspector-no-scene", to)?;
    show(&mut scene, "island.bsn")?;
    wait_for_the_picture(&mut scene)?;
    scene.has_view = true;
    scene.draw("inspector-nothing", to)?;
    scene.settle()?;
    scene.click("view")?;
    scene.wait_for("parts")?;
    scene.draw("inspector", to)?;
    type_in(&mut scene, "Position X", "-")?;
    scene.wait_for("refused")?;
    scene.draw("inspector-refused", to)?;
    type_in(&mut scene, "Position X", "1.5")?;
    type_in(&mut scene, "Rotation Y", "30")?;
    scene.draw("inspector-after", to)?;
    scene.click("more")?;
    scene.draw("inspector-changed", to)?;
    drop(scene);
    colour(to)?;
    shades(to)?;
    unseen(to)?;
    choices(to)?;
    titles(to)?;
    tips(to)?;
    things(to)?;
    turns(to)?;
    files(to)?;
    add_component(to)?;
    others(to)
}

/// A cube gets another colour, and the engine reads the new file.
fn colour(to: &Path) -> Made {
    let (desk, folder) = game("wrensmith_engine", &[("cube.bsn", CUBE)])?;
    let assets = folder.join("assets");
    std::fs::create_dir_all(assets.join("models"))?;
    sample::write_cube(&assets, [0.3, 0.6, 0.2])?;
    colours::bring(&ProjectRoot::open(&folder)?, Path::new("assets"), [0xcb; 3])?;
    let mut scene = open(desk, &folder)?;
    show(&mut scene, "cube.bsn")?;
    wait_for_the_picture(&mut scene)?;
    scene.has_view = true;
    scene.settle()?;
    scene.click("view")?;
    scene.wait_for("parts")?;
    scene.settle()?;
    scene.click(COLOUR)?;
    scene.settle()?;
    scene.draw("inspector-colour-open", to)?;
    let window = scene.window().ok_or("no window")?;
    scene.cx.update_window(window, |_, window, cx| {
        let fields = window.find_all_by_role(Role::TextInput);
        let hex = fields.iter().find(|it| it.value() == Some("#CBCBCB"));
        let place = hex.map(|it| it.bounds().center());
        if let Some(place) = place {
            window.pointer_down(place, MouseButton::Left, cx);
            window.pointer_up(place, MouseButton::Left, cx);
        }
        window.press(ALL, cx);
        window.input("#D8593B", cx);
        window.press("enter", cx);
    })?;
    scene.wait("the edit", &|_| {
        assets.join("materials/d8593b.gltf").exists()
    })?;
    scene.settle()?;
    scene.draw("inspector-colour", to)?;
    drag(&mut scene, window, to)?;
    troubles(&mut scene, &assets.join("materials/d8593b.gltf"), to)
}

/// The list with the ready curves, for a component of a game.
fn curve(to: &Path) -> Made {
    const DOOR: &str =
        "#Inn\nvillage::Door { opens: bevy_curve::easing::EaseFunction::CubicInOut }\n";
    let (desk, folder) = game("wrensmith_stand_in", &[("door.bsn", DOOR)])?;
    let mut scene = open(desk, &folder)?;
    show(&mut scene, "door.bsn")?;
    wait_for_the_picture(&mut scene)?;
    scene.settle()?;
    scene.click("view")?;
    scene.wait_for("parts")?;
    scene.click("value-opens")?;
    scene.settle()?;
    scene.draw("inspector-curves", to)?;
    // A list keeps the side where it opened, so this size gets its own.
    let window = scene.window().ok_or("no window")?;
    scene
        .cx
        .update_window(window, |_, window, cx| window.press("escape", cx))?;
    scene.make_smallest_at_200()?;
    scene.click("choice")?;
    scene.settle()?;
    scene.draw_now("inspector-curves-light-smallest-200", to)
}

/// A light that glows, in a scene with other colours.
pub(crate) fn shades(to: &Path) -> Made {
    let light = |name: &str, colour: &str| {
        format!(
            "--\n#{name}\nbevy_light::point_light::PointLight {{ color: bevy_color::color::Color::{colour} }}\n\
             bevy_transform::components::transform::Transform {{ translation: glam::Vec3 {{ x: 9.0 }} }}\n"
        )
    };
    let plain = |parts: [f32; 3]| {
        let [red, green, blue] = parts;
        format!(
            "Srgba(bevy_color::srgba::Srgba {{ red: {red:?}, green: {green:?}, blue: {blue:?}, alpha: 1.0 }})"
        )
    };
    let glow = "bevy_light::point_light::PointLight { color: bevy_color::color::Color::LinearRgba(\
                bevy_color::linear_rgba::LinearRgba { red: 4.0, green: 0.6, blue: 0.25, alpha: 1.0 }) }";
    let (cube, _) = CUBE.split_once("--").ok_or("no cube")?;
    let lights = [
        [0.5, 0.75, 0.3],
        [0.1, 0.25, 0.4],
        [1., 0.9, 0.75],
        [0.95, 0.7, 0.2],
    ];
    let lights = lights.map(plain).map(|colour| light("Lamp", &colour));
    let text = format!("{cube}{glow}\n{}", lights.concat());
    let (desk, folder) = game("wrensmith_engine", &[("glow.bsn", &text)])?;
    let assets = folder.join("assets");
    std::fs::create_dir_all(assets.join("models"))?;
    sample::write_cube(&assets, [0.3, 0.6, 0.2])?;
    colours::bring(&ProjectRoot::open(&folder)?, Path::new("assets"), [0xcb; 3])?;
    let mut scene = open(desk, &folder)?;
    show(&mut scene, "glow.bsn")?;
    wait_for_the_picture(&mut scene)?;
    scene.has_view = true;
    scene.settle()?;
    scene.click("view")?;
    scene.wait_for("parts")?;
    scene.settle()?;
    scene.click("value-color")?;
    scene.wait_for("here")?;
    scene.settle()?;
    scene.draw("inspector-shades-field", to)?;
    for name in ["Sliders", "Colours"] {
        let window = scene.window().ok_or("no window")?;
        scene.cx.update_window(window, |_, window, cx| {
            let tabs = window.find_all_by_role(Role::Tab);
            let tab = tabs.iter().find(|it| it.label() == Some(name));
            if let Some(place) = tab.map(|it| it.bounds().center()) {
                window.pointer_down(place, MouseButton::Left, cx);
                window.pointer_up(place, MouseButton::Left, cx);
            }
        })?;
        scene.settle()?;
        scene.draw(&format!("inspector-shades-{}", name.to_lowercase()), to)?;
    }
    drop(scene);
    curve(to)
}

/// Drags the cube up by the letter of its height. The view has the new place while the button is still down.
fn drag(scene: &mut Scene, window: AnyWindowHandle, to: &Path) -> Made {
    let at = scene.cx.update_window(window, |_, window, _| {
        let all = window.elements();
        let field = all.iter().rfind(|it| it.label() == Some("Position Y"))?;
        Some((field.bounds(), rems(0.6).to_pixels(window.rem_size())))
    })?;
    let (field, way) = at.ok_or("no Position Y")?;
    let mut at = point(field.left() + way, field.center().y);
    scene.cx.update_window(window, |_, window, cx| {
        window.pointer_down(at, MouseButton::Left, cx);
    })?;
    for _ in 0..13 {
        at.x += way;
        scene.cx.update_window(window, |_, window, cx| {
            window.pointer_move(at, Some(MouseButton::Left), cx);
        })?;
        scene.settle()?;
    }
    scene.draw("inspector-drag", to)?;
    scene.cx.update_window(window, |_, window, cx| {
        window.pointer_up(at, MouseButton::Left, cx);
    })?;
    Ok(())
}

/// Another program takes the file of the colour away and changes it, and a text that is no value meets the end.
fn troubles(scene: &mut Scene, file: &Path, to: &Path) -> Made {
    let window = scene.window().ok_or("no window")?;
    std::fs::remove_file(file)?;
    for name in ["gone", "changed"] {
        // The line below the field belongs to the row too.
        scene.cx.update_window(window, |_, window, cx| {
            let all = window.elements();
            let is_it = |label: Option<&str>| label == Some("Colour, #D8593B");
            let place = all.iter().find(|it| is_it(it.label()));
            if let Some(place) = place.map(|it| it.bounds().center()) {
                window.pointer_down(place, MouseButton::Left, cx);
                window.pointer_up(place, MouseButton::Left, cx);
            }
        })?;
        scene.settle()?;
        scene
            .cx
            .update_window(window, |_, window, cx| window.press("escape", cx))?;
        scene.wait_for("colour-trouble")?;
        scene.settle()?;
        scene.draw(&format!("inspector-colour-{name}"), to)?;
        desk::write(file, "{}")?;
    }
    scene.cx.update_window(window, |_, window, cx| {
        let place = window.find_by_label("Position X").bounds().center();
        window.pointer_down(place, MouseButton::Left, cx);
        window.pointer_up(place, MouseButton::Left, cx);
        window.press(ALL, cx);
        window.input("1.000,5", cx);
    })?;
    scene.cx.update_window(window, |_, window, cx| {
        let close = cx.build_action("wrensmith::CloseProject", None)?;
        window.dispatch_action(close, cx);
        Ok::<_, Box<dyn std::error::Error>>(())
    })??;
    scene.wait_for("unsaved-question")?;
    scene.draw("inspector-question", to)
}

/// Each reason why nobody can see a chosen thing. Another program writes them into the file, one after the other.
fn unseen(to: &Path) -> Made {
    const MESH: &str = "bevy_mesh::components::Mesh3d(\"models/shapes.gltf#Mesh0/Primitive0\")";
    const MATERIAL: &str = "bevy_pbr::mesh_material::MeshMaterial3d<bevy_pbr::pbr_material::StandardMaterial>(\"models/shapes.gltf#Material0/std\")";
    const HIDDEN: &str = "bevy_camera::visibility::Visibility::Hidden";
    let text = |group: &str, mesh: &str, material: &str, place: &str| {
        let transform = "bevy_transform::components::transform::Transform";
        format!(
            "#Camera bevy_camera::components::Camera3d {transform} {{ translation: glam::Vec3 {{ z: 5.0 }} }}\n\
             --\n#Creatures {transform} {group}\nbevy_ecs::hierarchy::Children [\n    \
             #Kestrel {mesh} {material} {transform} {{ {place} }}\n]\n"
        )
    };
    let (desk, folder) = game(
        "wrensmith_engine",
        &[("island.bsn", &text("", MESH, MATERIAL, ""))],
    )?;
    let assets = folder.join("assets");
    wrensmith_project::shapes::bring(&ProjectRoot::open(&folder)?, &assets)?;
    let mut scene = open(desk, &folder)?;
    show(&mut scene, "island.bsn")?;
    wait_for_the_picture(&mut scene)?;
    scene.has_view = true;
    scene.settle()?;
    scene.click("view")?;
    scene.wait_for("parts")?;
    let gone = MESH.replace("shapes", "kestrel");
    for (name, file) in [
        (
            "hidden",
            text("", MESH, &format!("{MATERIAL} {HIDDEN}"), ""),
        ),
        ("inside", text(HIDDEN, MESH, MATERIAL, "")),
        (
            "size",
            text(
                "",
                MESH,
                MATERIAL,
                "scale: glam::Vec3 { x: 0.0, y: 0.0, z: 0.0 }",
            ),
        ),
        ("file", text("", &gone, MATERIAL, "")),
        ("mesh", text("", "", MATERIAL, "")),
        ("material", text("", MESH, "", "")),
        (
            "view",
            text("", MESH, MATERIAL, "translation: glam::Vec3 { x: 90.0 }"),
        ),
        (
            "far",
            text("", MESH, MATERIAL, "translation: glam::Vec3 { z: -9000.0 }"),
        ),
    ] {
        desk::write(&assets.join("island.bsn"), &file)?;
        // Nothing else on the screen says that the new file is there.
        scene.settle()?;
        scene.wait_for("unseen")?;
        scene.draw(&format!("unseen-{name}"), to)?;
    }
    Ok(())
}

/// Gives a game the library of this version.
fn loads_its_scenes(folder: &Path) -> Made {
    let manifest = folder.join("Cargo.toml");
    let now = env!("CARGO_PKG_VERSION");
    let git = "git = \"https://github.com/Vernum-Projecten/wrensmith\"";
    let loader = format!("[dependencies]\nwrensmith_loader = {{ {git}, tag = \"v{now}\" }}\n");
    let text = std::fs::read_to_string(&manifest)?.replace("[dependencies]\n", &loader);
    desk::write(&manifest, &text)?;
    Ok(())
}

/// Waits until the engine drew what it loads in the background.
fn drawn(scene: &mut Scene) -> Made {
    for _ in 0..8 {
        std::thread::sleep(std::time::Duration::from_secs(1));
        scene.settle()?;
    }
    Ok(())
}

/// A scene before its sky, the way to it, and the sky in the 3D view.
pub(crate) fn sky(to: &Path) -> Made {
    let cubes = CUBE.replace("materials/cbcbcb", "models/cube");
    // The view begins where the camera stands.
    let text = format!(
        "{cubes}--\n#Viewer bevy_camera::components::Camera3d {} {{ translation: glam::Vec3 {{ x: 1.0, y: 1.4, z: 6.0 }} }}",
        sample::TRANSFORM
    );
    let (desk, folder) = game("wrensmith_engine", &[("island.bsn", &text)])?;
    std::fs::create_dir_all(folder.join("assets/models"))?;
    sample::write_cube(&folder.join("assets"), [0.3, 0.6, 0.2])?;
    loads_its_scenes(&folder)?;
    let mut scene = open(desk, &folder)?;
    show(&mut scene, "island.bsn")?;
    wait_for_the_picture(&mut scene)?;
    scene.has_view = true;
    drawn(&mut scene)?;
    scene.draw("sky-before", to)?;
    let window = scene.window().ok_or("no window")?;
    scene.run("scene::Add", None)?;
    scene.wait_for("add")?;
    type_keys(&mut scene.cx, window, "s k y");
    scene.draw("sky-add", to)?;
    type_keys(&mut scene.cx, window, "enter");
    scene.wait_for("add-component-question")?;
    scene.draw("sky-asks", to)?;
    // The app takes no Enter in a window that just came to the front.
    scene
        .cx
        .update_window(window, |_, window, _| window.activate_window())?;
    scene.settle()?;
    type_keys(&mut scene.cx, window, "enter");
    drawn(&mut scene)?;
    scene.draw("sky-after", to)
}

/// The window with every component, and the question before one that needs more than itself.
pub(crate) fn add_component(to: &Path) -> Made {
    let text = format!(
        "{} -- #Viewer bevy_camera::components::Camera3d -- #Map bevy_camera::components::Camera3d \
        bevy_camera::camera::Camera {{ is_active: false }}",
        sample::deep_scene(1)?
    );
    let (desk, folder) = game("wrensmith_engine", &[("island.bsn", &text)])?;
    std::fs::create_dir_all(folder.join("assets/models"))?;
    sample::write_cube(&folder.join("assets"), [0.3, 0.6, 0.2])?;
    loads_its_scenes(&folder)?;
    let mut scene = open(desk, &folder)?;
    show(&mut scene, "island.bsn")?;
    wait_for_the_picture(&mut scene)?;
    scene.has_view = true;
    scene.settle()?;
    scene.click("view")?;
    scene.wait_for("parts")?;
    let window = scene.window().ok_or("no window")?;
    let ask = |scene: &mut Scene| -> Made {
        scene.run("scene::AddComponent", None)?;
        scene.wait_for("add-component")
    };
    ask(&mut scene)?;
    scene.draw("add-component", to)?;
    type_keys(&mut scene.cx, window, "r e a l space a i r");
    scene.draw("add-component-sky", to)?;
    type_keys(&mut scene.cx, window, "enter");
    scene.wait_for("add-component-question")?;
    scene.draw("add-component-asks-sky", to)?;
    type_keys(&mut scene.cx, window, "escape");
    ask(&mut scene)?;
    type_keys(&mut scene.cx, window, "c a m e r a space t h a t");
    scene.draw("add-component-cameras", to)?;
    type_keys(&mut scene.cx, window, "escape");
    type_keys(&mut scene.cx, window, "f l i e s enter");
    scene.wait_for("add-component-question")?;
    scene.draw("add-component-asks-flying", to)?;
    type_keys(&mut scene.cx, window, "escape");
    ask(&mut scene)?;
    type_keys(&mut scene.cx, window, "f o g");
    scene.draw("add-component-search", to)?;
    type_keys(&mut scene.cx, window, "x x");
    scene.draw("add-component-nothing", to)?;
    type_keys(&mut scene.cx, window, "escape escape");
    // The next time, this one stands below "Used lately".
    ask(&mut scene)?;
    type_keys(&mut scene.cx, window, "f o g enter");
    scene.settle()?;
    ask(&mut scene)?;
    scene.draw("add-component-lately", to)?;
    // The app takes no Enter in a window that just came to the front.
    scene
        .cx
        .update_window(window, |_, window, _| window.activate_window())?;
    type_keys(&mut scene.cx, window, "shift-tab end up up");
    type_keys(&mut scene.cx, window, "enter");
    scene.draw("add-component-later", to)?;
    type_keys(&mut scene.cx, window, "e y e s enter");
    scene.wait_for("add-component-question")?;
    scene.draw("add-component-asks-camera", to)?;
    type_keys(&mut scene.cx, window, "escape");
    ask(&mut scene)?;
    type_keys(
        &mut scene.cx,
        window,
        "s h o w space t h e space t r i a n g l e s",
    );
    scene.draw("add-component-belongs-on", to)?;
    type_keys(&mut scene.cx, window, "enter");
    scene.wait_for("add-missing")?;
    scene.draw("add-component-asks-missing", to)?;
    // Without it, the inspector says that the component does nothing.
    scene.click("add-missing")?;
    scene.click("add-it")?;
    scene.settle()?;
    scene.draw("inspector-does-nothing", to)?;
    drop(scene);
    // The engine of this build has no light with rays, and the one that stands in says that it has.
    let (desk, folder) = game("wrensmith_stand_in", &[("valued.bsn", INN)])?;
    let mut scene = open(desk, &folder)?;
    show(&mut scene, "valued.bsn")?;
    wait_for_the_picture(&mut scene)?;
    scene.click("view")?;
    scene.wait_for("parts")?;
    ask(&mut scene)?;
    let window = scene.window().ok_or("no window")?;
    type_keys(&mut scene.cx, window, "b o u n c e s enter");
    scene.wait_for("add-component-question")?;
    scene.draw("add-component-asks-rays", to)
}

/// Choices with values of their own, values that can be missing, and a camera with its lens and fog.
fn choices(to: &Path) -> Made {
    const GARDEN: &str = "#Inn
village::Garden { pond: Some(village::Pond { fish: 3, is_deep: false }), gate: village::Gate::Wooden { width: 1.5 } }
village::Weather::Rain(0.5)
";
    // The middle of the view has the mark of this thing.
    let lens = sample::deep_scene(1)?.replace(
        "#Sun",
        "#Lens bevy_camera::components::Camera3d bevy_camera::camera::Camera { is_active: false } \
         bevy_pbr::fog::DistanceFog",
    );
    for (engine, file, text) in [
        ("wrensmith_stand_in", "garden.bsn", GARDEN),
        ("wrensmith_engine", "lens.bsn", lens.as_str()),
    ] {
        let (desk, folder) = game(engine, &[(file, text)])?;
        std::fs::create_dir_all(folder.join("assets/models"))?;
        sample::write_cube(&folder.join("assets"), [0.3, 0.6, 0.2])?;
        loads_its_scenes(&folder)?;
        let mut scene = open(desk, &folder)?;
        show(&mut scene, file)?;
        wait_for_the_picture(&mut scene)?;
        scene.settle()?;
        scene.click("view")?;
        scene.wait_for("parts")?;
        scene.draw(&format!("inspector-{}", file.trim_end_matches(".bsn")), to)?;
        if file == "lens.bsn" {
            open_menu(&mut scene, to)?;
        }
    }
    Ok(())
}

/// A thing that names a file that is there and one that is not, and the list of files.
fn files(to: &Path) -> Made {
    const SIGN: &str = "#Inn
village::Sign { picture: Some(\"gone.png\"), sound: \"step.ogg\" }
";
    let (desk, folder) = game("wrensmith_stand_in", &[("sign.bsn", SIGN)])?;
    let assets = folder.join("assets");
    std::fs::create_dir_all(assets.join("walls"))?;
    for (name, size) in [
        ("step.ogg", 42_000),
        ("logo.png", 9_000),
        ("walls/old_wood.png", 2_400_000),
        ("walls/rock.webp", 610_000),
    ] {
        std::fs::write(assets.join(name), vec![0; size])?;
    }
    let mut scene = open(desk, &folder)?;
    show(&mut scene, "sign.bsn")?;
    wait_for_the_picture(&mut scene)?;
    scene.settle()?;
    scene.click("view")?;
    scene.wait_for("parts")?;
    scene.settle()?;
    scene.draw("inspector-files", to)?;
    let window = scene.window().ok_or("no window")?;
    for is_small in [false, true] {
        if is_small {
            scene.make_smallest_at_200()?;
        }
        scene.cx.update_window(window, |_, window, cx| {
            let field = window.find_by_label("Picture. This file is not there.");
            let place = field.bounds().center();
            window.pointer_down(place, MouseButton::Left, cx);
            window.pointer_up(place, MouseButton::Left, cx);
        })?;
        scene.settle()?;
        if is_small {
            scene.draw_now("inspector-files-open-light-smallest-200", to)?;
        } else {
            scene.draw_usual("inspector-files-open", to)?;
            type_keys(&mut scene.cx, window, "r o c k enter");
            scene.wait_for("add-component-question")?;
            scene.draw("inspector-files-question", to)?;
            type_keys(&mut scene.cx, window, "escape");
        }
    }
    Ok(())
}

/// A rotation as the four numbers of Bevy, and what it says about four times 0.
fn turns(to: &Path) -> Made {
    const INN: &str = "#Inn
village::House { rooms: 3 }
bevy_transform::components::transform::Transform { translation: glam::Vec3 { x: 2.0 } }
";
    let (desk, folder) = game("wrensmith_stand_in", &[("inn.bsn", INN)])?;
    let mut scene = open(desk, &folder)?;
    show(&mut scene, "inn.bsn")?;
    wait_for_the_picture(&mut scene)?;
    scene.settle()?;
    scene.click("view")?;
    scene.wait_for("parts")?;
    scene.settle()?;
    scene.draw("inspector-degrees", to)?;
    let window = scene.window().ok_or("no window")?;
    let menu = |scene: &mut Scene| -> Made {
        scene.cx.update_window(window, |_, window, cx| {
            let all = window.elements();
            let mut titles = all.iter().filter(|it| it.label() == Some("Transform"));
            let title = titles.next().map(ElementSnapshot::bounds);
            if let Some(title) = title {
                let place = point(title.left() + window.rem_size(), title.center().y);
                window.pointer_down(place, MouseButton::Right, cx);
                window.pointer_up(place, MouseButton::Right, cx);
            }
        })?;
        scene.settle()
    };
    menu(&mut scene)?;
    scene.draw_usual("inspector-menu-of-transform", to)?;
    type_keys(&mut scene.cx, window, "down enter");
    scene.settle()?;
    scene.draw("inspector-four-numbers", to)?;
    menu(&mut scene)?;
    scene.draw_usual("inspector-menu-with-its-mark", to)?;
    type_keys(&mut scene.cx, window, "escape");
    type_in(&mut scene, "Rooms", "300")?;
    type_keys(&mut scene.cx, window, "enter");
    scene.settle()?;
    scene.draw_usual("inspector-past-its-limit", to)?;
    type_in(&mut scene, "Rotation W", "0")?;
    scene.draw_usual("inspector-no-rotation", to)?;
    scene.make_smallest_at_200()?;
    scene.cx.update_window(window, |_, window, cx| {
        let down = ScrollDelta::Lines(point(0., -5.));
        window.scroll("parts", down, cx);
    })?;
    scene.settle()?;
    scene.draw_now("inspector-four-numbers-light-smallest-200", to)
}

/// A thing that follows another one: the list of things, and the wait for a click in the view.
fn things(to: &Path) -> Made {
    const SCENE: &str = "#Inn
village::Follows { leader: #Oak }
--
#Oak village::Tree
--
bevy_ecs::name::Name(\"Kestrel 41\") village::Bird
--
#Creatures bevy_transform::components::transform::Transform Children [
    #Forager village::Fox
    --
    bevy_ecs::name::Name(\"Slow creature 3\") village::Fox
]
--
#Lamp bevy_light::point_light::PointLight
--
#Camera bevy_camera::components::Camera3d
";
    let (desk, folder) = game("wrensmith_stand_in", &[("follows.bsn", SCENE)])?;
    let mut scene = open(desk, &folder)?;
    show(&mut scene, "follows.bsn")?;
    wait_for_the_picture(&mut scene)?;
    scene.settle()?;
    scene.click("view")?;
    scene.wait_for("parts")?;
    scene.settle()?;
    scene.draw("inspector-things", to)?;
    let window = scene.window().ok_or("no window")?;
    let press = |scene: &mut Scene, label: &str| -> Made {
        scene.cx.update_window(window, |_, window, cx| {
            let place = window.find_by_label(label).bounds().center();
            window.pointer_down(place, MouseButton::Left, cx);
            window.pointer_up(place, MouseButton::Left, cx);
        })?;
        scene.settle()
    };
    press(&mut scene, "Rival")?;
    scene.draw_usual("inspector-things-open", to)?;
    type_keys(&mut scene.cx, window, "escape");
    press(&mut scene, "Leader, point at it in the 3D view")?;
    scene.draw("inspector-things-pointing", to)?;
    scene.make_smallest_at_200()?;
    scene.draw_now("inspector-things-pointing-light-smallest-200", to)
}

/// The menus on the titles of two components. One of them has to stay.
fn titles(to: &Path) -> Made {
    const INN: &str = "#Inn
village::House { rooms: 3 }
bevy_mesh::components::Mesh3d(\"models/shapes.gltf#Mesh0/Primitive0\")
bevy_transform::components::transform::Transform { translation: glam::Vec3 { x: 2.0 } }
";
    let (desk, folder) = game("wrensmith_stand_in", &[("inn.bsn", INN)])?;
    let mut scene = open(desk, &folder)?;
    show(&mut scene, "inn.bsn")?;
    wait_for_the_picture(&mut scene)?;
    scene.settle()?;
    scene.click("view")?;
    scene.wait_for("parts")?;
    scene.settle()?;
    let window = scene.window().ok_or("no window")?;
    for (title, name) in [
        ("House", "inspector-remove"),
        ("Transform", "inspector-remove-stays"),
        ("Transform", "inspector-remove-stays-light-smallest-200"),
    ] {
        let is_small = name.ends_with("200");
        if is_small {
            scene.make_smallest_at_200()?;
        }
        scene.cx.update_window(window, |_, window, cx| {
            let all = window.elements();
            let mut titles = all.iter();
            let title =
                titles.find(|it| it.label() == Some(title) && it.role() == Some(Role::Button));
            if let Some(place) = title.map(ElementSnapshot::bounds) {
                let at = point(
                    place.left() + rems(2.).to_pixels(window.rem_size()),
                    place.center().y,
                );
                window.pointer_down(at, MouseButton::Right, cx);
                window.pointer_up(at, MouseButton::Right, cx);
            }
        })?;
        scene.settle()?;
        if is_small {
            scene.draw_now(name, to)?;
        } else {
            scene.draw_usual(name, to)?;
            type_keys(&mut scene.cx, window, "escape");
        }
    }
    Ok(())
}

/// What the code says about a component and a value, first in a real scene and then for a component of a game.
pub(crate) fn tips(to: &Path) -> Made {
    // The middle of the view has the mark of this thing.
    let eye = sample::deep_scene(1)?.replace(
        "#Sun",
        "#Eye bevy_camera::components::Camera3d bevy_camera::camera::Camera { is_active: false }",
    );
    for (by, text, tips) in [
        (
            "wrensmith_engine",
            eye.as_str(),
            &[
                (None, "Transform", "tip-transform"),
                (Some("value-order"), "Camera", "tip-field-of-camera"),
            ][..],
        ),
        (
            "wrensmith_stand_in",
            INN,
            &[
                (None, "House", "tip-of-game"),
                (Some("value-rooms"), "House", "tip-field-of-game"),
            ],
        ),
    ] {
        let (desk, folder) = game(by, &[("tips.bsn", text)])?;
        let assets = folder.join("assets");
        std::fs::create_dir_all(assets.join("models"))?;
        sample::write_cube(&assets, [0.3, 0.6, 0.2])?;
        colours::bring(&ProjectRoot::open(&folder)?, Path::new("assets"), [0xcb; 3])?;
        let mut scene = open(desk, &folder)?;
        show(&mut scene, "tips.bsn")?;
        wait_for_the_picture(&mut scene)?;
        scene.has_view = by == "wrensmith_engine";
        scene.settle()?;
        scene.click("view")?;
        scene.wait_for("parts")?;
        scene.settle()?;
        for (row, title, name) in tips {
            scene.draw_each_tip(name, to, &|window| {
                let found = if let Some(row) = row {
                    window.find_all(*row).first().map(ElementSnapshot::bounds)
                } else {
                    let all = window.elements();
                    let mut titles = all.iter();
                    let title = titles
                        .find(|it| it.label() == Some(title) && it.role() == Some(Role::Button));
                    title.map(ElementSnapshot::bounds)
                };
                let place = found?;
                let inside = rems(2.).to_pixels(window.rem_size());
                Some(point(place.left() + inside, place.center().y))
            })?;
        }
    }
    Ok(())
}

/// Opens the menu of the lens as a person without a mouse does, also where its field is out of sight at first.
fn open_menu(scene: &mut Scene, to: &Path) -> Made {
    let window = scene.window().ok_or("no window")?;
    for is_small in [false, true] {
        if is_small {
            scene.make_smallest_at_200()?;
        }
        scene.cx.update_window(window, |_, window, cx| {
            let place = window.find_by_label("Name of the thing").bounds().center();
            window.pointer_down(place, MouseButton::Left, cx);
            window.pointer_up(place, MouseButton::Left, cx);
        })?;
        // The lens stands above the other parts that are a choice.
        let is_there = |window: &Window| {
            let all = window.elements();
            let mut kinds = all.iter().filter(|it| it.label() == Some("Kind"));
            kinds.any(|it| it.focused() == Some(true))
        };
        for _ in 0..40 {
            if scene
                .cx
                .update_window(window, |_, window, _| is_there(window))?
            {
                break;
            }
            type_keys(&mut scene.cx, window, "tab");
        }
        type_keys(&mut scene.cx, window, "enter");
        if is_small {
            scene.draw_now("inspector-choice-light-smallest-200", to)?;
        } else {
            scene.draw_usual("inspector-choice", to)?;
            type_keys(&mut scene.cx, window, "escape");
        }
    }
    Ok(())
}

/// Several things, then no engine, and a language from right to left.
fn others(to: &Path) -> Made {
    for language in ["en", "ar-XB", "en-XA"] {
        let (desk, folder) = game("wrensmith_stand_in", &[("several.bsn", INN)])?;
        desk.speak(language)?;
        // The first engine ends with the key x, and no other one starts.
        desk::write(&desk.path("programs/ends"), "later")?;
        let dies = desk.path("programs/dies");
        let mut scene = open(desk, &folder)?;
        show(&mut scene, "several.bsn")?;
        wait_for_the_picture(&mut scene)?;
        scene.click("view")?;
        scene.wait_for("several")?;
        scene.draw(&format!("inspector-{language}-several"), to)?;
        desk::write(&dies, "")?;
        let window = scene.window().ok_or("no window")?;
        scene
            .cx
            .update_window(window, |_, window, cx| window.press("x", cx))?;
        scene.wait_for("no-engine")?;
        scene.draw(&format!("inspector-{language}-no-engine"), to)?;
    }
    Ok(())
}

/// Puts another text in a field, as a person does it.
fn type_in(scene: &mut Scene, field: &'static str, text: &str) -> Made {
    let window = scene.window().ok_or("no window")?;
    scene.settle()?;
    scene.cx.update_window(window, |_, window, cx| {
        let place = window.find_by_label(field).bounds().center();
        window.pointer_down(place, MouseButton::Left, cx);
        window.pointer_up(place, MouseButton::Left, cx);
        window.press(ALL, cx);
        window.input(text, cx);
        window.press("enter", cx);
    })?;
    scene.settle()
}
