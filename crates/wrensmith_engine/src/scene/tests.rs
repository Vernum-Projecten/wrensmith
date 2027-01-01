// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Scenes and their files, without a graphics card.

use std::error::Error;
use std::fs;
use std::thread;
use std::time::{Duration, Instant};

use bevy::MinimalPlugins;
use bevy::app::App;
use bevy::asset::AssetApp as _;
use bevy::asset::io::{AssetReader as _, AssetReaderError, Reader as _};
use bevy::camera::{Camera, Camera2d, Camera3d, Projection};
use bevy::ecs::name::Name;
use bevy::ecs::query::With;
use bevy::ecs::query::Without;
use bevy::ecs::reflect::ReflectResource;
use bevy::ecs::resource::Resource;
use bevy::image::Image;
use bevy::math::Vec3;
use bevy::reflect::std_traits::ReflectDefault;
use bevy::reflect::{Reflect, TypePath as _};
use bevy::tasks::block_on;
use bevy::transform::TransformPlugin;
use bevy::transform::components::Transform;
use wrensmith_link::Trouble;
use wrensmith_link::message::{Event, PathInProject, Reason, ReasonCode, Refusal, Text};
use wrensmith_project::ProjectRoot;

use super::files::Files;
use super::open::opened;
use super::read::parse;
use super::{Problems, ScenePlugin, Scenes, add, close, close_all, find, read, show_open};
use crate::pace::Redraw;
use crate::view::{ViewCamera, ViewPlugin};

type Outcome = Result<(), Box<dyn Error>>;

/// Much longer than reading a small file takes.
const LONG: Duration = Duration::from_secs(60);

const NOTHING: [&str; 0] = [];
const TRANSFORM: &str = "bevy_transform::components::transform::Transform";

fn app() -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        ScenePlugin::sources(Files::default()),
        ScenePlugin::assets(),
        TransformPlugin,
        bevy::scene::ScenePlugin,
        ViewPlugin,
        ScenePlugin,
    ))
    .init_asset::<Image>()
    .init_resource::<Redraw>();
    app.update();
    app
}

/// The first bytes of a picture with these sides, and nothing of the picture.
pub(super) fn png_header(width: u32, height: u32, bits: u8) -> Vec<u8> {
    let mut bytes = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    bytes.extend(width.to_be_bytes());
    bytes.extend(height.to_be_bytes());
    // Colours with transparency, and then the usual ways to pack.
    bytes.extend([bits, 6, 0, 0, 0]);
    let sum = !bytes[12..].iter().fold(!0_u32, |sum, byte| {
        (0..8).fold(sum ^ u32::from(*byte), |sum, _| {
            (sum >> 1) ^ (0xedb8_8320 & (sum & 1).wrapping_neg())
        })
    });
    bytes.extend(sum.to_be_bytes());
    bytes
}

fn path(text: &str) -> PathInProject {
    PathInProject::try_from(text.to_owned()).expect("a path in a project")
}

fn show(app: &mut App, file: &PathInProject, text: &str) {
    add(app.world_mut(), opened(file, text));
}

fn names(app: &mut App) -> Vec<String> {
    let mut names = app.world_mut().query::<&Name>();
    let mut names: Vec<String> = names.iter(app.world()).map(ToString::to_string).collect();
    names.sort();
    names
}

fn problems(app: &App) -> Vec<String> {
    let problems = app.world().resource::<Problems>();
    problems
        .waiting()
        .map(|event| match event {
            Event::Problem { text, .. } => text.as_str().to_owned(),
            _ => String::new(),
        })
        .collect()
}

/// Returns the reason and the line of a scene that cannot be read.
fn mistake(text: &str) -> (String, Option<u32>) {
    match parse(text) {
        Err(Refusal::SceneNotReadable { problem, line, .. }) => (problem.as_str().to_owned(), line),
        Err(other) => panic!("{other:?}"),
        Ok(_) => panic!("it can be read"),
    }
}

#[test]
fn a_mistake_in_a_scene_has_its_line() {
    let (problem, line) = mistake("#A\n// Text\nbevy::Thing {\n    a: 1,\n    b ]\n}");
    assert!(problem.contains(']'), "{problem}");
    assert_eq!(line, Some(5));
    let (problem, line) = mistake("#A\nbevy::Thing {\n    a: 1,\n\n\n");
    assert!(problem.contains("too early"), "{problem}");
    assert_eq!(line, Some(3));
    let (_, line) = mistake("#A\n\nbevy::Thing { a: $ }");
    assert_eq!(line, Some(3));
}

#[test]
fn a_scene_that_goes_too_deep_is_refused() {
    let nested = |depth: usize| {
        let (open, close) = ("[".repeat(depth), "]".repeat(depth));
        format!("a::B {{\n v: {open}{close} }}")
            .replace('[', "(")
            .replace(']', ")")
    };
    let (problem, line) = mistake(&nested(100_000));
    assert!(problem.contains("256 brackets"), "{problem}");
    assert_eq!(line, Some(2));
    assert!(parse(&nested(200)).is_ok());
    // A type inside a type is a bracket too.
    let types = |depth: usize| format!("#A\n{}b{}", "a<".repeat(depth), ">".repeat(depth));
    let (problem, line) = mistake(&types(100_000));
    assert!(problem.contains("256 brackets"), "{problem}");
    assert_eq!(line, Some(2));
    assert!(parse(&types(200)).is_ok());
    // These brackets are only text.
    assert!(parse(&format!("#A // {}", "[".repeat(1000))).is_ok());
    assert!(parse(&format!("a::B {{ v: \"{}\" }}", "[".repeat(1000))).is_ok());
}

#[test]
fn an_open_scene_tells_its_problems_again() {
    let mut app = app();
    let file = path("assets/a.bsn");
    show(&mut app, &file, "#A village::House");
    let told = problems(&app);
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(show_open(app.world_mut(), &file));
    assert_eq!(problems(&app), told, "the app did not hear it yet");
    app.world_mut().resource_mut::<Problems>().forget_waiting();
    assert!(show_open(app.world_mut(), &file));
    assert_eq!(problems(&app), told);
}

#[test]
fn a_scene_with_far_too_many_things_is_refused() {
    for many in ["a--", "a ", "#a--"] {
        let (problem, line) = mistake(&format!("#A\n{}", many.repeat(1_100_000)));
        assert!(problem.contains("1000000 things"), "{problem}");
        assert_eq!(line, Some(2));
    }
    // A component counts as one, whatever is in it.
    let values = "x::Y { a: b::C(d, e), f: (g, h) } --\n".repeat(300);
    assert!(parse(&values).is_ok());
}

/// The deepest scene is also made and closed, on a stack as small as the one that Windows gives
/// the first thread of a program.
#[test]
fn the_deepest_scene_fits_on_a_small_stack() -> Outcome {
    let mut text = format!("#Deepest {TRANSFORM}");
    for _ in 0..253 {
        text = format!("#Around {TRANSFORM} bevy_ecs::hierarchy::Children [ {text} ]");
    }
    let work = move || {
        let mut app = app();
        let file = path("assets/deep.bsn");
        show(&mut app, &file, &text);
        app.update();
        assert_eq!(names(&mut app).len(), 254);
        close_all(app.world_mut());
        assert_eq!(names(&mut app), NOTHING);
    };
    let small = thread::Builder::new().stack_size(1024 * 1024);
    small
        .spawn(work)?
        .join()
        .expect("a stack that is large enough");
    Ok(())
}

#[test]
fn a_scene_is_shown_hidden_and_closed() {
    let mut app = app();
    let (first, second) = (path("assets/a.bsn"), path("assets/b.bsn"));
    show(&mut app, &first, &format!("#First {TRANSFORM}"));
    show(&mut app, &second, &format!("#Second {TRANSFORM}"));
    assert_eq!(names(&mut app), ["Second"]);
    assert!(show_open(app.world_mut(), &first));
    assert_eq!(names(&mut app), ["First"]);
    assert!(close(app.world_mut(), &first).is_some());
    assert_eq!(names(&mut app), NOTHING, "the view is empty");
    assert!(
        close(app.world_mut(), &first).is_none(),
        "it is closed already"
    );
    assert!(!show_open(app.world_mut(), &first));
    assert!(show_open(app.world_mut(), &second), "this one stayed open");
    close_all(app.world_mut());
    assert_eq!(names(&mut app), NOTHING);
    assert!(app.world().resource::<Scenes>().is_empty());
}

#[test]
fn what_the_engine_does_not_know_is_told_and_stays_in_the_document() -> Outcome {
    let mut app = app();
    let text = format!(
        "#Goblin
            {TRANSFORM}
            village::Goblin {{ hunger: 3 }}
            village::Mood::Angry
            @village::House {{ rooms: 2 }}
            --
            :\"tree.bsn\""
    );
    let file = path("assets/village.bsn");
    show(&mut app, &file, &text);
    assert_eq!(
        names(&mut app),
        ["Goblin"],
        "the rest of the thing is there"
    );
    let told = problems(&app);
    let has = |part: &str| told.iter().any(|text| text.contains(part));
    assert!(has("village::Goblin, village::Mood::Angry"), "{told:?}");
    assert!(has("village::House"), "{told:?}");
    assert_eq!(told.len(), 2, "nothing is said twice: {told:?}");
    // Another scene and back, and the document is still whole.
    show(&mut app, &path("assets/b.bsn"), "#Other");
    assert!(show_open(app.world_mut(), &file));
    let scenes = app.world().resource::<Scenes>();
    let open = scenes.get(&file).ok_or("it is open")?;
    assert_eq!(open.scene.document().write(), text);
    Ok(())
}

#[test]
fn the_user_hears_that_there_are_more_problems() {
    let mut all = Problems::default();
    let mut add = |number: u32| {
        all.add(
            None,
            Trouble::new(ReasonCode::FileMissing, number.to_string()),
        );
    };
    (0..100).for_each(&mut add);
    // This one is known already.
    add(7);
    assert_eq!(all.waiting().count(), 100);
    (100..150).for_each(|number| {
        all.add(
            None,
            Trouble::new(ReasonCode::FileMissing, number.to_string()),
        );
    });
    assert_eq!(all.waiting().count(), 101);
    let last = all.waiting().last();
    let Some(Event::Problem { reason, .. }) = last else {
        panic!("{last:?}");
    };
    let more = Reason::new(ReasonCode::MoreProblems).with("100");
    assert_eq!(reason.as_ref(), Some(&more));
}

#[test]
fn a_problem_names_the_scene_that_has_it() {
    let mut app = app();
    let scene = path("assets/a.bsn");
    add(app.world_mut(), opened(&scene, "#A village::Goblin"));
    let first = app.world().resource::<Problems>().waiting().next();
    assert!(matches!(
        first,
        Some(Event::Problem { scene: Some(told), .. }) if *told == scene
    ));
    app.world_mut().resource_mut::<Problems>().forget_waiting();
    let other = path("assets/b.bsn");
    let trouble = Trouble::new(ReasonCode::WorkNotKept, "the disk is full");
    super::tell_problem(app.world_mut(), &other, trouble);
    let next = app.world().resource::<Problems>().waiting().next();
    assert!(matches!(
        next,
        Some(Event::Problem { scene: Some(told), file: Some(file), .. })
            if *told == other && *file == other
    ));
}

#[test]
fn the_view_stands_where_the_camera_of_the_scene_stands() {
    let mut app = app();
    let text = format!(
        "bevy_camera::components::Camera2d
            --
            {TRANSFORM} {{ translation: glam::Vec3 {{ x: 1.0, y: 0.0, z: 0.0 }} }}
            bevy_ecs::hierarchy::Children [
                bevy_camera::components::Camera3d
                {TRANSFORM} {{ translation: glam::Vec3 {{ x: 0.0, y: 2.0, z: 0.0 }} }}
            ]"
    );
    show(&mut app, &path("assets/a.bsn"), &text);
    app.update();
    let world = app.world_mut();
    let mut view =
        world.query_filtered::<(&Transform, &Projection), (With<ViewCamera>, With<Camera3d>)>();
    let (place, lens) = view.single(world).expect("one camera with depth");
    assert_eq!(place.translation, Vec3::new(1.0, 2.0, 0.0));
    assert!(matches!(lens, Projection::Perspective(_)));
    let mut others = world.query_filtered::<&Camera, Without<ViewCamera>>();
    assert_eq!(others.iter(world).count(), 2);
    assert!(others.iter(world).all(|camera| !camera.is_active));
    show(
        &mut app,
        &path("assets/b.bsn"),
        "bevy_camera::components::Camera2d",
    );
    let world = app.world_mut();
    let mut view = world.query_filtered::<&Projection, (With<ViewCamera>, With<Camera2d>)>();
    assert!(matches!(
        view.single(world),
        Ok(Projection::Orthographic(_))
    ));
}

#[test]
fn reading_a_scene_says_what_is_wrong() -> Outcome {
    let folder = tempfile::tempdir()?;
    let project = ProjectRoot::open(folder.path())?;
    fs::create_dir_all(folder.path().join("assets/folder.bsn"))?;
    fs::write(folder.path().join("assets/notes.txt"), "text")?;
    fs::write(folder.path().join("assets/binary.bsn"), b"#A\n#\xff")?;
    fs::write(folder.path().join("assets/mark.bsn"), "\u{feff}#A")?;
    let read = |name: &str| read(&find(&path(name), &project)?).map(|_| ());
    assert_eq!(read("assets/none.bsn"), Err(Refusal::SceneNotFound));
    assert_eq!(read("none/none.bsn"), Err(Refusal::SceneNotFound));
    let reason = |name| match read(name) {
        Err(Refusal::SceneNotReadable { problem, line, .. }) => (problem.as_str().to_owned(), line),
        other => panic!("{name}: {other:?}"),
    };
    assert!(reason("assets/folder.bsn").0.contains("not a file"));
    assert!(reason("assets/notes.txt").0.contains(".bsn"));
    assert_eq!(reason("assets/binary.bsn").1, Some(2));
    assert_eq!(read("assets/mark.bsn"), Ok(()));
    #[cfg(unix)]
    {
        let outside = tempfile::tempdir()?;
        fs::write(outside.path().join("a.bsn"), "#Secret")?;
        std::os::unix::fs::symlink(outside.path(), folder.path().join("assets/link"))?;
        assert!(reason("assets/link/a.bsn").0.contains("outside"));
    }
    Ok(())
}

#[test]
fn bevy_reads_only_the_files_of_the_open_project() -> Outcome {
    let folder = tempfile::tempdir()?;
    fs::create_dir_all(folder.path().join("assets/sub"))?;
    fs::write(folder.path().join("secret"), "s")?;
    fs::write(folder.path().join("assets/sub/a.png"), "a")?;
    fs::write(folder.path().join("assets/sub/a.png.meta"), "m")?;
    let files = Files::default();
    let read = |name: &str| -> Result<Vec<u8>, AssetReaderError> {
        block_on(async {
            let mut bytes = Vec::new();
            let mut reader = files.read(name.as_ref()).await?;
            reader.read_to_end(&mut bytes).await?;
            Ok(bytes)
        })
    };
    assert!(matches!(
        read("sub/a.png"),
        Err(AssetReaderError::NotFound(_))
    ));
    files.open(ProjectRoot::open(folder.path())?);
    assert_eq!(read("sub/a.png")?, b"a");
    assert!(matches!(
        read("sub/b.png"),
        Err(AssetReaderError::NotFound(_))
    ));
    assert!(
        matches!(read("sub"), Err(AssetReaderError::NotFound(_))),
        "a folder"
    );
    assert!(matches!(read("../secret"), Err(AssetReaderError::Io(_))));
    assert_eq!(block_on(files.read_meta_bytes("sub/a.png".as_ref()))?, b"m");
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(folder.path(), folder.path().join("assets/inside"))?;
        std::os::unix::fs::symlink("/etc", folder.path().join("assets/outside"))?;
        assert_eq!(read("inside/secret")?, b"s");
        assert!(matches!(
            read("outside/hosts"),
            Err(AssetReaderError::Io(_))
        ));
    }
    files.close();
    assert!(read("sub/a.png").is_err());
    Ok(())
}

/// The app explains a problem in the language of the user, so it needs more than the text.
#[test]
fn a_problem_has_a_code_and_the_names_that_belong_to_it() {
    let reason = |text: &str| match parse(text) {
        Err(Refusal::SceneNotReadable { reason, .. }) => reason,
        _ => None,
    };
    let depth = Reason::new(ReasonCode::SceneTooDeep).with("256");
    assert_eq!(reason(&format!("a::B{}", "<a".repeat(300))), Some(depth));
    let values = Reason::new(ReasonCode::TooManyValues).with("1000000");
    assert_eq!(
        reason(&format!("A({})", "1,".repeat(1_000_001))),
        Some(values)
    );
    let sign = Reason::new(ReasonCode::WrongSign).with("]");
    assert_eq!(reason("#A ]"), Some(sign));
    let mut app = app();
    let parts: Vec<String> = (10..22)
        .map(|part| format!("village::Part{part}"))
        .collect();
    let scene = format!("#A {}", parts.join(" "));
    show(&mut app, &path("assets/a.bsn"), &scene);
    let problems = app.world().resource::<Problems>();
    let told: Vec<_> = problems.waiting().collect();
    let [
        Event::Problem {
            reason: Some(reason),
            ..
        },
    ] = told.as_slice()
    else {
        panic!("{told:?}");
    };
    assert_eq!(reason.code, ReasonCode::UnknownComponents);
    let names: Vec<&str> = reason.values.iter().map(Text::as_str).collect();
    assert_eq!(names, parts.get(..10).expect("ten"));
    assert_eq!(reason.more, 2);
}

/// Bevy 0.20 keeps a resource as a component, so a scene could give the engine new ones.
#[test]
fn a_scene_brings_no_resource_into_the_engine() {
    #[derive(Default, Reflect, Resource)]
    #[reflect(Default, Resource)]
    struct Weather {
        rain: f32,
    }
    let mut app = app();
    app.register_type::<Weather>();
    let name = Weather::type_path();
    let text = format!("#A {TRANSFORM} {name} {{ rain: 1.0 }} bevy_ecs::resource::IsResource(5)");
    show(&mut app, &path("assets/a.bsn"), &text);
    app.update();
    assert!(!app.world().contains_resource::<Weather>());
    assert_eq!(names(&mut app), ["A"]);
    let told = problems(&app);
    assert!(told.iter().any(|text| text.contains(name)), "{told:?}");
    // The engine can still have its own, and it stays when the scene is closed.
    app.insert_resource(Weather { rain: 2.0 });
    close_all(app.world_mut());
    app.update();
    let rain = app.world().get_resource::<Weather>().map(|own| own.rain);
    assert_eq!(rain, Some(2.0));
}

/// Bevy tells it late, and then another scene can be in the view.
#[test]
fn a_missing_file_is_told_for_the_scene_that_wants_it() -> Outcome {
    let folder = tempfile::tempdir()?;
    fs::create_dir_all(folder.path().join("assets"))?;
    let root = ProjectRoot::open(folder.path())?;
    let wants = |file: &str| format!("bevy_sprite::sprite::Sprite {{ image: \"{file}\" }}");
    let round = |app: &mut App| {
        app.update();
        thread::sleep(Duration::from_millis(10));
    };
    let told = |app: &App| -> Vec<(Option<PathInProject>, Option<PathInProject>)> {
        let waiting = app.world().resource::<Problems>().waiting();
        let about = waiting.map(|event| match event {
            Event::Problem { file, scene, .. } => (scene.clone(), file.clone()),
            other => panic!("{other:?}"),
        });
        about.collect()
    };
    for rounds in 0..3 {
        let mut app = app();
        app.world().resource::<Files>().open(root.clone());
        let (first, second) = (path("assets/a.bsn"), path("assets/b.bsn"));
        add(app.world_mut(), opened(&first, &wants("no.png")));
        for _ in 0..rounds {
            round(&mut app);
        }
        add(app.world_mut(), opened(&second, "#B"));
        app.world_mut().resource_mut::<Problems>().forget_waiting();
        (0..20).for_each(|_| round(&mut app));
        assert_eq!(told(&app), [], "after {rounds} rounds");
        assert!(show_open(app.world_mut(), &first));
        (0..20).for_each(|_| round(&mut app));
        let expected = [(Some(first), Some(path("assets/no.png")))];
        assert_eq!(told(&app), expected, "after {rounds} rounds");
    }
    Ok(())
}

#[test]
fn a_file_without_a_place_in_the_project_is_named() -> Outcome {
    let folder = tempfile::tempdir()?;
    fs::create_dir_all(folder.path().join("assets"))?;
    let mut app = app();
    let root = ProjectRoot::open(folder.path())?;
    app.world().resource::<Files>().open(root);
    let text = "bevy_sprite::sprite::Sprite { image: \"../../out.png\" }";
    add(app.world_mut(), opened(&path("assets/a.bsn"), text));
    // Another thread looks for the file, and a busy computer lets it wait.
    let begun = Instant::now();
    let problem = loop {
        app.update();
        let problem = app.world().resource::<Problems>().waiting().next();
        if problem.is_some() || begun.elapsed() > LONG {
            break problem.cloned();
        }
        thread::sleep(Duration::from_millis(10));
    };
    let Some(Event::Problem {
        reason: Some(reason),
        ..
    }) = problem
    else {
        panic!("{problem:?}");
    };
    assert_eq!(reason, Reason::new(reason.code).with("../../out.png"));
    Ok(())
}
