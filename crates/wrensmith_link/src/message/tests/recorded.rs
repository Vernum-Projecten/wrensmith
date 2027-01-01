// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Messages as they were written once, so that no version forgets how to read them.
//!
//! `tests/recorded/README.md` says what to do when a message is new or a version is released.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use serde::Serialize;
use serde::de::DeserializeOwned;
use wrensmith_project::trust::FolderMark;

use super::super::key::NAMED_KEYS;
use super::super::{
    Button, CloseProject, CloseScene, Done, End, Event, FolderFound, Input, Key, Leaving,
    LoadScene, Loaded, Modifiers, NamedKey, OpenProject, PathInProject, PixelSize, Point,
    ProjectFolder, Question, Reason, ReasonCode, Refusal, Scroll, Text, UnsavedEdits, ViewSize,
};
use super::{Outcome, bytes};
use crate::channel::Address;
use crate::handshake::{
    Abilities, Greeting, Introduction, Invitation, Protocols, Token, Welcome, WhyNot,
};
use crate::wire::{Kind, LARGEST_MESSAGE, Reader, Writer, read_body};

pub(super) struct Sample {
    name: &'static str,
    kind: Kind,
    pub(super) body: Vec<u8>,
    pub(super) try_read: fn(&[u8]),
    /// Reads a body of any version and writes it as this version does.
    renew: fn(&[u8]) -> Option<Vec<u8>>,
}

pub(super) fn sample<T: Serialize + DeserializeOwned>(
    name: &'static str,
    kind: Kind,
    value: &T,
) -> Sample {
    Sample {
        name,
        kind,
        body: bytes(value),
        try_read: |body| drop(read_body::<T>(body)),
        renew: |body| read_body::<T>(body).map(|value| bytes(&value)),
    }
}

pub(super) fn question<Q: Question>(question: Q) -> Sample {
    sample(Q::NAME, Kind::Question, &question.into_any())
}

pub(super) fn path(text: &str) -> PathInProject {
    text.to_owned().try_into().expect("a path")
}

fn token(byte: u8) -> Token {
    read_body(&bytes(&[byte; 32])).expect("a token")
}

pub(super) fn point(x: f32, y: f32) -> Point {
    Point::new(x, y).expect("a place")
}

pub(super) fn text(text: &str) -> Text {
    Text::new(text).expect("a short text")
}

pub(super) fn samples() -> Vec<Sample> {
    let scenes = super::recorded_scenes::samples();
    let values = super::recorded_values::samples();
    let viewing = super::recorded_viewing::samples();
    [
        greetings(),
        questions(),
        inputs(),
        from_the_engine(),
        about_the_folder(),
        scenes,
        values,
        viewing,
    ]
    .into_iter()
    .flatten()
    .collect()
}

fn greetings() -> Vec<Sample> {
    let version = |text: &str| text.parse().expect("a version");
    let protocols = Protocols {
        oldest: 1,
        newest: 1,
    };
    let address: Address = read_body(&bytes(&"/run/user/1000/wrensmith-0/s")).expect("a text");
    let greeting = Greeting::Messages {
        token: token(1),
        protocols,
        introduction: Introduction {
            engine: version("0.1.0"),
            bevy: version("0.20.1"),
            abilities: Abilities::all(),
        },
    };
    let welcome = Welcome::Messages {
        protocol: 1,
        app: version("0.1.0-rc.1"),
        pictures: token(2),
    };
    let refused = Welcome::Refused {
        why: WhyNot::OtherBevy,
        protocols,
        app: version("0.1.0"),
    };
    let invitation = Invitation {
        address,
        token: token(1),
    };
    vec![
        sample("invitation", Kind::Invitation, &invitation),
        sample("greeting", Kind::Greeting, &greeting),
        sample(
            "greeting_pictures",
            Kind::Greeting,
            &Greeting::Pictures { token: token(2) },
        ),
        sample("welcome", Kind::Welcome, &welcome),
        sample("welcome_pictures", Kind::Welcome, &Welcome::Pictures {}),
        sample("welcome_refused", Kind::Welcome, &refused),
    ]
}

fn questions() -> Vec<Sample> {
    // The folder is recorded for Unix, because Windows has other paths.
    let folder: std::ffi::OsString = if cfg!(windows) {
        r"C:\game"
    } else {
        "/home/ann/game"
    }
    .into();
    let folder = ProjectFolder::new(
        folder,
        FolderMark::try_from("12-34".to_owned()).expect("a mark"),
    )
    .expect("a complete path");
    let scene = path("assets/village.bsn");
    vec![
        question(OpenProject {
            folder,
            unsaved: UnsavedEdits::Keep,
        }),
        question(CloseProject {
            unsaved: UnsavedEdits::ThrowAway,
        }),
        question(LoadScene {
            scene: scene.clone(),
        }),
        question(CloseScene {
            scene: scene.clone(),
            unsaved: UnsavedEdits::Keep,
        }),
        question(End {}),
        sample("done", Kind::Answer, &Done::new()),
        sample("loaded", Kind::Answer, &Loaded::new(true)),
    ]
}

fn inputs() -> Vec<Sample> {
    let input = |name, input: Input| sample(name, Kind::Input, &input);
    let pixels = PixelSize::new(3200, 2000).expect("a size");
    let size = ViewSize::new(pixels, 2.0).expect("a scale");
    let all = Modifiers {
        control: true,
        alt: true,
        shift: true,
        platform: true,
    };
    let key = |key, again| Input::Key {
        key,
        down: true,
        again,
    };
    // These two are no messages. They hold the names of all keys and buttons.
    let keys: Vec<_> = NAMED_KEYS.iter().filter_map(|name| Key::of(name)).collect();
    let buttons = [
        Button::Left,
        Button::Right,
        Button::Middle,
        Button::Back,
        Button::Forward,
    ];
    vec![
        sample("names_of_keys", Kind::Input, &keys),
        sample("names_of_buttons", Kind::Input, &buttons),
        input("view", Input::View { size }),
        input(
            "moved",
            Input::PointerMoved {
                to: point(640.25, -1.5),
            },
        ),
        input("pointer_left", Input::PointerLeft {}),
        input(
            "button",
            Input::Button {
                button: Button::Left,
                down: true,
            },
        ),
        input(
            "lines",
            Input::Wheel {
                by: Scroll::Lines {
                    by: point(0.0, 3.0),
                },
            },
        ),
        input(
            "pixels",
            Input::Wheel {
                by: Scroll::Pixels {
                    by: point(0.5, -8.0),
                },
            },
        ),
        input("sign", key(Key::Sign('w'), false)),
        input("function", key(Key::Function(5), false)),
        input("named", key(Key::Named(NamedKey::Space), true)),
        input("modifiers", Input::Modifiers { down: all }),
        input("text", Input::Text { text: text("né") }),
        input("focus", Input::Focus { has: false }),
        input("all_released", Input::AllReleased {}),
    ]
}

/// Every code, because the name of each one stays for ever.
const REASONS: [ReasonCode; 76] = [
    ReasonCode::FileMissing,
    ReasonCode::FileOutside,
    ReasonCode::FileTooLarge,
    ReasonCode::FileRefused,
    ReasonCode::FileBroken,
    ReasonCode::FileOfUnknownKind,
    ReasonCode::PartMissing,
    ReasonCode::ModelTooDeep,
    ReasonCode::ModelNotATree,
    ReasonCode::ModelTooManyParts,
    ReasonCode::ModelTooLarge,
    ReasonCode::PictureTooLarge,
    ReasonCode::PictureTooLong,
    ReasonCode::PictureOfWrongShape,
    ReasonCode::FileTakesLong,
    ReasonCode::FileNeverEnds,
    ReasonCode::WorldOfBevy,
    ReasonCode::NotAFile,
    ReasonCode::NotAScene,
    ReasonCode::NotUtf8,
    ReasonCode::SceneTooDeep,
    ReasonCode::SceneTooLarge,
    ReasonCode::WrongSign,
    ReasonCode::EndsTooEarly,
    ReasonCode::SceneBroken,
    ReasonCode::UnknownComponents,
    ReasonCode::NotComponents,
    ReasonCode::Templates,
    ReasonCode::OtherScenes,
    ReasonCode::ValueRefused,
    ReasonCode::TextTooLarge,
    ReasonCode::OtherRelationships,
    ReasonCode::WouldGetLost,
    ReasonCode::NoMemoryForFile,
    ReasonCode::MoreProblems,
    ReasonCode::SecondWindow,
    ReasonCode::DrawnByTheProcessor,
    ReasonCode::EngineBroke,
    ReasonCode::MemoryFull,
    ReasonCode::GraphicsLost,
    ReasonCode::GraphicsHang,
    ReasonCode::GraphicsMemoryFull,
    ReasonCode::GraphicsFailed,
    ReasonCode::SystemRefused,
    ReasonCode::ShownAsChildren,
    ReasonCode::TextRefused,
    ReasonCode::ThingGone,
    ReasonCode::PartGone,
    ReasonCode::PartIsThere,
    ReasonCode::NotAPart,
    ReasonCode::NotARelationship,
    ReasonCode::NameIsTaken,
    ReasonCode::NameIsNeeded,
    ReasonCode::NoValues,
    ReasonCode::NoSuchValue,
    ReasonCode::ValuesAroundUnknown,
    ReasonCode::NotTheLast,
    ReasonCode::IntoItself,
    ReasonCode::NothingNamed,
    ReasonCode::UndoLost,
    ReasonCode::WorkDamaged,
    ReasonCode::WorkFromNewer,
    ReasonCode::WorkOfUnknownProject,
    ReasonCode::WorkNotKept,
    ReasonCode::TextNotReadable,
    ReasonCode::WrongWithDirectX12,
    ReasonCode::ShaderRefused,
    ReasonCode::GraphicsNotOpened,
    ReasonCode::OwnRelationships,
    ReasonCode::OtherSceneTooDeep,
    ReasonCode::OtherSceneTooLarge,
    ReasonCode::ViewHasToRun,
    ReasonCode::TooManyValues,
    ReasonCode::DiskFull,
    ReasonCode::MayNotWrite,
    ReasonCode::NotWritten,
];

fn about_the_folder() -> Vec<Sample> {
    let refusal = |name, refusal: Refusal| sample(name, Kind::Refusal, &refusal);
    let missing = |name, found| sample(name, Kind::Event, &Event::FolderMissing { found });
    vec![
        refusal("not_the_trusted_folder", Refusal::NotTheTrustedFolder),
        refusal("folder_away", Refusal::FolderAway),
        missing("folder_missing", FolderFound::Nothing),
        missing("folder_missing_another", FolderFound::Another),
    ]
}

fn from_the_engine() -> Vec<Sample> {
    let refusal = |name, refusal: Refusal| sample(name, Kind::Refusal, &refusal);
    vec![
        sample(
            "problem",
            Kind::Event,
            &Event::Problem {
                file: Some(path("assets/house.glb")),
                scene: None,
                text: text("the file is missing"),
                reason: None,
            },
        ),
        sample(
            "problem_with_reason",
            Kind::Event,
            &Event::Problem {
                file: None,
                scene: None,
                text: text("the engine does not know these"),
                reason: Some(Reason {
                    more: 7,
                    ..Reason::new(ReasonCode::UnknownComponents)
                        .with("village::Goblin")
                        .with("village::House")
                }),
            },
        ),
        sample(
            "problem_of_a_scene",
            Kind::Event,
            &Event::Problem {
                file: Some(path("assets/house.glb")),
                scene: Some(path("assets/village.bsn")),
                text: text("the file is missing"),
                reason: None,
            },
        ),
        sample(
            "problem_gone",
            Kind::Event,
            &Event::ProblemGone {
                scene: Some(path("assets/village.bsn")),
                reason: ReasonCode::WrongWithDirectX12,
            },
        ),
        sample(
            "preparing",
            Kind::Event,
            &Event::Preparing { goes_on: true },
        ),
        sample("reasons", Kind::Event, &REASONS.to_vec()),
        refusal("not_understood", Refusal::NotUnderstood),
        refusal("not_answered", Refusal::NotAnswered),
        refusal("cancelled", Refusal::Cancelled),
        refusal("not_begun", Refusal::NotBegun),
        refusal("answer_too_large", Refusal::AnswerTooLarge),
        refusal("no_project", Refusal::NoProject),
        refusal(
            "project_not_readable",
            Refusal::ProjectNotReadable {
                problem: text("no rights"),
                reason: None,
            },
        ),
        refusal("scene_not_found", Refusal::SceneNotFound),
        refusal(
            "scene_not_readable",
            Refusal::SceneNotReadable {
                problem: text("a bracket is missing"),
                line: Some(12),
                reason: None,
            },
        ),
        refusal(
            "scene_not_readable_with_reason",
            Refusal::SceneNotReadable {
                problem: text("the file is too large"),
                line: None,
                reason: Some(Reason::new(ReasonCode::FileTooLarge).with("16")),
            },
        ),
        refusal("scene_not_open", Refusal::SceneNotOpen),
        refusal(
            "has_unsaved_edits",
            Refusal::HasUnsavedEdits {
                scenes: vec![path("assets/a.bsn")],
            },
        ),
        refusal(
            "open_as",
            Refusal::OpenAs {
                scene: path("assets/a.bsn"),
            },
        ),
        sample("asked", Kind::Goodbye, &Leaving::Asked),
        sample("no_graphics", Kind::Goodbye, &Leaving::NoGraphics),
    ]
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut text, byte| {
        write!(text, "{byte:02x}").expect("a text takes everything");
        text
    })
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(text.get(at..at + 2)?, 16).ok())
        .collect()
}

/// Reads a file with a name and a message in each line.
fn recorded(text: &str) -> BTreeMap<&str, Vec<u8>> {
    text.lines()
        .filter(|line| !line.starts_with('#') && !line.is_empty())
        .map(|line| {
            let (name, message) = line.split_once(' ').expect("a name and a message");
            (name, unhex(message).expect("a message"))
        })
        .collect()
}

const NUMBER: u64 = 0x0102_0304;

fn frame(sample: &Sample) -> Vec<u8> {
    let mut frame = Vec::new();
    Writer::new(&mut frame, LARGEST_MESSAGE)
        .write_with(sample.kind, NUMBER, |buffer| {
            buffer.extend_from_slice(&sample.body);
            true
        })
        .expect("it fits");
    frame
}

/// The message that holds a path of the system.
fn is_only_for_unix(name: &str) -> bool {
    matches!(name, "open_project" | "keep_work")
}

#[test]
fn this_version_writes_the_recorded_messages() {
    let recorded = recorded(include_str!("../../../tests/recorded/current.txt"));
    let mut wrong = String::new();
    for sample in samples() {
        if cfg!(windows) && is_only_for_unix(sample.name) {
            continue;
        }
        let message = frame(&sample);
        if recorded.get(sample.name) != Some(&message) {
            writeln!(wrong, "{} {}", sample.name, hex(&message)).expect("a text");
        }
    }
    assert!(
        wrong.is_empty(),
        "these lines differ from current.txt:\n{wrong}"
    );
}

#[test]
fn this_version_reads_the_messages_of_every_version() -> Outcome {
    let samples: BTreeMap<_, _> = samples()
        .into_iter()
        .map(|sample| (sample.name, sample))
        .collect();
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/recorded");
    let mut read = 0;
    for file in fs::read_dir(folder)? {
        let file = file?.path();
        if file.extension().is_none_or(|extension| extension != "txt") {
            continue;
        }
        let text = fs::read_to_string(&file)?;
        for (name, message) in recorded(&text) {
            if cfg!(windows) && is_only_for_unix(name) {
                continue;
            }
            let sample = samples.get(name).ok_or("nobody knows this message")?;
            let mut reader = Reader::new(message.as_slice(), LARGEST_MESSAGE);
            let frame = reader.read()?;
            assert_eq!((frame.kind, frame.number), (sample.kind, NUMBER), "{name}");
            let renewed = (sample.renew)(frame.body);
            assert_eq!(renewed.as_ref(), Some(&sample.body), "{name} in {file:?}");
            read += 1;
        }
    }
    assert!(read > 0);
    Ok(())
}
