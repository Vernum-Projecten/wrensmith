// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use serde::{Deserialize, Serialize};

use super::{Reason, Text};

/// Why the engine gives no result.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, thiserror::Error)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Refusal {
    /// The engine could not read the question.
    #[error("the engine does not understand the question")]
    NotUnderstood,
    /// The engine dropped the question without a result, which is a mistake in the engine.
    #[error("the engine gave no answer")]
    NotAnswered,
    /// The question was taken back before it was done. Something may have changed already, and
    /// after an [`OpenProject`](super::OpenProject) no project is open.
    #[error("the question was taken back")]
    Cancelled,
    /// The question was taken back before the engine began with it, so nothing changed.
    #[error("the question was taken back before the engine began")]
    NotBegun,
    /// The result is too large for one message.
    #[error("the answer is too large")]
    AnswerTooLarge,
    /// No project is open.
    #[error("no project is open")]
    NoProject,
    /// The folder of the project cannot be used.
    #[error("the folder of the project cannot be opened")]
    ProjectNotReadable {
        /// What the system said.
        problem: Text,
        /// The same for an app that speaks another language.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<Reason>,
    },
    /// The scene is not there.
    #[error("the scene does not exist")]
    SceneNotFound,
    /// The scene is there and has mistakes in it.
    #[error("the scene cannot be read")]
    SceneNotReadable {
        /// What is wrong with it.
        problem: Text,
        /// The line, counted from 1, when it is known.
        #[serde(default)]
        line: Option<u32>,
        /// What is wrong, for an app that speaks another language.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<Reason>,
    },
    /// The scene is not open.
    #[error("the scene is not open")]
    SceneNotOpen,
    /// A reason that this version does not know.
    #[serde(skip)]
    #[error("the engine refused for a reason that this version does not know")]
    Unknown,
}
