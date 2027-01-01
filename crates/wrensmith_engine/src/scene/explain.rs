// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the user hears when the system or the disk does not go along.

use std::error::Error;

use wrensmith_link::Trouble;
use wrensmith_link::message::{ReasonCode, Refusal};
use wrensmith_project::{PathError, WrongFolder};

/// Refuses to work without the folder that the person trusted.
const fn refuse_folder(wrong: WrongFolder) -> Refusal {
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
