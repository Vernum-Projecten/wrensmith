// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use serde::{Deserialize, Serialize};

use super::{PathInProject, Reason, Text};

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
    /// Another folder is in the place of the one that the person trusted, or the system cannot tell. The
    /// engine reads and writes nothing in it. The scenes stay open with their edits.
    ///
    /// The app knows more about the folder and says which of the two it is.
    #[error("this is not the folder that was trusted")]
    NotTheTrustedFolder,
    /// The folder of the project is away, possibly with its disk. The scenes stay open with their edits, and
    /// everything goes on when it is back.
    #[error("the folder of the project is away")]
    FolderAway,
    /// The scene is not there.
    #[error("the scene does not exist")]
    SceneNotFound,
    /// The scene is there and has mistakes in it.
    #[error("the scene cannot be read")]
    SceneNotReadable {
        /// What is wrong with it.
        problem: Text,
        /// The line, counted from 1, when it is known.
        line: Option<u32>,
        /// What is wrong, for an app that speaks another language.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<Reason>,
    },
    /// The file of the scene is open already, by another name for it, such as a link. Go on with
    /// that one.
    #[error("the scene is open already by another name")]
    OpenAs {
        /// The name by which it is open.
        scene: PathInProject,
    },
    /// The scene is not open.
    #[error("the scene is not open")]
    SceneNotOpen,
    /// The scene has no such thing.
    #[error("the thing is not in the scene")]
    NoSuchThing,
    /// An edit did not work, so nothing of the command counts.
    #[error("the scene was not changed")]
    EditRefused {
        /// Which edit it was, counted from 0.
        edit: u32,
        /// Why, in English.
        problem: Text,
        /// The line in the text that was given, when that text is wrong.
        line: Option<u32>,
        /// Why, for an app that speaks another language and for an agent.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<Reason>,
    },
    /// Another program changed the file of the scene, so it was not saved.
    #[error("another program changed the file")]
    FileChanged,
    /// The scene, its file or the choices are not those of the comparison, so nothing changed. Compare again.
    #[error("the scene or its file changed since the comparison, or a choice is missing")]
    CompareAgain,
    /// The scene could not be saved. The old file is whole.
    #[error("the scene cannot be saved")]
    NotSaved {
        /// Why, in English.
        problem: Text,
        /// The same for an app that speaks another language.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<Reason>,
    },
    /// The scene is open, and another one is in the view.
    #[error("the scene is not in the view")]
    NotInView,
    /// The graphics card cannot draw this.
    #[error("the graphics card cannot draw this")]
    NotOnThisCard,
    /// The file of the scene waits for no answer.
    #[error("nobody asked this")]
    NothingAsked,
    /// The engine has another version of the scene in the view, or none. Give it the whole scene with
    /// [`ShowScene`](super::ShowScene).
    #[error("the engine has another version of the scene")]
    OtherVersion,
    /// There is no small picture of this file.
    #[error("there is no small picture of this file")]
    NoPicture {
        /// Why, in English.
        problem: Text,
        /// The same for an app that speaks another language.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<Reason>,
    },
    /// A reason that this version does not know.
    #[serde(skip)]
    #[error("the engine refused for a reason that this version does not know")]
    Unknown,
}
