// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Reading a scene from its file, with a reason when that does not work.

use std::error::Error;
use std::io;

use wrensmith_bsn::Limits;
use wrensmith_link::Trouble;
use wrensmith_link::message::{PathInProject, ReasonCode, Refusal};
use wrensmith_project::{Kind, PathError, ProjectPath, ProjectRoot, WrongFolder};
use wrensmith_scene::file::{self, ReadError};
use wrensmith_scene::{Mistake, MistakeKind, OpenScene};

/// Finds the file of a scene in the project. The file itself can be missing.
pub(crate) fn find(path: &PathInProject, project: &ProjectRoot) -> Result<ProjectPath, Refusal> {
    let place = path.resolve(project).map_err(|error| match error {
        PathError::Lookup { source, .. } if let Some(wrong) = WrongFolder::of(&source) => {
            refuse_folder(wrong)
        }
        PathError::Lookup { source, .. } if source.kind() == io::ErrorKind::NotFound => {
            Refusal::SceneNotFound
        }
        error => explain_path(&error).in_scene(None),
    })?;
    let ending = place.relative().extension();
    let is_scene = ending.is_some_and(|ending| ending.eq_ignore_ascii_case("bsn"));
    let is_file = || place.about().is_ok_and(|about| about.kind == Kind::File);
    if !is_scene && is_file() {
        let problem = "This is not a scene. The name of a scene ends in `.bsn`.";
        return Err(Trouble::new(ReasonCode::NotAScene, problem).in_scene(None));
    }
    Ok(place)
}

/// Reads the file of a scene. It waits for the disk, so call it on a thread for that.
pub(crate) fn read(place: &ProjectPath) -> Result<OpenScene, Refusal> {
    let text = file::read(place).map_err(|error| refuse_file(&error))?;
    parse(&text)
}

/// Opens the text of a scene.
pub(crate) fn parse(text: &str) -> Result<OpenScene, Refusal> {
    OpenScene::from_file(text).map_err(|mistake| {
        let line = u32::try_from(mistake.line).ok();
        explain_mistake(&mistake).in_scene(line)
    })
}

/// Explains what is wrong in the text of a scene.
pub(crate) fn explain_mistake(mistake: &Mistake) -> Trouble {
    let limits = Limits::default();
    let sign = &mistake.sign;
    match mistake.kind {
        MistakeKind::TooDeep => {
            let most = limits.depth;
            let text = format!("The scene has more than {most} brackets inside each other.");
            Trouble::new(ReasonCode::SceneTooDeep, text).with(&most.to_string())
        }
        MistakeKind::TooMany => {
            let most = limits.parts;
            let text = format!("The scene has more than {most} things and components.");
            Trouble::new(ReasonCode::SceneTooLarge, text).with(&most.to_string())
        }
        MistakeKind::TooManyValues => {
            let most = limits.values;
            let text = format!("One component has more than {most} values.");
            Trouble::new(ReasonCode::TooManyValues, text).with(&most.to_string())
        }
        MistakeKind::TooLarge => too_large(),
        MistakeKind::WrongSign | MistakeKind::UnknownSign => {
            let text = format!("`{sign}` does not belong here.");
            Trouble::new(ReasonCode::WrongSign, text).with(sign)
        }
        MistakeKind::EndsTooEarly => {
            let problem = "The file ends too early. A bracket may be missing.";
            Trouble::new(ReasonCode::EndsTooEarly, problem)
        }
        kind => {
            let why = kind.to_string();
            Trouble::new(ReasonCode::SceneBroken, why.clone()).with(&why)
        }
    }
}

pub(crate) fn too_large() -> Trouble {
    let most = (Limits::default().bytes >> 20_u32).to_string();
    let text = format!("The file is larger than {most} MiB.");
    Trouble::new(ReasonCode::FileTooLarge, text).with(&most)
}

/// Explains why the file of a scene cannot be read.
pub(crate) fn refuse_file(error: &ReadError) -> Refusal {
    match error {
        ReadError::System { source, .. } if let Some(wrong) = WrongFolder::of(source) => {
            refuse_folder(wrong)
        }
        ReadError::System { source, .. } if source.kind() == io::ErrorKind::NotFound => {
            Refusal::SceneNotFound
        }
        ReadError::System { source, .. } => {
            let text = describe(source);
            let trouble = Trouble::new(ReasonCode::FileRefused, text.clone()).with(&text);
            trouble.in_scene(None)
        }
        ReadError::NotAFile(_) => {
            Trouble::new(ReasonCode::NotAFile, "This is not a file.").in_scene(None)
        }
        ReadError::NotText { line, .. } => {
            Trouble::new(ReasonCode::NotUtf8, "The file is not text in UTF-8.")
                .in_scene(u32::try_from(*line).ok())
        }
        ReadError::TooLarge(_) => too_large().in_scene(None),
        error => {
            let text = describe(error);
            let trouble = Trouble::new(ReasonCode::FileRefused, text.clone()).with(&text);
            trouble.in_scene(None)
        }
    }
}

/// Refuses to work without the folder that the person trusted.
pub(crate) const fn refuse_folder(wrong: WrongFolder) -> Refusal {
    match wrong {
        WrongFolder::Away => Refusal::FolderAway,
        WrongFolder::Another => Refusal::NotTheTrustedFolder,
    }
}

/// Explains why the project cannot be opened.
pub(crate) fn refuse_project(error: &PathError) -> Refusal {
    match error {
        PathError::Root { source, .. } if let Some(wrong) = WrongFolder::of(source) => {
            refuse_folder(wrong)
        }
        error => explain_path(error).in_project(),
    }
}

/// Explains why a place of the project cannot be used.
pub(crate) fn explain_path(error: &PathError) -> Trouble {
    let text = describe(error);
    match error {
        PathError::Outside(_) => Trouble::new(ReasonCode::FileOutside, text),
        _ => Trouble::new(ReasonCode::FileRefused, text.clone()).with(&text),
    }
}

/// Writes an error with everything that caused it, for the user.
pub(crate) fn describe(error: &dyn Error) -> String {
    let mut text = error.to_string();
    let mut cause = error.source();
    while let Some(error) = cause {
        text.push_str(": ");
        text.push_str(&error.to_string());
        cause = error.source();
    }
    text
}
