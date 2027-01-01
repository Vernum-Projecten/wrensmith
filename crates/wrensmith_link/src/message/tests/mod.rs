// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

mod recorded;
mod recorded_scenes;
mod recorded_values;
mod recorded_viewing;

use std::error::Error;
use std::path::Path;

use proptest::prelude::{any, prop, prop_assert, prop_assert_eq, proptest};
use serde::Serialize;
use serde::de::DeserializeOwned;
use wrensmith_project::ProjectRoot;
use wrensmith_project::trust::FolderMark;

use super::{
    AnyQuestion, Event, ForgetScene, Input, Key, MOST_PIXELS, NamedKey, PathInProject,
    PathInProjectError, PixelSize, Point, ProjectFolder, Question as _, Reason, ReasonCode,
    Refusal, SceneFile, SceneState, Text, UnixMillis, ViewSize,
};
use crate::handshake::{Greeting, Welcome};
use crate::wire::{read_body, write_body};

type Outcome = Result<(), Box<dyn Error>>;

fn bytes(value: &impl Serialize) -> Vec<u8> {
    let mut bytes = Vec::new();
    write_body(&mut bytes, value).expect("it can be written");
    bytes
}

/// Reads what somebody else wrote into one of our types.
fn read_as<T: DeserializeOwned>(value: &impl Serialize) -> Option<T> {
    read_body(&bytes(value))
}

#[test]
fn a_path_goes_over_with_slashes_and_comes_back_to_the_same_file() -> Outcome {
    let folder = tempfile::tempdir()?;
    let project = ProjectRoot::open(folder.path())?;
    let scene = project.resolve(Path::new("assets").join("my scenes").join("é.bsn"))?;
    let path = PathInProject::new(&scene)?;
    assert_eq!(path.as_str(), "assets/my scenes/é.bsn");
    let arrived: PathInProject = read_as(&path).ok_or("a path")?;
    assert_eq!(arrived.resolve(&project)?, scene);
    Ok(())
}

#[test]
fn a_path_that_is_no_place_inside_is_refused() -> Outcome {
    let folder = tempfile::tempdir()?;
    let root = ProjectRoot::open(folder.path())?.resolve("")?;
    let refused = PathInProject::new(&root);
    assert_eq!(refused, Err(PathInProjectError::NoPlaceInside));
    let long = "a/".repeat(3000) + "a";
    for text in [
        "",
        "/",
        "/etc/passwd",
        "../x",
        "a/../../x",
        "a//b",
        "a/",
        "./a",
        ".",
        r"a\..\..\x",
        r"C:\x",
        r"\\other\share",
        "a\0b",
        "a\nb",
        &long,
    ] {
        assert_eq!(read_as::<PathInProject>(&text), None, "{text:?}");
    }
    Ok(())
}

#[cfg(unix)]
#[test]
fn a_link_out_of_the_project_is_found_by_the_one_who_reads() -> Outcome {
    use std::fs;

    let folder = tempfile::tempdir()?;
    let project = folder.path().join("project");
    fs::create_dir_all(&project)?;
    fs::write(folder.path().join("secret"), "")?;
    std::os::unix::fs::symlink(folder.path(), project.join("out"))?;
    let path: PathInProject = read_as(&"out/secret").ok_or("the text itself is fine")?;
    assert!(path.resolve(&ProjectRoot::open(&project)?).is_err());
    Ok(())
}

#[test]
fn the_folder_of_a_project_is_a_complete_path() -> Outcome {
    let folder = tempfile::tempdir()?;
    let project = ProjectRoot::open(folder.path())?;
    let mark = FolderMark::of(project.folder(), false).ok_or("a mark")?;
    let arrived: ProjectFolder =
        read_as(&ProjectFolder::new(project.folder(), mark.clone())?).ok_or("a folder")?;
    assert_eq!(arrived.open()?.folder(), project.folder());
    let sent = |path: &str| (std::ffi::OsString::from(path), mark.clone());
    let whole = if cfg!(windows) { r"C:\a" } else { "/a" };
    assert!(read_as::<ProjectFolder>(&sent(whole)).is_some());
    assert_eq!(read_as::<ProjectFolder>(&sent("relative")), None);
    Ok(())
}

#[test]
fn a_size_has_limits() {
    let size = |width: u32, height: u32| read_as::<PixelSize>(&Size { width, height });
    assert_eq!(size(1, MOST_PIXELS), PixelSize::new(1, MOST_PIXELS));
    assert!(size(1, MOST_PIXELS).is_some());
    for (width, height) in [(0, 1), (1, 0), (MOST_PIXELS + 1, 1), (1, u32::MAX)] {
        assert_eq!(size(width, height), None);
    }
    for scale in [0.0, -1.0, 17.0, f32::NAN, f32::INFINITY] {
        let pixels = Size {
            width: 1,
            height: 1,
        };
        assert_eq!(read_as::<ViewSize>(&Scaled { pixels, scale }), None);
    }
}

#[derive(Serialize)]
struct Size {
    width: u32,
    height: u32,
}

#[derive(Serialize)]
struct Scaled {
    pixels: Size,
    scale: f32,
}

#[derive(Serialize)]
struct Place {
    x: f32,
    y: f32,
}

#[test]
fn a_point_that_is_no_number_is_refused() {
    assert_eq!(read_as(&Place { x: -3.0, y: 0.5 }), Point::new(-3.0, 0.5));
    for wrong in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert_eq!(read_as::<Point>(&Place { x: wrong, y: 0.0 }), None);
        assert_eq!(read_as::<Point>(&Place { x: 0.0, y: wrong }), None);
    }
}

#[test]
fn a_text_has_a_limit_and_is_not_shown_in_logs() {
    let long = "é".repeat(4000);
    assert!(Text::new(long.clone()).is_err());
    assert_eq!(read_as::<Text>(&long), None);
    let short = Text::shortened(&long);
    assert_eq!(short.as_str().len(), 4096);
    assert_eq!(
        format!("{:?}", Text::shortened("password")),
        "Text(8 bytes)"
    );
}

#[test]
fn keys_have_the_names_that_gpui_gives_them() {
    assert_eq!(Key::of("a"), Some(Key::Sign('a')));
    assert_eq!(Key::of("A"), Some(Key::Sign('a')));
    assert_eq!(Key::of("f"), Some(Key::Sign('f')));
    assert_eq!(Key::of(" "), Some(Key::Named(NamedKey::Space)));
    assert_eq!(Key::of("f12"), Some(Key::Function(12)));
    for name in super::key::NAMED_KEYS {
        assert!(matches!(Key::of(name), Some(Key::Named(_))), "{name}");
    }
    for name in ["", "f0", "f36", "f999", "paste", "\n"] {
        assert_eq!(Key::of(name), None, "{name:?}");
    }
}

/// The next version of our own messages, as an app of tomorrow would send them.
mod tomorrow {
    use serde::Serialize;

    #[derive(Serialize)]
    pub(super) enum Question {
        #[serde(rename = "forget_scene")]
        ForgetScene { scene: &'static str, layer: u8 },
        #[serde(rename = "paint_scene")]
        PaintScene { scene: &'static str },
    }

    #[derive(Serialize)]
    #[serde(rename_all = "snake_case")]
    pub(super) enum Refusal {
        SceneNotFound,
        SceneTooOld { version: u8 },
    }
}

#[test]
fn an_old_engine_reads_what_it_knows_of_a_new_app() -> Outcome {
    let scene = "a.bsn";
    let known = read_as(&tomorrow::Question::ForgetScene { scene, layer: 3 });
    let path = PathInProject::try_from(scene.to_owned())?;
    assert_eq!(known, Some(ForgetScene { scene: path }.into_any()));
    let unknown = read_as::<AnyQuestion>(&tomorrow::Question::PaintScene { scene });
    assert_eq!(unknown, None);
    Ok(())
}

#[test]
fn an_old_app_knows_that_a_new_reason_is_a_reason() {
    let known = read_as(&tomorrow::Refusal::SceneNotFound);
    assert_eq!(known, Some(Refusal::SceneNotFound));
    // The reader of the app makes `Refusal::Unknown` of this.
    let unknown = read_as::<Refusal>(&tomorrow::Refusal::SceneTooOld { version: 1 });
    assert_eq!(unknown, None);
}

proptest! {
    #[test]
    fn a_path_that_arrives_never_leaves_the_project(text in r"[a.:/\\~ \x00é]{0,12}") {
        let folder = tempfile::tempdir()?;
        let project = ProjectRoot::open(folder.path())?;
        if let Some(path) = read_as::<PathInProject>(&text)
            && let Ok(resolved) = path.resolve(&project)
        {
            prop_assert!(resolved.absolute().starts_with(project.folder()));
            prop_assert!(resolved.absolute() != project.folder());
        }
    }

    #[test]
    fn a_key_comes_back_the_same(sign in any::<char>()) {
        if let Some(key) = Key::of(&sign.to_string()) {
            prop_assert_eq!(read_as(&key), Some(key));
        }
    }

    #[test]
    fn any_bytes_are_a_message_or_nothing(bytes in prop::collection::vec(any::<u8>(), 0..200)) {
        // None of these may panic or take long.
        drop(read_body::<AnyQuestion>(&bytes));
        drop(read_body::<Input>(&bytes));
        drop(read_body::<Event>(&bytes));
        drop(read_body::<Refusal>(&bytes));
        drop(read_body::<Greeting>(&bytes));
        drop(read_body::<Welcome>(&bytes));
    }

    /// Hostile messages look almost right, so this breaks real ones.
    #[test]
    fn a_broken_message_is_a_message_or_nothing(
        which in any::<prop::sample::Index>(),
        at in any::<prop::sample::Index>(),
        byte in any::<u8>(),
        cut in any::<bool>(),
    ) {
        let samples = recorded::samples();
        let sample = which.get(&samples);
        let mut bytes = sample.body.clone();
        if !bytes.is_empty() {
            let at = at.index(bytes.len());
            bytes[at] = byte;
            if cut {
                bytes.truncate(at);
            }
        }
        (sample.try_read)(&bytes);
    }
}

/// An app from before the reasons still reads the text.
#[test]
fn an_older_app_reads_a_problem_with_a_reason() -> Outcome {
    #[derive(serde::Deserialize)]
    #[serde(rename_all = "snake_case")]
    enum OldEvent {
        Problem {
            file: Option<PathInProject>,
            text: Text,
        },
    }
    let event = Event::Problem {
        file: None,
        scene: Some(PathInProject::try_from("assets/a.bsn".to_owned())?),
        text: Text::new("too large")?,
        reason: Some(Reason::new(ReasonCode::FileTooLarge).with("16")),
    };
    let OldEvent::Problem { file, text } = read_as(&event).ok_or("not readable")?;
    assert_eq!((file, text.as_str()), (None, "too large"));
    Ok(())
}

/// Before `saved_at` nobody told when a scene was saved.
#[test]
fn a_scene_from_before_its_time_was_told_still_reads() -> Outcome {
    #[derive(serde::Deserialize, serde::Serialize)]
    struct OldState {
        revision: u64,
        is_unsaved: bool,
        file: SceneFile,
    }
    let old = OldState {
        revision: 4,
        is_unsaved: true,
        file: SceneFile::Known,
    };
    let state: SceneState = read_as(&old).ok_or("not readable")?;
    assert_eq!((state.revision, state.saved_at), (4, None));
    let new = SceneState {
        saved_at: Some(UnixMillis(5)),
        ..state
    };
    let old: OldState = read_as(&new).ok_or("not readable by an older side")?;
    assert!(old.revision == 4 && old.is_unsaved && old.file == SceneFile::Known);
    Ok(())
}

#[test]
fn a_reason_from_a_newer_engine_keeps_its_values() -> Outcome {
    #[derive(serde::Serialize)]
    struct NewReason {
        code: &'static str,
        values: [&'static str; 1],
    }
    let new = NewReason {
        code: "moon_too_bright",
        values: ["11"],
    };
    let reason: Reason = read_as(&new).ok_or("not readable")?;
    assert_eq!(reason, Reason::new(ReasonCode::Unknown).with("11"));
    Ok(())
}
